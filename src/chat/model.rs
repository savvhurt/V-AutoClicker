//! A tiny gated recurrent network over hashed word tokens.
//!
//! The model is deliberately small enough to live in RAM only: a shared token
//! embedding, one GRU layer and a softmax over intents. Unlike the previous
//! bag-of-features perceptron it reads the phrase in order, so “faster than
//! before” and “before 12 cps” no longer look alike. It trains with Adam on
//! examples generated from the app's own labels, so no downloaded data or
//! extra crate is needed.

use super::data::Sample;
use super::intent::Intent;

pub const CLASSES: usize = 25;
pub const VOCAB: usize = 1024;
pub const EMBED: usize = 16;
pub const HIDDEN: usize = 20;
pub const MAX_TOKENS: usize = 12;

const BOS: usize = 0;
const EOS: usize = 1;
const FIRST_BUCKET: usize = 2;

const CLIP: f32 = 1.0;
const EMBED_LR: f32 = 0.12;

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

fn hash_text(seed: u64, text: &str) -> u64 {
    let mut value = 0xcbf2_9ce4_8422_2325 ^ seed;
    for byte in text.bytes() {
        value ^= u64::from(byte);
        value = value.wrapping_mul(0x0000_0100_0000_01b3);
    }
    value
}

/// Lowercases, keeps alphanumeric words and hashes them into the embedding
/// table. The sequence starts with BOS and ends with EOS so the recurrent
/// state sees both boundaries.
pub fn token_ids(text: &str) -> Vec<usize> {
    let mut tokens = Vec::new();
    for word in text
        .to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty() && word.chars().count() <= 40)
    {
        let bucket = (hash_text(0x9e37_79b9_7f4a_7c15, word) as usize) % (VOCAB - FIRST_BUCKET)
            + FIRST_BUCKET;
        tokens.push(bucket);
        if tokens.len() + 2 >= MAX_TOKENS {
            break;
        }
    }
    tokens.insert(0, BOS);
    tokens.push(EOS);
    tokens
}

fn sigmoid(value: f32) -> f32 {
    1.0 / (1.0 + (-value).exp())
}

type Row = [f32; EMBED];
type State = [f32; HIDDEN];

/// Gradients for every dense tensor. Embedding rows are updated sparsely and
/// only the tokens that actually appeared carry a row.
#[derive(Default)]
struct Grads {
    emb: Vec<(usize, Row)>,
    wz: Vec<f32>,
    uz: Vec<f32>,
    bz: Vec<f32>,
    wr: Vec<f32>,
    ur: Vec<f32>,
    br: Vec<f32>,
    wn: Vec<f32>,
    un: Vec<f32>,
    bn: Vec<f32>,
    w2: Vec<f32>,
    b2: Vec<f32>,
}

impl Grads {
    fn zeroed() -> Self {
        Self {
            emb: Vec::new(),
            wz: vec![0.0; HIDDEN * EMBED],
            uz: vec![0.0; HIDDEN * HIDDEN],
            bz: vec![0.0; HIDDEN],
            wr: vec![0.0; HIDDEN * EMBED],
            ur: vec![0.0; HIDDEN * HIDDEN],
            br: vec![0.0; HIDDEN],
            wn: vec![0.0; HIDDEN * EMBED],
            un: vec![0.0; HIDDEN * HIDDEN],
            bn: vec![0.0; HIDDEN],
            w2: vec![0.0; CLASSES * HIDDEN],
            b2: vec![0.0; CLASSES],
        }
    }
}

/// Adam state for the dense tensors. Embedding rows keep plain SGD so a
/// handful of touched rows are all the per-sample work.
struct Adam {
    m: Grads,
    v: Grads,
    step: u32,
}

impl Adam {
    fn new() -> Self {
        Self {
            m: Grads::zeroed(),
            v: Grads::zeroed(),
            step: 0,
        }
    }
}

struct Cache {
    tokens: Vec<usize>,
    states: Vec<State>,
    z: Vec<State>,
    r: Vec<State>,
    n: Vec<State>,
}

