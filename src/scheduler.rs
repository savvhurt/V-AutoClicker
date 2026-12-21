use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::backend::{Backend, ScreenBounds};
use crate::state::{ClickMode, Point, Settings, SharedState, Snapshot, StopReason};

const MAX_SLEEP_SLICE: Duration = Duration::from_millis(20);
const MIN_PERIOD: Duration = Duration::from_millis(1);
const MAX_PERIOD: Duration = Duration::from_secs(3600);
const MIN_HOLD: Duration = Duration::from_micros(100);
const RELEASE_GAP: Duration = Duration::from_micros(200);
const MULTI_CLICK_GAP: Duration = Duration::from_millis(40);
/// Random mode ignores the hold slider: a short, predictable press is enough
/// and the only parameter the user controls there is the interval.
const RANDOM_HOLD: Duration = Duration::from_millis(10);
/// Keep random points away from the very edge of the desktop, where hot
/// corners and resize borders live.
const RANDOM_MARGIN: i32 = 8;

/// Linux condvar timeouts already use high-resolution timers, so a long busy
/// wait only burns CPU: at 1000 CPS a 200 us margin cost ~0.3 ms per click.
/// 50 us still covers an early wake-up without spinning on the common path.
#[cfg(target_os = "linux")]
const SPIN_MARGIN: Duration = Duration::from_micros(50);

#[cfg(windows)]
const SPIN_MARGIN: Duration = Duration::from_millis(1);

#[cfg(not(any(target_os = "linux", windows)))]
const SPIN_MARGIN: Duration = Duration::from_millis(1);

pub fn run(shared: Arc<SharedState>, mut backend: Box<dyn Backend>) {
    let mut rng = Rng::new();

    loop {
        let snapshot = shared.snapshot();
        if snapshot.quit {
            break;
        }
        if !snapshot.enabled {
            shared.wait_for_change(snapshot.version);
            continue;
        }
        click_series(&shared, backend.as_mut(), snapshot, &mut rng);
    }
}

enum Burst {
    Completed,
    Interrupted,
    Limit,
}

fn click_series(shared: &SharedState, backend: &mut dyn Backend, initial: Snapshot, rng: &mut Rng) {
    if !shared.wait_for_start(initial.version) {
        return;
    }

    let mut deadline = Instant::now();
    let mut sequence_index = 0usize;
    let mut bounds: Option<ScreenBounds> = None;

    loop {
        let snapshot = shared.snapshot();
        if !snapshot.enabled || snapshot.quit || snapshot.version != initial.version {
            break;
        }

        let settings = snapshot.settings;

        // Hold mode is not a click series: press once and keep the button
        // down until the session stops or the settings change.
        if settings.mode == ClickMode::Hold {
            hold_button(shared, backend, settings, initial.version);
            break;
        }

        let period = jittered_period(settings, rng);
        let hold = if settings.mode == ClickMode::Random {
            clamp_hold(RANDOM_HOLD, period)
        } else {
            clamp_hold(settings.hold, period)
        };

        if !sleep_until(deadline, shared, initial.version) {
            break;
        }

        let outcome = match settings.mode {
            ClickMode::Cursor | ClickMode::Point => {
                let target = if settings.mode == ClickMode::Point {
                    settings
                        .target
                        .map(|point| spread_point(point, settings.spread_px, None, rng))
                } else {
                    None
                };
                if !move_to_target(shared, backend, target) {
                    break;
                }
                click_burst(shared, backend, settings, hold, initial.version)
            }
            ClickMode::Keys => {
                if !backend.supports_keys() {
                    shared.set_error("sending keys is not supported on this platform".to_string());
                    shared.off();
                    break;
                }
                click_burst(shared, backend, settings, hold, initial.version)
            }
            ClickMode::Sequence => {
                let count = settings.point_count();
                if count == 0 {
                    shared.set_error("sequence mode has no points".to_string());
                    shared.off();
                    break;
                }
                let point = settings
                    .point_at(sequence_index % count)
                    .map(|point| spread_point(point, settings.spread_px, None, rng));
                sequence_index = (sequence_index + 1) % count;
                if !move_to_target(shared, backend, point) {
                    break;
                }
                click_burst(shared, backend, settings, hold, initial.version)
            }
            ClickMode::Random => {
                let point = match bounds {
                    Some(bounds) => random_point(bounds, rng),
                    None => match backend.screen_bounds() {
                        Ok(found) if !found.is_empty() => {
                            bounds = Some(found);
                            random_point(found, rng)
                        }
                        Ok(_) => {
                            shared.set_error("the desktop has no clickable area".to_string());
                            shared.off();
                            break;
                        }
                        Err(error) => {
                            shared.set_error(format!("random clicking is unavailable: {error:#}"));
                            shared.off();
                            break;
                        }
                    },
                };
                let point = spread_point(point, settings.spread_px, bounds, rng);
                if !move_to_target(shared, backend, Some(point)) {
                    break;
                }
                // Random mode is a single click per interval.
                let mut single = settings;
                single.multi_click = 1;
                click_burst(shared, backend, single, hold, initial.version)
            }
            // Hold mode is handled before the period is computed.
            ClickMode::Hold => Burst::Interrupted,
        };

        match outcome {
            Burst::Completed => {}
            Burst::Limit => {
                shared.stop(StopReason::Limit);
                break;
            }
            Burst::Interrupted => break,
        }

        deadline += period;
        if deadline <= Instant::now() {
            deadline = Instant::now();
        }
    }
}

