//! A tiny hashed-feature multilayer perceptron.
//!
//! The network is deliberately small enough to live in RAM only: a few
//! thousand `f32` weights, a 1024-slot hashed input, 64 ReLU units and one
//! softmax output per intent. It trains with plain SGD on examples generated
//! from the app's own labels, so no downloaded data or extra crate is needed.

use super::data::Sample;
use super::intent::Intent;

pub const INPUT: usize = 1024;
pub const HIDDEN: usize = 64;
pub const CLASSES: usize = 24;

const WORD_WEIGHT: f32 = 1.0;
const BIGRAM_WEIGHT: f32 = 0.8;
const TRIGRAM_WEIGHT: f32 = 0.5;

/// A sparse hashed feature vector: at most a few dozen entries per phrase.
pub type Features = Vec<(usize, f32)>;

/// Deterministic xorshift generator. Tests and both platforms must see the
/// same initial weights and the same shuffle order.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn unit(&mut self) -> f32 {
        // 24 bits of mantissa are plenty for weight initialisation.
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for index in (1..items.len()).rev() {
            let other = (self.next_u64() % (index as u64 + 1)) as usize;
            items.swap(index, other);
        }
    }
}

fn hash(seed: u64, bytes: impl Iterator<Item = u8>) -> u64 {
    let mut value = 0xcbf2_9ce4_8422_2325 ^ seed;
    for byte in bytes {
        value ^= u64::from(byte);
        value = value.wrapping_mul(0x0000_0100_0000_01b3);
    }
    value
}

fn hash_text(seed: u64, text: &str) -> u64 {
    hash(seed, text.as_bytes().iter().copied())
}

fn hash_char(seed: u64, ch: char) -> u64 {
    hash(seed, ch.to_string().as_bytes().iter().copied())
}

/// Hashes words and character trigrams into a fixed-width vector. Hashing
/// keeps the model tiny and makes typos and small word-form changes overlap
/// instead of exploding the vocabulary.
pub fn sparse_features(text: &str) -> Features {
    let mut raw: Vec<(usize, f32)> = Vec::new();
    let lowered = text.to_lowercase();
    let mut words: Vec<&str> = Vec::new();

    for word in lowered.split(|ch: char| !ch.is_alphanumeric()) {
        if word.is_empty() || word.chars().count() > 40 {
            continue;
        }
        words.push(word);

        let word_hash = hash_text(0x9e37_79b9_7f4a_7c15, word);
        raw.push(((word_hash as usize) % INPUT, WORD_WEIGHT));

        let padded: Vec<char> = std::iter::once(' ')
            .chain(word.chars())
            .chain(std::iter::once(' '))
            .collect();
        if padded.len() >= 3 {
            for window in padded.windows(3) {
                let mut trigram = 0x51_7c_c1_b7_27_22_0a_95u64;
                for ch in window {
                    trigram = trigram.wrapping_mul(0x100_0000_01b3) ^ hash_char(0, *ch);
                }
                raw.push(((trigram as usize) % INPUT, TRIGRAM_WEIGHT));
            }
        }
    }

    // Word pairs carry the difference between “increase the speed” and
    // “decrease the speed”, which unigrams alone cannot express.
    for pair in words.windows(2) {
        let mut bigram = 0xcbf2_9ce4_8422_2325u64;
        for word in pair {
            bigram ^= hash_text(0x2545_f491_4f6c_dd1d, word);
            bigram = bigram.wrapping_mul(0x100_0000_01b3);
        }
        raw.push(((bigram as usize) % INPUT, BIGRAM_WEIGHT));
    }

    // Merge colliding hashes so a repeated bucket is not counted twice, then
    // normalise. Both steps keep training well conditioned.
    raw.sort_unstable_by_key(|(index, _)| *index);
    let mut features: Features = Vec::with_capacity(raw.len());
    for (index, value) in raw {
        match features.last_mut() {
            Some((last, sum)) if *last == index => *sum += value,
            _ => features.push((index, value)),
        }
    }

    let norm = features
        .iter()
        .map(|(_, value)| value * value)
        .sum::<f32>()
        .sqrt();
    if norm > 0.0 {
        for (_, value) in &mut features {
            *value /= norm;
        }
    }
    features
}

