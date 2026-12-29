//! System tray integration shared by the Windows and Linux backends.
//!
//! Closing the window is intercepted through egui's viewport close event, so
//! both platforms share the same "hide instead of exit" decision in the GUI.
//! Platform backends only own the native tray icon and menu:
//!
//! * Windows mirrors the tray in a message-only window and a Win32 popup menu.
//! * Linux exports a StatusNotifierItem and a DBusMenu on the session bus.
//!
//! The GUI thread mirrors its state through [`set_snapshot`] and drains menu
//! actions through [`take_actions`]; the tray thread never touches settings.

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;

use crate::i18n::{Key, Lang};

/// Whether the current target implements a native tray icon.
pub const SUPPORTED: bool = cfg!(any(windows, target_os = "linux"));

/// One entry of the tray profile submenu. The key is the encoded
/// [`crate::gui::profiles::ActiveProfile`] so the tray thread can hand it back
/// without knowing about profile types. Sending the key instead of a menu
/// index keeps a click valid if a profile is renamed while the menu is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileItem {
    pub key: String,
    pub label: String,
}

/// Session state mirrored to the tray menu. Updated by the GUI thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub online: bool,
    pub running: bool,
    pub paused: bool,
    pub profiles: Vec<ProfileItem>,
    pub active: String,
}

/// A quick action requested from the tray. The GUI drains these on its own
/// thread so the worker and the draft settings stay single-owner.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Action {
    Toggle,
    Pause,
    Resume,
    Profile(String),
}

#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(not(any(windows, target_os = "linux")))]
#[path = "unsupported.rs"]
mod platform;

pub struct Tray {
    inner: Option<platform::Tray>,
    id: u64,
}

impl Tray {
    pub fn start(ctx: egui::Context, lang: Lang) -> Result<Self> {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        *LANG.lock().unwrap() = lang;
        *CONTEXT.lock().unwrap() = Some(ctx.clone());
        match platform::Tray::start(ctx, lang, id) {
            Ok(inner) => Ok(Self {
                inner: Some(inner),
                id,
            }),
            Err(error) => {
                clear_shared(id);
                Err(error)
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.inner.take();
        clear_shared(self.id);
    }
}

pub(super) static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static SNAPSHOT: Mutex<Option<Snapshot>> = Mutex::new(None);
static ACTIONS: Mutex<Vec<Action>> = Mutex::new(Vec::new());
static ACTIONS_PENDING: AtomicBool = AtomicBool::new(false);
static LANG: Mutex<Lang> = Mutex::new(Lang::En);
static CONTEXT: Mutex<Option<egui::Context>> = Mutex::new(None);
static ACTIVE_ID: AtomicU64 = AtomicU64::new(0);
/// Set by the tray Exit command so the close guard lets the window die.
static FORCE_EXIT: AtomicBool = AtomicBool::new(false);

fn clear_shared(id: u64) {
    // Only the owning tray may clear shared state: a quick disable/enable can
    // start a new tray before the old platform thread has fully exited.
    if ACTIVE_ID
        .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        *CONTEXT.lock().unwrap() = None;
        *SNAPSHOT.lock().unwrap() = None;
    }
}

pub(super) fn register_active(id: u64) {
    ACTIVE_ID.store(id, Ordering::Release);
}

pub(super) fn context() -> Option<egui::Context> {
    CONTEXT.lock().unwrap().clone()
}

pub(super) fn language() -> Lang {
    *LANG.lock().unwrap()
}

pub(super) fn snapshot() -> Snapshot {
    SNAPSHOT.lock().unwrap().clone().unwrap_or_default()
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn force_exit_requested() -> bool {
    FORCE_EXIT.load(Ordering::Relaxed)
}

/// Refresh the session state shown by the tray menu. The GUI calls this every
/// frame, so only notify the platform backend when the mirrored state changed.
pub fn set_snapshot(snapshot: Snapshot) {
    let changed = {
        let mut current = SNAPSHOT.lock().unwrap();
        let changed = current.as_ref() != Some(&snapshot);
        if changed {
            *current = Some(snapshot);
        }
        changed
    };
    if changed {
        platform::snapshot_changed();
    }
}

pub fn set_language(lang: Lang) {
    *LANG.lock().unwrap() = lang;
    platform::language_changed();
}

/// Take the quick actions queued by the tray menu. Called once per GUI frame.
pub fn take_actions() -> Vec<Action> {
    if !ACTIONS_PENDING.swap(false, Ordering::AcqRel) {
        return Vec::new();
    }
    std::mem::take(&mut *ACTIONS.lock().unwrap())
}

pub(super) fn push_action(action: Action) {
    ACTIONS.lock().unwrap().push(action);
    ACTIONS_PENDING.store(true, Ordering::Release);
    // The window may be hidden: wake the GUI so it applies the action now
    // instead of on the next unrelated repaint.
    if let Some(ctx) = context() {
        ctx.request_repaint();
    }
}

/// Restore and focus the GUI window from a tray click or menu action.
pub fn show_window() {
    platform::show_window();
    if let Some(ctx) = context() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.request_repaint();
    }
}

/// Exit through the normal viewport close path, bypassing close-to-tray.
pub fn exit_app() {
    FORCE_EXIT.store(true, Ordering::Relaxed);
    if let Some(ctx) = context() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        ctx.request_repaint();
    } else {
        platform::force_close();
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn tray_tooltip(lang: Lang, snapshot: &Snapshot) -> String {
    let status_key = if !snapshot.online && !snapshot.running {
        Key::TrayStatusStopped
    } else if snapshot.paused {
        Key::TrayStatusPaused
    } else if snapshot.running {
        Key::TrayStatusRunning
    } else {
        Key::TrayStatusStopped
    };
    format!("V-AutoClicker — {}", crate::i18n::tr(lang, status_key))
}

#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub(super) fn log_error(message: impl AsRef<str>) {
    let directory = log_directory();
    let Some(directory) = directory else {
        return;
    };
    if std::fs::create_dir_all(&directory).is_err() {
        return;
    }

    let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join("tray.log"))
    else {
        return;
    };
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let _ = writeln!(file, "[{timestamp}] {}", message.as_ref());
}