/// Press the selected button once and keep it down until the session ends.
///
/// The release always runs, including when the stop comes from the hotkey, a
/// settings change or daemon shutdown.
fn hold_button(shared: &SharedState, backend: &mut dyn Backend, settings: Settings, version: u64) {
    if let Err(error) = backend.press(settings.button) {
        shared.set_error(format!("press failed: {error:#}"));
        shared.off();
        return;
    }

    while !shared.wait_for_stop(version, MAX_SLEEP_SLICE) {}

    if let Err(error) = backend.release(settings.button) {
        shared.set_error(format!("release failed: {error:#}"));
        shared.off();
    }
}

fn click_burst(
    shared: &SharedState,
    backend: &mut dyn Backend,
    settings: Settings,
    hold: Duration,
    version: u64,
) -> Burst {
    // Key spam repeats one key press per period; the hidden multi-click
    // setting belongs to mouse modes and must not triple the key rate.
    let clicks = if settings.mode == ClickMode::Keys {
        1
    } else {
        settings.multi_click.max(1)
    };

    for index in 0..clicks {
        if let Err(error) = press_input(backend, settings) {
            shared.set_error(format!("press failed: {error:#}"));
            shared.off();
            return Burst::Interrupted;
        }

        // Even when the stop flag interrupts the hold, the button is
        // released immediately afterwards.
        let completed = sleep_until(Instant::now() + hold, shared, version);
        if let Err(error) = release_input(backend, settings) {
            shared.set_error(format!("release failed: {error:#}"));
            shared.off();
            return Burst::Interrupted;
        }

        let reached = shared.record_click();
        if !completed {
            return Burst::Interrupted;
        }
        if reached {
            return Burst::Limit;
        }

        if index + 1 < clicks && !sleep_until(Instant::now() + MULTI_CLICK_GAP, shared, version) {
            return Burst::Interrupted;
        }
    }

    Burst::Completed
}

fn press_input(backend: &mut dyn Backend, settings: Settings) -> anyhow::Result<()> {
    if settings.mode == ClickMode::Keys {
        backend.press_key(settings.key)
    } else {
        backend.press(settings.button)
    }
}

fn release_input(backend: &mut dyn Backend, settings: Settings) -> anyhow::Result<()> {
    if settings.mode == ClickMode::Keys {
        backend.release_key(settings.key)
    } else {
        backend.release(settings.button)
    }
}