/// Dense view used by the tests.
#[cfg(test)]
pub fn featurize(text: &str) -> [f32; INPUT] {
    let mut dense = [0.0_f32; INPUT];
    for (index, value) in sparse_features(text) {
        dense[index] = value;
    }
    dense
}

pub struct Net {
    /// Feature-major layout: `w1[index * HIDDEN + unit]` keeps the sparse
    /// forward and update passes cache friendly.
    w1: Vec<f32>,
    b1: [f32; HIDDEN],
    w2: Vec<f32>,
    b2: [f32; CLASSES],
}

impl Net {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let scale1 = (6.0 / (INPUT + HIDDEN) as f32).sqrt();
        let scale2 = (6.0 / (HIDDEN + CLASSES) as f32).sqrt();

        let mut w1 = Vec::with_capacity(INPUT * HIDDEN);
        for _ in 0..INPUT * HIDDEN {
            w1.push(rng.signed() * scale1);
        }
        let mut w2 = Vec::with_capacity(CLASSES * HIDDEN);
        for _ in 0..CLASSES * HIDDEN {
            w2.push(rng.signed() * scale2);
        }

        Self {
            w1,
            b1: [0.0; HIDDEN],
            w2,
            b2: [0.0; CLASSES],
        }
    }

    fn hidden(&self, features: &[(usize, f32)]) -> [f32; HIDDEN] {
        let mut hidden = self.b1;
        for &(index, value) in features {
            let row = &self.w1[index * HIDDEN..(index + 1) * HIDDEN];
            for (unit, weight) in row.iter().enumerate() {
                hidden[unit] += weight * value;
            }
        }
        for unit in &mut hidden {
            *unit = unit.max(0.0);
        }
        hidden
    }

    fn probs_from_hidden(&self, hidden: &[f32; HIDDEN]) -> [f32; CLASSES] {
        let mut logits = self.b2;
        for (class, logit) in logits.iter_mut().enumerate() {
            let row = &self.w2[class * HIDDEN..(class + 1) * HIDDEN];
            for (weight, value) in row.iter().zip(hidden) {
                *logit += weight * value;
            }
        }

        let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mut total = 0.0;
        for logit in &mut logits {
            *logit = (*logit - max).exp();
            total += *logit;
        }
        if total > 0.0 {
            for logit in &mut logits {
                *logit /= total;
            }
        }
        logits
    }

    pub fn probs(&self, text: &str) -> [f32; CLASSES] {
        let features = sparse_features(text);
        self.probs_from_hidden(&self.hidden(&features))
    }

    fn best_class(probabilities: &[f32; CLASSES]) -> usize {
        let mut best = 0;
        for index in 1..CLASSES {
            if probabilities[index] > probabilities[best] {
                best = index;
            }
        }
        best
    }

    pub fn predict(&self, text: &str) -> (Intent, f32) {
        let probabilities = self.probs(text);
        let best = Self::best_class(&probabilities);
        (
            Intent::from_index(best).unwrap_or(Intent::Unknown),
            probabilities[best],
        )
    }

    pub fn ranked(&self, text: &str, count: usize) -> Vec<(Intent, f32)> {
        let probabilities = self.probs(text);
        let mut order: Vec<usize> = (0..CLASSES).collect();
        order.sort_by(|left, right| {
            probabilities[*right]
                .partial_cmp(&probabilities[*left])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        order
            .into_iter()
            .take(count)
            .filter_map(|index| {
                Intent::from_index(index).map(|intent| (intent, probabilities[index]))
            })
            .collect()
    }

    /// One SGD step. The first layer only touches features that are actually
    /// present, which keeps training fast for hashed input.
    pub fn train_sample(&mut self, features: &[(usize, f32)], target: usize, learning_rate: f32) {
        let hidden = self.hidden(features);
        let probabilities = self.probs_from_hidden(&hidden);

        let mut d_logits = [0.0_f32; CLASSES];
        for (class, delta) in d_logits.iter_mut().enumerate() {
            *delta = probabilities[class] - if class == target { 1.0 } else { 0.0 };
        }

        let mut d_hidden = [0.0_f32; HIDDEN];
        for (unit, delta) in d_hidden.iter_mut().enumerate() {
            let mut sum = 0.0;
            for (class, d_logit) in d_logits.iter().enumerate() {
                sum += d_logit * self.w2[class * HIDDEN + unit];
            }
            // ReLU derivative.
            *delta = if hidden[unit] > 0.0 { sum } else { 0.0 };
        }

        for (class, d_logit) in d_logits.iter().enumerate() {
            let row = &mut self.w2[class * HIDDEN..(class + 1) * HIDDEN];
            for (weight, value) in row.iter_mut().zip(&hidden) {
                *weight -= learning_rate * d_logit * value;
            }
            self.b2[class] -= learning_rate * d_logit;
        }

        for &(index, value) in features {
            let row = &mut self.w1[index * HIDDEN..(index + 1) * HIDDEN];
            for (weight, delta) in row.iter_mut().zip(&d_hidden) {
                *weight -= learning_rate * delta * value;
            }
        }
        for (unit, delta) in d_hidden.iter().enumerate() {
            self.b1[unit] -= learning_rate * delta;
        }
    }
}

pub struct Trained {
    pub net: Net,
}

/// Trains from pre-computed features. Kept public inside the crate so tests
/// can hold out a deterministic slice and measure real accuracy.
pub fn train(samples: &[Sample], epochs: usize, seed: u64) -> Trained {
    let features: Vec<Features> = samples
        .iter()
        .map(|sample| sparse_features(&sample.text))
        .collect();
    let targets: Vec<usize> = samples.iter().map(|sample| sample.intent.index()).collect();

    let mut net = Net::new(seed);
    let mut order: Vec<usize> = (0..samples.len()).collect();
    let mut rng = Rng::new(seed ^ 0x5eed_1234_abcd_0001);
    let mut learning_rate = 0.18_f32;

    for _ in 0..epochs {
        rng.shuffle(&mut order);
        for &index in &order {
            net.train_sample(&features[index], targets[index], learning_rate);
        }
        learning_rate = (learning_rate * 0.965).max(0.025);
    }

    Trained { net }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_are_normalised_and_deterministic() {
        let first = featurize("Speed 12 CPS");
        let second = featurize("speed 12 cps");
        assert_eq!(first, second);
        let norm = first.iter().map(|value| value * value).sum::<f32>();
        assert!((norm - 1.0).abs() < 1.0e-5, "norm was {norm}");
    }

    #[test]
    fn sparse_features_merge_buckets() {
        let features = sparse_features("theme ocean");
        assert!(features.len() < 80);
        assert!(features.iter().all(|(index, _)| *index < INPUT));
        let mut indices: Vec<usize> = features.iter().map(|(index, _)| *index).collect();
        indices.sort_unstable();
        indices.dedup();
        assert_eq!(indices.len(), features.len());
    }

    #[test]
    fn softmax_is_a_distribution() {
        let net = Net::new(7);
        let probabilities = net.probs("theme ocean");
        let sum: f32 = probabilities.iter().sum();
        assert!((sum - 1.0).abs() < 1.0e-4);
        assert!(probabilities.iter().all(|value| *value >= 0.0));
    }

    #[test]
    fn intent_count_matches_the_last_softmax_layer() {
        assert_eq!(Intent::ALL.len(), CLASSES);
        for (index, intent) in Intent::ALL.into_iter().enumerate() {
            assert_eq!(intent.index(), index);
            assert_eq!(Intent::from_index(index), Some(intent));
        }
        assert_eq!(Intent::from_index(CLASSES), None);
    }
}