fn log_directory() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        crate::platform::env_dir("APPDATA").map(|directory| directory.join("V-AutoClicker"))
    }
    #[cfg(target_os = "linux")]
    {
        let base = crate::platform::env_dir("XDG_STATE_HOME")
            .or_else(|| crate::platform::home_dir().map(|home| home.join(".local").join("state")));
        base.map(|directory| directory.join("v-autoclicker"))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::MutexGuard;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    struct QueueReset;

    impl Drop for QueueReset {
        fn drop(&mut self) {
            ACTIONS_PENDING.store(false, Ordering::Release);
            ACTIONS.lock().unwrap().clear();
        }
    }

    fn lock_queue() -> (MutexGuard<'static, ()>, QueueReset) {
        (
            TEST_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
            QueueReset,
        )
    }

    #[test]
    fn action_queue_takes_items_once_and_clear_afterwards() {
        let _test = lock_queue();
        assert!(take_actions().is_empty());
        assert!(!ACTIONS_PENDING.swap(false, Ordering::AcqRel));

        push_action(Action::Toggle);
        assert!(ACTIONS_PENDING.load(Ordering::Acquire));
        assert_eq!(take_actions(), vec![Action::Toggle]);
        assert!(!ACTIONS_PENDING.load(Ordering::Acquire));
        assert!(take_actions().is_empty());

        push_action(Action::Pause);
        push_action(Action::Profile("preset:default".to_string()));
        assert_eq!(
            take_actions(),
            vec![Action::Pause, Action::Profile("preset:default".to_string())]
        );
        assert!(take_actions().is_empty());
    }

    #[test]
    fn tooltip_tracks_session_state() {
        let snapshot = |online, running, paused| Snapshot {
            online,
            running,
            paused,
            profiles: Vec::new(),
            active: String::new(),
        };
        let expected = |key| format!("V-AutoClicker — {}", crate::i18n::tr(Lang::En, key));

        assert_eq!(
            tray_tooltip(Lang::En, &snapshot(true, true, false)),
            expected(Key::TrayStatusRunning)
        );
        assert_eq!(
            tray_tooltip(Lang::En, &snapshot(true, true, true)),
            expected(Key::TrayStatusPaused)
        );
        assert_eq!(
            tray_tooltip(Lang::En, &snapshot(true, false, false)),
            expected(Key::TrayStatusStopped)
        );
        assert_eq!(
            tray_tooltip(Lang::De, &snapshot(false, false, false)),
            format!(
                "V-AutoClicker — {}",
                crate::i18n::tr(Lang::De, Key::TrayStatusStopped)
            )
        );
    }
}