fn move_to_target(shared: &SharedState, backend: &mut dyn Backend, target: Option<Point>) -> bool {
    let Some(target) = target else {
        return true;
    };

    if !backend.supports_target() {
        shared.set_error("clicking at a fixed point is not supported on this platform".to_string());
        shared.off();
        return false;
    }

    if let Err(error) = backend.move_to(target) {
        shared.set_error(format!("cursor move failed: {error:#}"));
        shared.off();
        return false;
    }

    true
}

fn jittered_period(settings: Settings, rng: &mut Rng) -> Duration {
    let base = match settings.mode {
        ClickMode::Sequence => settings.point_interval,
        // Random mode exposes exactly one setting, so the interval is exact:
        // no jitter is applied even if the hidden jitter value is non-zero.
        ClickMode::Random => {
            return settings.random_interval.clamp(MIN_PERIOD, MAX_PERIOD);
        }
        ClickMode::Cursor | ClickMode::Point | ClickMode::Hold | ClickMode::Keys => {
            Duration::from_secs_f64(1.0 / settings.cps)
        }
    };
    jittered_interval(base, settings.jitter_pct, rng)
}

/// Offset a target by a random vector inside +/- `spread_px` on each axis.
/// Random-mode points are clamped to the desktop bounds after spreading.
fn spread_point(
    point: Point,
    spread_px: u32,
    bounds: Option<ScreenBounds>,
    rng: &mut Rng,
) -> Point {
    if spread_px == 0 {
        return point;
    }
    let span = 2.0 * f64::from(spread_px) + 1.0;
    let offset = |rng: &mut Rng| (rng.next_f64() * span).floor() as i32 - spread_px as i32;
    let mut x = point.x.saturating_add(offset(rng));
    let mut y = point.y.saturating_add(offset(rng));
    if let Some(bounds) = bounds.filter(|bounds| !bounds.is_empty()) {
        let margin_x = RANDOM_MARGIN.min((bounds.width - 1).max(0) / 2);
        let margin_y = RANDOM_MARGIN.min((bounds.height - 1).max(0) / 2);
        x = x.clamp(bounds.x + margin_x, bounds.x + bounds.width - margin_x - 1);
        y = y.clamp(bounds.y + margin_y, bounds.y + bounds.height - margin_y - 1);
    }
    Point::new(x, y)
}

fn random_point(bounds: ScreenBounds, rng: &mut Rng) -> Point {
    let margin_x = RANDOM_MARGIN.min((bounds.width - 1).max(0) / 2);
    let margin_y = RANDOM_MARGIN.min((bounds.height - 1).max(0) / 2);
    let width = (bounds.width - 2 * margin_x).max(1);
    let height = (bounds.height - 2 * margin_y).max(1);

    let x = bounds.x + margin_x + (rng.next_f64() * width as f64).floor() as i32;
    let y = bounds.y + margin_y + (rng.next_f64() * height as f64).floor() as i32;
    Point::new(x, y)
}

fn jittered_interval(base: Duration, jitter_pct: f64, rng: &mut Rng) -> Duration {
    let jitter = if jitter_pct > 0.0 {
        (rng.next_f64() * 2.0 - 1.0) * jitter_pct / 100.0
    } else {
        0.0
    };

    // A 100% jitter may not collapse the interval to zero and turn the
    // clicker into a burst generator.
    let factor = (1.0 + jitter).max(0.1);
    Duration::from_secs_f64(base.as_secs_f64() * factor).clamp(MIN_PERIOD, MAX_PERIOD)
}

fn clamp_hold(requested: Duration, period: Duration) -> Duration {
    let max_hold = period.saturating_sub(RELEASE_GAP);
    requested
        .min(max_hold)
        .max(MIN_HOLD)
        .min(period.max(MIN_HOLD))
}

fn sleep_until(deadline: Instant, shared: &SharedState, version: u64) -> bool {
    loop {
        if shared.should_stop(version) {
            return false;
        }

        let now = Instant::now();
        if now >= deadline {
            return true;
        }

        let remaining = deadline - now;
        if remaining > SPIN_MARGIN {
            let wait = (remaining - SPIN_MARGIN).min(MAX_SLEEP_SLICE);
            if shared.wait_for_stop(version, wait) {
                return false;
            }
        } else {
            std::hint::spin_loop();
        }
    }
}