#[derive(Clone)]
pub struct Net {
    emb: Vec<f32>,
    wz: Vec<f32>,
    uz: Vec<f32>,
    bz: Vec<f32>,
    wr: Vec<f32>,
    ur: Vec<f32>,
    br: Vec<f32>,
    wn: Vec<f32>,
    un: Vec<f32>,
    bn: Vec<f32>,
    w2: Vec<f32>,
    b2: Vec<f32>,
}

impl Net {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let scale = (6.0 / (EMBED + HIDDEN) as f32).sqrt();
        let mut fill =
            |count: usize, scale: f32| (0..count).map(|_| rng.signed() * scale).collect::<Vec<_>>();
        Self {
            emb: fill(VOCAB * EMBED, 0.1),
            wz: fill(HIDDEN * EMBED, scale),
            uz: fill(HIDDEN * HIDDEN, scale),
            bz: vec![0.0; HIDDEN],
            wr: fill(HIDDEN * EMBED, scale),
            ur: fill(HIDDEN * HIDDEN, scale),
            br: vec![0.0; HIDDEN],
            wn: fill(HIDDEN * EMBED, scale),
            un: fill(HIDDEN * HIDDEN, scale),
            bn: vec![0.0; HIDDEN],
            w2: fill(CLASSES * HIDDEN, (6.0 / (HIDDEN + CLASSES) as f32).sqrt()),
            b2: vec![0.0; CLASSES],
        }
    }

    fn embed(&self, token: usize) -> Row {
        let start = token * EMBED;
        let mut row = [0.0; EMBED];
        row.copy_from_slice(&self.emb[start..start + EMBED]);
        row
    }

    fn forward(&self, tokens: &[usize]) -> Cache {
        let mut states = Vec::with_capacity(tokens.len() + 1);
        let mut zs = Vec::with_capacity(tokens.len());
        let mut rs = Vec::with_capacity(tokens.len());
        let mut ns = Vec::with_capacity(tokens.len());
        let mut hidden = [0.0_f32; HIDDEN];
        states.push(hidden);

        for &token in tokens {
            let x = self.embed(token);
            let mut z = [0.0; HIDDEN];
            let mut r = [0.0; HIDDEN];
            let mut n = [0.0; HIDDEN];
            let mut next = [0.0; HIDDEN];
            for unit in 0..HIDDEN {
                let mut z_sum = self.bz[unit];
                let mut r_sum = self.br[unit];
                let mut n_sum = self.bn[unit];
                for (index, value) in x.iter().enumerate() {
                    z_sum += self.wz[unit * EMBED + index] * value;
                    r_sum += self.wr[unit * EMBED + index] * value;
                    n_sum += self.wn[unit * EMBED + index] * value;
                }
                for (index, value) in hidden.iter().enumerate() {
                    z_sum += self.uz[unit * HIDDEN + index] * value;
                    r_sum += self.ur[unit * HIDDEN + index] * value;
                }
                let z_value = sigmoid(z_sum);
                let r_value = sigmoid(r_sum);
                for (index, value) in hidden.iter().enumerate() {
                    n_sum += self.un[unit * HIDDEN + index] * r_value * value;
                }
                let n_value = n_sum.tanh();
                z[unit] = z_value;
                r[unit] = r_value;
                n[unit] = n_value;
                next[unit] = (1.0 - z_value) * n_value + z_value * hidden[unit];
            }
            zs.push(z);
            rs.push(r);
            ns.push(n);
            states.push(next);
            hidden = next;
        }

        Cache {
            tokens: tokens.to_vec(),
            states,
            z: zs,
            r: rs,
            n: ns,
        }
    }

    fn probs_from_cache(&self, cache: &Cache) -> [f32; CLASSES] {
        let hidden = cache.states.last().copied().unwrap_or([0.0; HIDDEN]);
        let mut logits = [0.0_f32; CLASSES];
        logits.copy_from_slice(&self.b2);
        for (class, logit) in logits.iter_mut().enumerate() {
            for (unit, value) in hidden.iter().enumerate() {
                *logit += self.w2[class * HIDDEN + unit] * value;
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
        let tokens = token_ids(text);
        self.probs_from_cache(&self.forward(&tokens))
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

    /// Full backpropagation through time. Returns the cross-entropy loss and
    /// the gradients for one sample.
    fn loss_and_grads(&self, tokens: &[usize], target: usize) -> (f32, Grads) {
        let cache = self.forward(tokens);
        let probabilities = self.probs_from_cache(&cache);
        let hidden = cache.states.last().copied().unwrap_or([0.0; HIDDEN]);
        let loss = -(probabilities[target].max(1.0e-9)).ln();

        let mut grads = Grads::zeroed();

        let mut d_hidden = [0.0_f32; HIDDEN];
        for (class, probability) in probabilities.iter().enumerate() {
            let delta = probability - if class == target { 1.0 } else { 0.0 };
            for (unit, value) in hidden.iter().enumerate() {
                grads.w2[class * HIDDEN + unit] += delta * value;
                d_hidden[unit] += self.w2[class * HIDDEN + unit] * delta;
            }
            grads.b2[class] += delta;
        }

        let mut d_next = d_hidden;
        for step in (0..cache.tokens.len()).rev() {
            let token = cache.tokens[step];
            let x = self.embed(token);
            let previous = cache.states[step];
            let z = cache.z[step];
            let r = cache.r[step];
            let n = cache.n[step];
            let mut d_previous = [0.0_f32; HIDDEN];
            let mut d_z_raw = [0.0_f32; HIDDEN];
            let mut d_r_raw = [0.0_f32; HIDDEN];
            let mut d_n_raw = [0.0_f32; HIDDEN];
            let mut d_embed = [0.0_f32; EMBED];
            let mut d_r_previous = [0.0_f32; HIDDEN];

            for unit in 0..HIDDEN {
                let d_z = d_next[unit] * (previous[unit] - n[unit]);
                let d_n = d_next[unit] * (1.0 - z[unit]);
                d_previous[unit] += d_next[unit] * z[unit];

                let d_n_activated = d_n * (1.0 - n[unit] * n[unit]);
                d_n_raw[unit] = d_n_activated;

                // d(r * previous) feeds both r and the previous state.
                for index in 0..HIDDEN {
                    d_r_previous[index] += self.un[unit * HIDDEN + index] * d_n_activated;
                }

                let d_z_activated = d_z * z[unit] * (1.0 - z[unit]);
                d_z_raw[unit] = d_z_activated;

                grads.bz[unit] += d_z_activated;
                grads.bn[unit] += d_n_activated;
            }

            for unit in 0..HIDDEN {
                let d_r = d_r_previous[unit] * previous[unit];
                d_previous[unit] += d_r_previous[unit] * r[unit];
                d_r_raw[unit] = d_r * r[unit] * (1.0 - r[unit]);
                grads.br[unit] += d_r_raw[unit];
            }

            for unit in 0..HIDDEN {
                let d_z_value = d_z_raw[unit];
                let d_r_value = d_r_raw[unit];
                let d_n_value = d_n_raw[unit];
                for index in 0..EMBED {
                    let value = x[index];
                    grads.wz[unit * EMBED + index] += d_z_value * value;
                    grads.wr[unit * EMBED + index] += d_r_value * value;
                    grads.wn[unit * EMBED + index] += d_n_value * value;
                    d_embed[index] += self.wz[unit * EMBED + index] * d_z_value
                        + self.wr[unit * EMBED + index] * d_r_value
                        + self.wn[unit * EMBED + index] * d_n_value;
                }
                for index in 0..HIDDEN {
                    let value = previous[index];
                    grads.uz[unit * HIDDEN + index] += d_z_value * value;
                    grads.ur[unit * HIDDEN + index] += d_r_value * value;
                    grads.un[unit * HIDDEN + index] += d_n_value * r[unit] * value;
                    d_previous[index] += self.uz[unit * HIDDEN + index] * d_z_value
                        + self.ur[unit * HIDDEN + index] * d_r_value;
                }
            }

            match grads.emb.iter_mut().find(|(id, _)| *id == token) {
                Some((_, row)) => {
                    for (index, value) in d_embed.iter().enumerate() {
                        row[index] += value;
                    }
                }
                None => grads.emb.push((token, d_embed)),
            }
            d_next = d_previous;
        }

        (loss, grads)
    }

    fn clip(value: f32) -> f32 {
        value.clamp(-CLIP, CLIP)
    }

    fn apply(&mut self, grads: &Grads, adam: &mut Adam, learning_rate: f32) {
        adam.step += 1;
        let beta1 = 0.9_f32;
        let beta2 = 0.999_f32;
        let correction1 = 1.0 - beta1.powi(adam.step as i32);
        let correction2 = 1.0 - beta2.powi(adam.step as i32);

        let update = |params: &mut [f32], grads: &[f32], m: &mut [f32], v: &mut [f32]| {
            for index in 0..params.len() {
                let gradient = Self::clip(grads[index]);
                m[index] = beta1 * m[index] + (1.0 - beta1) * gradient;
                v[index] = beta2 * v[index] + (1.0 - beta2) * gradient * gradient;
                let step = learning_rate * (m[index] / correction1)
                    / ((v[index] / correction2).sqrt() + 1.0e-8);
                params[index] -= step;
            }
        };

        let Adam { m, v, .. } = adam;
        update(&mut self.wz, &grads.wz, &mut m.wz, &mut v.wz);
        update(&mut self.uz, &grads.uz, &mut m.uz, &mut v.uz);
        update(&mut self.bz, &grads.bz, &mut m.bz, &mut v.bz);
        update(&mut self.wr, &grads.wr, &mut m.wr, &mut v.wr);
        update(&mut self.ur, &grads.ur, &mut m.ur, &mut v.ur);
        update(&mut self.br, &grads.br, &mut m.br, &mut v.br);
        update(&mut self.wn, &grads.wn, &mut m.wn, &mut v.wn);
        update(&mut self.un, &grads.un, &mut m.un, &mut v.un);
        update(&mut self.bn, &grads.bn, &mut m.bn, &mut v.bn);
        update(&mut self.w2, &grads.w2, &mut m.w2, &mut v.w2);
        update(&mut self.b2, &grads.b2, &mut m.b2, &mut v.b2);

        // Embedding rows are sparse and trained with plain SGD.
        for (token, row) in &grads.emb {
            let start = token * EMBED;
            for (index, value) in row.iter().enumerate() {
                let gradient = Self::clip(*value) * EMBED_LR;
                self.emb[start + index] -= gradient;
            }
        }
    }
}

pub struct Trained {
    pub net: Net,
}

/// Trains from token sequences. Kept public inside the crate so tests can hold
/// out a deterministic slice and measure real accuracy.
pub fn train(samples: &[Sample], epochs: usize, seed: u64) -> Trained {
    let sequences: Vec<Vec<usize>> = samples
        .iter()
        .map(|sample| token_ids(&sample.text))
        .collect();
    let targets: Vec<usize> = samples.iter().map(|sample| sample.intent.index()).collect();

    let mut net = Net::new(seed);
    let mut adam = Adam::new();
    let mut order: Vec<usize> = (0..samples.len()).collect();
    let mut rng = Rng::new(seed ^ 0x5eed_1234_abcd_0001);
    let mut learning_rate = 0.006_f32;

    for _ in 0..epochs {
        rng.shuffle(&mut order);
        for &index in &order {
            let (_, grads) = net.loss_and_grads(&sequences[index], targets[index]);
            net.apply(&grads, &mut adam, learning_rate);
        }
        learning_rate = (learning_rate * 0.9).max(0.0015);
    }

    Trained { net }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_bounded_and_deterministic() {
        let first = token_ids("Speed 12 CPS");
        assert_eq!(first, token_ids("speed 12 cps"));
        assert_eq!(first.first(), Some(&BOS));
        assert_eq!(first.last(), Some(&EOS));
        assert!(first.len() <= MAX_TOKENS);
        let long = token_ids(&"word ".repeat(40));
        assert_eq!(long.len(), MAX_TOKENS);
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

    /// Independent f64 forward pass used only by the gradient check. It avoids
    /// f32 cancellation when the loss difference is tiny.
    fn loss64(net: &Net, tokens: &[usize], target: usize) -> f64 {
        let hidden_size = HIDDEN;
        let mut hidden = vec![0.0_f64; hidden_size];
        for &token in tokens {
            let start = token * EMBED;
            let x: Vec<f64> = net.emb[start..start + EMBED]
                .iter()
                .map(|value| f64::from(*value))
                .collect();
            let mut next = vec![0.0_f64; hidden_size];
            for unit in 0..hidden_size {
                let mut z_sum = f64::from(net.bz[unit]);
                let mut r_sum = f64::from(net.br[unit]);
                let mut n_sum = f64::from(net.bn[unit]);
                for index in 0..EMBED {
                    z_sum += f64::from(net.wz[unit * EMBED + index]) * x[index];
                    r_sum += f64::from(net.wr[unit * EMBED + index]) * x[index];
                    n_sum += f64::from(net.wn[unit * EMBED + index]) * x[index];
                }
                for index in 0..hidden_size {
                    z_sum += f64::from(net.uz[unit * hidden_size + index]) * hidden[index];
                    r_sum += f64::from(net.ur[unit * hidden_size + index]) * hidden[index];
                }
                let z = 1.0 / (1.0 + (-z_sum).exp());
                let r = 1.0 / (1.0 + (-r_sum).exp());
                for index in 0..hidden_size {
                    n_sum += f64::from(net.un[unit * hidden_size + index]) * r * hidden[index];
                }
                let n = n_sum.tanh();
                next[unit] = (1.0 - z) * n + z * hidden[unit];
            }
            hidden = next;
        }
        let mut logits = [0.0_f64; CLASSES];
        for class in 0..CLASSES {
            logits[class] = f64::from(net.b2[class]);
            for unit in 0..hidden_size {
                logits[class] += f64::from(net.w2[class * hidden_size + unit]) * hidden[unit];
            }
        }
        let max = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let sum: f64 = logits.iter().map(|value| (value - max).exp()).sum();
        let probability = (logits[target] - max).exp() / sum;
        -probability.ln()
    }

    #[test]
    fn backpropagation_matches_numeric_gradients() {
        let mut net = Net::new(0x1234_5678);
        for value in &mut net.uz {
            *value *= 0.1;
        }
        let tokens = token_ids("speed 12 cps");
        let target = Intent::Speed.index();
        let (_, grads) = net.loss_and_grads(&tokens, target);

        const EPSILON: f64 = 1.0e-4;
        macro_rules! check {
            ($field:ident, $index:expr, $analytic:expr) => {{
                let index = $index;
                let analytic = f64::from($analytic);
                let original = net.$field[index];
                net.$field[index] = original + EPSILON as f32;
                let plus = loss64(&net, &tokens, target);
                net.$field[index] = original - EPSILON as f32;
                let minus = loss64(&net, &tokens, target);
                net.$field[index] = original;
                let numeric = (plus - minus) / (2.0 * EPSILON);
                assert!(
                    (numeric - analytic).abs() < 1.0e-2,
                    "{}[{index}]: analytic {analytic}, numeric {numeric}",
                    stringify!($field)
                );
            }};
        }

        for index in [3, 17, 63, 121] {
            check!(wz, index, grads.wz[index]);
        }
        for index in [5, 41, 87] {
            check!(uz, index, grads.uz[index]);
        }
        for index in [5, 41, 87] {
            check!(wr, index, grads.wr[index]);
        }
        for index in [5, 41, 87] {
            check!(ur, index, grads.ur[index]);
        }
        for index in [5, 41, 87] {
            check!(wn, index, grads.wn[index]);
        }
        for index in [5, 41, 87] {
            check!(un, index, grads.un[index]);
        }
        for index in [2, 7, 13] {
            check!(bz, index, grads.bz[index]);
        }
        for index in [2, 7, 13] {
            check!(br, index, grads.br[index]);
        }
        for index in [2, 7, 13] {
            check!(bn, index, grads.bn[index]);
        }
        for index in [0, 7, 19] {
            check!(w2, index, grads.w2[index]);
        }
        for index in [2, 11, 23] {
            check!(b2, index, grads.b2[index]);
        }
        let token = tokens[1];
        let row = grads
            .emb
            .iter()
            .find(|(id, _)| *id == token)
            .map(|(_, row)| *row)
            .expect("the token appears in the phrase");
        for offset in [0, 5, 15] {
            check!(emb, token * EMBED + offset, row[offset]);
        }
    }
}