struct Rng(u64);

impl Rng {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0);
        let seed = nanos ^ (std::process::id() as u64).rotate_left(32) ^ 0x9E37_79B9_7F4A_7C15;
        Self(if seed == 0 { 1 } else { seed })
    }

    fn next_u64(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value >> 12;
        value ^= value << 25;
        value ^= value >> 27;
        self.0 = value;
        value.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use super::*;
    use crate::state::{Button, Point};

    struct MockBackend {
        presses: Arc<AtomicUsize>,
        releases: Arc<AtomicUsize>,
        moves: Arc<Mutex<Vec<Point>>>,
        bounds: ScreenBounds,
        down: bool,
    }

    impl MockBackend {
        #[allow(clippy::type_complexity)]
        fn new() -> (
            Self,
            Arc<AtomicUsize>,
            Arc<AtomicUsize>,
            Arc<Mutex<Vec<Point>>>,
        ) {
            let presses = Arc::new(AtomicUsize::new(0));
            let releases = Arc::new(AtomicUsize::new(0));
            let moves = Arc::new(Mutex::new(Vec::new()));
            (
                Self {
                    presses: presses.clone(),
                    releases: releases.clone(),
                    moves: moves.clone(),
                    bounds: ScreenBounds {
                        x: -1920,
                        y: -120,
                        width: 3840,
                        height: 1200,
                    },
                    down: false,
                },
                presses,
                releases,
                moves,
            )
        }
    }

    impl Backend for MockBackend {
        fn press(&mut self, _button: Button) -> anyhow::Result<()> {
            assert!(!self.down, "press while the button is already down");
            self.down = true;
            self.presses.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        fn release(&mut self, _button: Button) -> anyhow::Result<()> {
            assert!(self.down, "release without a matching press");
            self.down = false;
            self.releases.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        fn move_to(&mut self, point: Point) -> anyhow::Result<()> {
            self.moves.lock().unwrap().push(point);
            Ok(())
        }

        fn supports_target(&self) -> bool {
            true
        }

        fn screen_bounds(&mut self) -> anyhow::Result<ScreenBounds> {
            Ok(self.bounds)
        }
    }

    #[allow(clippy::type_complexity)]
    fn spawn_clicker(
        settings: Settings,
    ) -> (
        Arc<SharedState>,
        Arc<AtomicUsize>,
        Arc<AtomicUsize>,
        Arc<Mutex<Vec<Point>>>,
        thread::JoinHandle<()>,
    ) {
        let shared = Arc::new(SharedState::new(settings, true));
        let (backend, presses, releases, moves) = MockBackend::new();
        let thread_shared = shared.clone();
        let handle = thread::spawn(move || run(thread_shared, Box::new(backend)));
        (shared, presses, releases, moves, handle)
    }

    #[test]
    fn limit_stops_after_exactly_the_requested_number_of_clicks() {
        let settings = Settings::new(1000.0, Button::Left, 0.2, 0.0)
            .unwrap()
            .with_limit(5)
            .unwrap();
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(2);
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }

        let status = shared.status();
        assert!(!status.enabled, "limit should stop the session");
        assert_eq!(status.stop_reason, Some(StopReason::Limit));
        assert_eq!(presses.load(Ordering::SeqCst), 5);
        assert_eq!(
            presses.load(Ordering::SeqCst),
            releases.load(Ordering::SeqCst)
        );

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn hold_mode_keeps_the_button_down_until_the_session_stops() {
        let settings = Settings::default().with_mode(ClickMode::Hold);
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(2);
        while presses.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(presses.load(Ordering::SeqCst), 1, "one press is expected");

        thread::sleep(Duration::from_millis(40));
        assert_eq!(
            releases.load(Ordering::SeqCst),
            0,
            "the button must stay down while the session runs"
        );

        shared.off();
        let deadline = Instant::now() + Duration::from_secs(2);
        while releases.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(presses.load(Ordering::SeqCst), 1);
        assert_eq!(
            releases.load(Ordering::SeqCst),
            1,
            "stopping must release the held button"
        );

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn delay_waits_before_the_first_click() {
        let settings = Settings::new(1000.0, Button::Left, 0.2, 0.0)
            .unwrap()
            .with_limit(1)
            .unwrap()
            .with_delay_ms(150.0)
            .unwrap();
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);
        let started = Instant::now();

        thread::sleep(Duration::from_millis(50));
        assert_eq!(presses.load(Ordering::SeqCst), 0);

        let deadline = Instant::now() + Duration::from_secs(2);
        while presses.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }

        // The release happens after the configured hold, so wait for the
        // worker to finish the click instead of racing it on a loaded runner.
        let release_deadline = Instant::now() + Duration::from_secs(2);
        while releases.load(Ordering::SeqCst) == 0 && Instant::now() < release_deadline {
            thread::sleep(Duration::from_millis(2));
        }

        assert!(started.elapsed() >= Duration::from_millis(130));
        assert_eq!(presses.load(Ordering::SeqCst), 1);
        assert_eq!(
            presses.load(Ordering::SeqCst),
            releases.load(Ordering::SeqCst)
        );

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn stopping_during_the_start_delay_cancels_the_session() {
        let settings = Settings::default().with_delay_ms(300.0).unwrap();
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);

        thread::sleep(Duration::from_millis(50));
        shared.off();
        thread::sleep(Duration::from_millis(400));

        assert_eq!(presses.load(Ordering::SeqCst), 0);
        assert_eq!(releases.load(Ordering::SeqCst), 0);
        assert!(!shared.status().enabled);
        assert_eq!(shared.status().stop_reason, Some(StopReason::Manual));

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn hold_never_exceeds_the_period() {
        let period = Duration::from_millis(1);
        let hold = clamp_hold(Duration::from_millis(10), period);
        assert!(hold < period);
        assert!(hold >= MIN_HOLD);
    }

    #[test]
    fn jitter_stays_inside_the_requested_band() {
        let settings = Settings::new(50.0, Button::Left, 10.0, 25.0).unwrap();
        let mut rng = Rng::new();
        let nominal = 1.0 / settings.cps;
        for _ in 0..10_000 {
            let period = jittered_period(settings, &mut rng).as_secs_f64();
            assert!(period >= nominal * 0.75 - 1e-9);
            assert!(period <= nominal * 1.25 + 1e-9);
        }
    }

    #[test]
    fn extreme_jitter_does_not_collapse_the_period() {
        let settings = Settings::new(50.0, Button::Left, 10.0, 100.0).unwrap();
        let mut rng = Rng::new();
        let nominal = 1.0 / settings.cps;
        for _ in 0..10_000 {
            let period = jittered_period(settings, &mut rng).as_secs_f64();
            assert!(period >= nominal * 0.1 - 1e-9);
            assert!(period <= nominal * 2.0 + 1e-9);
        }
    }

    #[test]
    fn presses_and_releases_are_paired() {
        let settings = Settings::new(200.0, Button::Left, 1.0, 0.0).unwrap();
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);

        thread::sleep(Duration::from_millis(150));
        shared.quit();
        handle.join().unwrap();

        let presses = presses.load(Ordering::SeqCst);
        let releases = releases.load(Ordering::SeqCst);
        assert!(presses >= 10, "expected several clicks, got {presses}");
        assert_eq!(presses, releases);
    }

    #[test]
    fn stopping_during_a_hold_releases_the_button() {
        let settings = Settings::new(1.0, Button::Left, 400.0, 0.0).unwrap();
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(2);
        while presses.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(presses.load(Ordering::SeqCst) >= 1);

        thread::sleep(Duration::from_millis(20));
        let stopped_at = Instant::now();
        shared.off();

        let release_deadline = Instant::now() + Duration::from_secs(1);
        while releases.load(Ordering::SeqCst) == 0 && Instant::now() < release_deadline {
            thread::sleep(Duration::from_millis(2));
        }

        let presses = presses.load(Ordering::SeqCst);
        let releases = releases.load(Ordering::SeqCst);
        assert_eq!(presses, releases);
        assert!(
            stopped_at.elapsed() < Duration::from_millis(250),
            "release took {:?}",
            stopped_at.elapsed()
        );

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn a_session_timer_releases_a_held_button() {
        let settings = Settings::default().with_mode(ClickMode::Hold);
        let shared = Arc::new(SharedState::new(settings, false));
        let (backend, presses, releases, _moves) = MockBackend::new();
        let thread_shared = shared.clone();
        let handle = thread::spawn(move || run(thread_shared, Box::new(backend)));

        shared.stop_after(Some(Duration::from_millis(30)));
        shared.toggle();

        let deadline = Instant::now() + Duration::from_secs(2);
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        let status = shared.status();
        assert!(!status.enabled);
        assert_eq!(status.stop_reason, Some(StopReason::Timer));
        assert_eq!(presses.load(Ordering::SeqCst), 1);

        while releases.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(releases.load(Ordering::SeqCst), 1);

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn multi_click_sends_a_series_and_counts_each_click() {
        let settings = Settings::new(50.0, Button::Left, 1.0, 0.0)
            .unwrap()
            .with_multi_click(3)
            .unwrap()
            .with_limit(3)
            .unwrap();
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(2);
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }

        let status = shared.status();
        assert!(!status.enabled);
        assert_eq!(status.stop_reason, Some(StopReason::Limit));
        assert_eq!(presses.load(Ordering::SeqCst), 3);
        assert_eq!(releases.load(Ordering::SeqCst), 3);

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn multi_click_stops_mid_burst_when_the_limit_is_reached() {
        let settings = Settings::new(50.0, Button::Left, 1.0, 0.0)
            .unwrap()
            .with_multi_click(3)
            .unwrap()
            .with_limit(2)
            .unwrap();
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(2);
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(presses.load(Ordering::SeqCst), 2);
        assert_eq!(releases.load(Ordering::SeqCst), 2);
        assert_eq!(shared.status().stop_reason, Some(StopReason::Limit));

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn target_is_moved_before_the_burst() {
        let point = Point::new(10, -20);
        let settings = Settings::new(50.0, Button::Left, 1.0, 0.0)
            .unwrap()
            .with_mode(ClickMode::Point)
            .with_target(Some(point))
            .unwrap()
            .with_limit(1)
            .unwrap();
        let (shared, presses, _releases, moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(2);
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(presses.load(Ordering::SeqCst), 1);
        assert_eq!(*moves.lock().unwrap(), vec![point]);

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn sequence_cycles_through_points_in_order() {
        let points = [Point::new(10, 20), Point::new(30, 40), Point::new(-5, -6)];
        let settings = Settings::new(50.0, Button::Left, 0.2, 0.0)
            .unwrap()
            .with_mode(ClickMode::Sequence)
            .with_points(&points)
            .unwrap()
            .with_point_interval_ms(20)
            .unwrap()
            .with_limit(6)
            .unwrap();
        let (shared, presses, releases, moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(3);
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }

        let status = shared.status();
        assert_eq!(status.stop_reason, Some(StopReason::Limit));
        assert_eq!(presses.load(Ordering::SeqCst), 6);
        assert_eq!(releases.load(Ordering::SeqCst), 6);
        assert_eq!(
            *moves.lock().unwrap(),
            vec![
                points[0], points[1], points[2], points[0], points[1], points[2]
            ]
        );

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn sequence_without_points_stops_with_an_error() {
        let settings = Settings::new(50.0, Button::Left, 1.0, 0.0)
            .unwrap()
            .with_mode(ClickMode::Sequence);
        let (shared, presses, _releases, _moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(2);
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(presses.load(Ordering::SeqCst), 0);
        assert_eq!(shared.status().stop_reason, Some(StopReason::Manual));
        assert!(
            shared
                .status()
                .last_error
                .as_deref()
                .is_some_and(|error| error.contains("no points"))
        );

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn sequence_interval_sets_the_period() {
        let settings = Settings::new(50.0, Button::Left, 0.2, 0.0)
            .unwrap()
            .with_mode(ClickMode::Sequence)
            .with_points(&[Point::new(1, 1), Point::new(2, 2)])
            .unwrap()
            .with_point_interval_ms(250)
            .unwrap()
            .with_limit(2)
            .unwrap();
        let (shared, presses, _releases, _moves, handle) = spawn_clicker(settings);
        let started = Instant::now();

        let deadline = Instant::now() + Duration::from_secs(3);
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(presses.load(Ordering::SeqCst), 2);
        assert!(started.elapsed() >= Duration::from_millis(230));

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn random_points_stay_inside_the_inset_desktop() {
        let bounds = ScreenBounds {
            x: -1920,
            y: -200,
            width: 3840,
            height: 1280,
        };
        let mut rng = Rng::new();

        for _ in 0..10_000 {
            let point = random_point(bounds, &mut rng);
            assert!(point.x >= bounds.x + RANDOM_MARGIN);
            assert!(point.x < bounds.x + bounds.width - RANDOM_MARGIN);
            assert!(point.y >= bounds.y + RANDOM_MARGIN);
            assert!(point.y < bounds.y + bounds.height - RANDOM_MARGIN);
        }
    }

    #[test]
    fn random_points_handle_tiny_desktops() {
        let bounds = ScreenBounds {
            x: 5,
            y: 7,
            width: 4,
            height: 3,
        };
        let mut rng = Rng::new();
        for _ in 0..100 {
            let point = random_point(bounds, &mut rng);
            assert!((5..9).contains(&point.x));
            assert!((7..10).contains(&point.y));
        }
    }

    #[test]
    fn random_interval_ignores_jitter_and_hold_sliders() {
        let settings = Settings::new(50.0, Button::Left, 4000.0, 100.0)
            .unwrap()
            .with_mode(ClickMode::Random)
            .with_random_interval_ms(750)
            .unwrap();
        let mut rng = Rng::new();
        for _ in 0..100 {
            assert_eq!(
                jittered_period(settings, &mut rng),
                Duration::from_millis(750)
            );
        }
    }

    #[test]
    fn random_mode_clicks_single_points_within_bounds() {
        let settings = Settings::new(50.0, Button::Left, 1.0, 0.0)
            .unwrap()
            .with_mode(ClickMode::Random)
            .with_random_interval_ms(10)
            .unwrap()
            // Random mode must ignore the multi-click value.
            .with_multi_click(3)
            .unwrap()
            .with_limit(3)
            .unwrap();
        let (shared, presses, releases, moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(2);
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(presses.load(Ordering::SeqCst), 3);
        assert_eq!(releases.load(Ordering::SeqCst), 3);
        assert_eq!(shared.status().stop_reason, Some(StopReason::Limit));

        let moves = moves.lock().unwrap();
        assert_eq!(moves.len(), 3);
        for point in moves.iter() {
            assert!((-1920 + RANDOM_MARGIN..-1920 + 3840 - RANDOM_MARGIN).contains(&point.x));
            assert!((-120 + RANDOM_MARGIN..-120 + 1200 - RANDOM_MARGIN).contains(&point.y));
        }

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn pausing_hold_mode_releases_the_button_and_resume_presses_it_again() {
        let settings = Settings::default().with_mode(ClickMode::Hold);
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(2);
        while presses.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(presses.load(Ordering::SeqCst), 1);

        assert!(shared.pause());
        while releases.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        let paused = shared.status();
        assert!(paused.paused);
        assert!(!paused.enabled);

        // While paused the scheduler must not press again spontaneously.
        thread::sleep(Duration::from_millis(40));
        assert_eq!(presses.load(Ordering::SeqCst), 1);

        assert!(shared.resume());
        while presses.load(Ordering::SeqCst) < 2 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(presses.load(Ordering::SeqCst), 2);
        assert!(!shared.status().hold_active);

        shared.off();
        while releases.load(Ordering::SeqCst) < 2 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(presses.load(Ordering::SeqCst), 2);
        assert_eq!(releases.load(Ordering::SeqCst), 2);

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn pausing_during_the_start_delay_freezes_the_countdown() {
        let settings = Settings::new(1000.0, Button::Left, 0.2, 0.0)
            .unwrap()
            .with_limit(1)
            .unwrap()
            .with_delay_ms(400.0)
            .unwrap();
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);

        assert!(shared.pause());
        let paused = shared.status();
        assert!(paused.paused);
        assert!(paused.delay_left_ms > 200);

        thread::sleep(Duration::from_millis(450));
        assert_eq!(presses.load(Ordering::SeqCst), 0);
        assert_eq!(shared.status().delay_left_ms, paused.delay_left_ms);

        assert!(shared.resume());
        let deadline = Instant::now() + Duration::from_secs(2);
        while presses.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        while releases.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(presses.load(Ordering::SeqCst), 1);
        assert_eq!(releases.load(Ordering::SeqCst), 1);

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn pause_and_resume_preserve_the_limit_count() {
        let settings = Settings::new(5.0, Button::Left, 1.0, 0.0)
            .unwrap()
            .with_limit(2)
            .unwrap();
        let (shared, presses, releases, _moves, handle) = spawn_clicker(settings);

        let deadline = Instant::now() + Duration::from_secs(3);
        while shared.status().session_clicks == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert!(shared.pause());
        let paused_clicks = shared.status().session_clicks;
        assert!(paused_clicks >= 1);
        assert_eq!(presses.load(Ordering::SeqCst), paused_clicks as usize);

        thread::sleep(Duration::from_millis(300));
        let still = shared.status();
        assert_eq!(still.session_clicks, paused_clicks);
        assert_eq!(presses.load(Ordering::SeqCst), paused_clicks as usize);

        assert!(shared.resume());
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        let finished = shared.status();
        assert!(!finished.enabled);
        assert_eq!(finished.stop_reason, Some(StopReason::Limit));
        assert_eq!(finished.session_clicks, 2);
        assert_eq!(presses.load(Ordering::SeqCst), 2);
        assert_eq!(releases.load(Ordering::SeqCst), 2);

        shared.quit();
        handle.join().unwrap();
    }

    #[test]
    fn spread_point_stays_inside_the_requested_offsets() {
        let mut rng = Rng::new();
        let base = Point::new(100, -50);
        assert_eq!(spread_point(base, 0, None, &mut rng), base);
        for _ in 0..200 {
            let point = spread_point(base, 12, None, &mut rng);
            assert!((point.x - base.x).abs() <= 12);
            assert!((point.y - base.y).abs() <= 12);
        }
    }

    #[test]
    fn spread_point_clamps_random_clicks_to_the_screen() {
        let bounds = ScreenBounds {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        };
        let mut rng = Rng::new();
        for _ in 0..100 {
            let corner = spread_point(Point::new(0, 0), 100, Some(bounds), &mut rng);
            assert!((0..10).contains(&corner.x));
            assert!((0..10).contains(&corner.y));
            let far = spread_point(Point::new(9, 9), 100, Some(bounds), &mut rng);
            assert!((0..10).contains(&far.x));
            assert!((0..10).contains(&far.y));
        }
    }

    #[test]
    fn spread_offsets_point_targets_and_keeps_cursor_mode_unmoved() {
        let target = Point::new(500, 400);
        let settings = Settings::new(200.0, Button::Left, 0.2, 0.0)
            .unwrap()
            .with_mode(ClickMode::Point)
            .with_target(Some(target))
            .unwrap()
            .with_spread_px(20)
            .unwrap()
            .with_limit(4)
            .unwrap();
        let (shared, _presses, _releases, moves, handle) = spawn_clicker(settings);
        let deadline = Instant::now() + Duration::from_secs(3);
        while shared.status().enabled && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        let moved = moves.lock().unwrap().clone();
        assert_eq!(moved.len(), 4);
        assert!(moved.iter().any(|point| *point != target));
        for point in &moved {
            assert!((point.x - target.x).abs() <= 20);
            assert!((point.y - target.y).abs() <= 20);
        }
        shared.quit();
        handle.join().unwrap();
    }
}
