use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use egui;

use crate::i18n::{self, Key, Lang, Language};
use crate::ipc;
use crate::state::{Settings, Status};

/// Clicking changes its counters many times per second, so poll quickly while
/// a session runs and slowly when the window is only showing an idle daemon.
const ACTIVE_POLL_INTERVAL: Duration = Duration::from_millis(100);
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(1000);
/// While the window is hidden in the tray only the coarse session state shown
/// by the tray menu matters, so avoid waking the hidden frame for counters.
const HIDDEN_POLL_INTERVAL: Duration = Duration::from_millis(1000);
/// Re-send an unchanged status once a second while a session runs. This
/// doubles as a repaint heartbeat: if the software backend misses a paint
/// request, the window still refreshes and never shows stale "clicking
/// stopped" data. Idle sessions skip it so an unattended window stays asleep.
const STATUS_HEARTBEAT: Duration = Duration::from_millis(1000);
/// A bounded event queue keeps memory flat when the window is hidden in the
/// tray and the GUI cannot drain status updates.
const EVENT_QUEUE: usize = 32;

#[derive(Debug)]
pub enum Command {
    Start(Settings),
    Stop,
    Pause,
    Resume,
    Apply(Settings),
    SetHotkey(String),
    SetHoldHotkey(String),
    SetLanguage(Language),
    PauseHotkey,
    ResumeHotkey,
    RestartDaemon {
        hotkey: String,
        hold_hotkey: String,
        resume: Option<Settings>,
    },
    #[cfg(not(windows))]
    QuitDaemon,
    Wake,
    Shutdown,
}

#[derive(Debug)]
pub enum Event {
    Status(Arc<Status>),
    Offline(String),
    Error(String),
    #[cfg(not(windows))]
    Stopped,
}

pub struct Worker {
    pub commands: Sender<Command>,
    pub events: Receiver<Event>,
    pub handle: Option<thread::JoinHandle<()>>,
    stop: Arc<AtomicBool>,
}

impl Worker {
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }
}

struct Session {
    online: bool,
    last_offline: Option<String>,
    last_status: Option<Arc<Status>>,
    last_status_sent: Instant,
    hotkey: String,
    hold_hotkey: String,
    lang: Lang,
}

impl Worker {
    pub fn spawn(
        ctx: egui::Context,
        hotkey: String,
        hold_hotkey: String,
        language: Language,
        visible: Arc<AtomicBool>,
    ) -> std::io::Result<Self> {
        let (command_tx, command_rx) = channel();
        let (event_tx, event_rx) = sync_channel(EVENT_QUEUE);
        let lang = language.resolve();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();

        let handle = thread::Builder::new()
            .name("v-autoclicker-gui-ipc".to_string())
            .spawn(move || {
                run(
                    command_rx,
                    event_tx,
                    ctx,
                    hotkey,
                    hold_hotkey,
                    lang,
                    thread_stop,
                    visible,
                )
            })?;

        Ok(Self {
            commands: command_tx,
            events: event_rx,
            handle: Some(handle),
            stop,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    commands: Receiver<Command>,
    events: SyncSender<Event>,
    ctx: egui::Context,
    hotkey: String,
    hold_hotkey: String,
    lang: Lang,
    stop: Arc<AtomicBool>,
    visible: Arc<AtomicBool>,
) {
    let mut session = Session {
        online: false,
        last_offline: None,
        last_status: None,
        last_status_sent: Instant::now(),
        hotkey,
        hold_hotkey,
        lang,
    };
    let mut next_poll = Instant::now();

    // Bring the daemon up as soon as the window opens so clicking and the
    // global hotkey are usable without pressing any button. On Windows the
    // GUI owns the daemon; on Linux the daemon runs independently.
    ensure_daemon(&events, &ctx, &mut session);

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }

        let timeout = next_poll.saturating_duration_since(Instant::now());
        match commands.recv_timeout(timeout) {
            Ok(Command::Shutdown) => {
                let _ = ipc::send("HOTKEY_RESUME");
                let _ = ipc::send("OFF");
                #[cfg(windows)]
                let _ = ipc::send("QUIT");
                break;
            }
            Ok(command) => {
                handle_command(command, &events, &ctx, &mut session, &visible);
                next_poll = Instant::now() + poll_interval(&session, &visible);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if Instant::now() >= next_poll {
            poll(&events, &ctx, &mut session, &visible);
            next_poll = Instant::now() + poll_interval(&session, &visible);
        }
    }
}

fn poll_interval(session: &Session, visible: &AtomicBool) -> Duration {
    if !visible.load(Ordering::Relaxed) {
        return HIDDEN_POLL_INTERVAL;
    }
    let busy = session
        .last_status
        .as_ref()
        .is_some_and(|status| status.enabled || status.starting || status.paused);
    if busy {
        ACTIVE_POLL_INTERVAL
    } else {
        IDLE_POLL_INTERVAL
    }
}

fn handle_command(
    command: Command,
    events: &SyncSender<Event>,
    ctx: &egui::Context,
    session: &mut Session,
    visible: &AtomicBool,
) {
    #[cfg(not(windows))]
    let quit_daemon = matches!(command, Command::QuitDaemon);
    #[cfg(windows)]
    let quit_daemon = false;

    match command {
        Command::Start(settings) => {
            let command = settings.to_wire_command("ON");
            match ipc::send_or_spawn_with_hotkeys(
                &command,
                &session.hotkey,
                Some(session.hold_hotkey.as_str()),
            ) {
                Ok(response) => {
                    if let Err(error) = ipc::ensure_ok(&response) {
                        send_error(
                            events,
                            ctx,
                            message(session.lang, Key::WorkerStartClicks, format!("{error:#}")),
                        );
                    } else {
                        session.online = true;
                        session.last_offline = None;
                    }
                }
                Err(error) => send_error(
                    events,
                    ctx,
                    message(session.lang, Key::WorkerStartDaemon, format!("{error:#}")),
                ),
            }
        }
        Command::Stop => match send_checked("OFF") {
            Ok(()) => {
                session.online = true;
                session.last_offline = None;
            }
            Err(error) => {
                send_error(
                    events,
                    ctx,
                    message(session.lang, Key::WorkerStopClicks, format!("{error:#}")),
                );
            }
        },
        Command::Pause => {
            if session.online {
                apply_result(
                    send_checked("PAUSE"),
                    events,
                    ctx,
                    session,
                    Key::WorkerPauseClicks,
                );
            }
        }
        Command::Resume => {
            if session.online {
                apply_result(
                    send_checked("RESUME"),
                    events,
                    ctx,
                    session,
                    Key::WorkerResumeClicks,
                );
            }
        }
        Command::Apply(settings) => {
            if session.online {
                let command = settings.to_wire_command("SET");
                apply_result(
                    send_checked(&command),
                    events,
                    ctx,
                    session,
                    Key::WorkerApply,
                );
            }
        }
        Command::SetHotkey(next) => {
            session.hotkey = next;
            if session.online {
                let command = format!("HOTKEY {}", session.hotkey);
                apply_result(
                    send_checked(&command),
                    events,
                    ctx,
                    session,
                    Key::WorkerHotkey,
                );
            }
        }
        Command::SetHoldHotkey(next) => {
            session.hold_hotkey = next;
            if session.online {
                let command = if session.hold_hotkey.is_empty() {
                    String::from("HOLD_HOTKEY none")
                } else {
                    format!("HOLD_HOTKEY {}", session.hold_hotkey)
                };
                apply_result(
                    send_checked(&command),
                    events,
                    ctx,
                    session,
                    Key::WorkerHoldHotkey,
                );
            }
        }
        Command::SetLanguage(language) => {
            session.lang = language.resolve();
        }
        Command::PauseHotkey => {
            if session.online {
                apply_result(
                    send_checked("HOTKEY_PAUSE"),
                    events,
                    ctx,
                    session,
                    Key::WorkerPauseHotkey,
                );
            }
        }
        Command::ResumeHotkey => {
            if session.online {
                apply_result(
                    send_checked("HOTKEY_RESUME"),
                    events,
                    ctx,
                    session,
                    Key::WorkerResumeHotkey,
                );
            }
        }
        Command::RestartDaemon {
            hotkey: next_hotkey,
            hold_hotkey: next_hold_hotkey,
            resume,
        } => {
            session.hotkey = next_hotkey;
            session.hold_hotkey = next_hold_hotkey;
            let _ = ipc::send("OFF");
            let _ = ipc::send("QUIT");

            let deadline = Instant::now() + Duration::from_secs(3);
            let mut stopped = false;
            while Instant::now() < deadline {
                if ipc::send("STATUS").is_err() {
                    stopped = true;
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }

            if !stopped {
                send_error(
                    events,
                    ctx,
                    i18n::tr(session.lang, Key::WorkerStopOldDaemon).to_string(),
                );
                return;
            }

            match ipc::send_or_spawn_with_hotkeys(
                "STATUS",
                &session.hotkey,
                Some(session.hold_hotkey.as_str()),
            ) {
                Ok(response) => {
                    if let Err(error) = ipc::ensure_ok(&response) {
                        send_error(
                            events,
                            ctx,
                            message(session.lang, Key::WorkerRestartDaemon, format!("{error:#}")),
                        );
                        return;
                    }
                    if let Some(settings) = resume {
                        let command = settings.to_wire_command("ON");
                        if let Err(error) = send_checked(&command) {
                            send_error(
                                events,
                                ctx,
                                message(
                                    session.lang,
                                    Key::WorkerResumeFailed,
                                    format!("{error:#}"),
                                ),
                            );
                        }
                    }
                    session.online = true;
                    session.last_offline = None;
                    session.last_status = None;
                }
                Err(error) => send_error(
                    events,
                    ctx,
                    message(session.lang, Key::WorkerRestartDaemon, format!("{error:#}")),
                ),
            }
        }
        #[cfg(not(windows))]
        Command::QuitDaemon => {
            let _ = ipc::send("OFF");
            match send_checked("QUIT") {
                Ok(()) => {
                    session.online = false;
                    session.last_offline = None;
                    let _ = events.try_send(Event::Stopped);
                }
                Err(error) => {
                    send_error(
                        events,
                        ctx,
                        message(session.lang, Key::WorkerQuitFailed, format!("{error:#}")),
                    );
                }
            }
        }
        Command::Wake => {}
        Command::Shutdown => {}
    }

    if !quit_daemon {
        poll(events, ctx, session, visible);
    }
    ctx.request_repaint();
}

fn coarse_status(status: &Status) -> (bool, bool, bool) {
    (status.enabled, status.starting, status.paused)
}

/// Hidden windows only mirror the tray state, so a new status is forwarded
/// when the coarse state changed (or when there was no previous status).
fn hidden_status_changed(previous: Option<&Status>, status: &Status) -> bool {
    previous.is_none_or(|previous| coarse_status(previous) != coarse_status(status))
}

fn poll(
    events: &SyncSender<Event>,
    ctx: &egui::Context,
    session: &mut Session,
    visible: &AtomicBool,
) {
    match ipc::send("STATUS") {
        Ok(response) => match Status::from_wire(&response) {
            Ok(status) => {
                let status = Arc::new(status);
                session.online = true;
                session.last_offline = None;
                let hidden = !visible.load(Ordering::Relaxed);
                let changed = session.last_status.as_deref() != Some(status.as_ref());
                if hidden {
                    // A hidden window only feeds the tray menu: skip counter
                    // updates and heartbeats while the session state is the
                    // same, so clicking in the tray does not wake the GUI ten
                    // times a second.
                    if hidden_status_changed(session.last_status.as_deref(), status.as_ref()) {
                        // Keep the previous status if the queue is full so the
                        // next poll retries instead of waiting for another
                        // session transition to forward the new state. Sharing
                        // the allocation avoids copying the hotkey strings.
                        if events.try_send(Event::Status(Arc::clone(&status))).is_ok() {
                            session.last_status = Some(status);
                            session.last_status_sent = Instant::now();
                            ctx.request_repaint();
                        }
                    }
                    return;
                }
                // While clicking, counters change every poll and already force
                // a repaint. An idle window shows nothing new, so skip the
                // heartbeat and let the GUI sleep instead of redrawing once a
                // second for no visible change.
                let heartbeat = (status.enabled || status.starting)
                    && session.last_status_sent.elapsed() >= STATUS_HEARTBEAT;

                if changed || heartbeat {
                    if changed {
                        session.last_status = Some(Arc::clone(&status));
                    }
                    // Dropping a status when the queue is full is safe: the
                    // next heartbeat carries an even newer one.
                    let _ = events.try_send(Event::Status(status));
                    session.last_status_sent = Instant::now();
                    ctx.request_repaint();
                }
            }
            Err(error) => {
                send_error(
                    events,
                    ctx,
                    message(session.lang, Key::WorkerBadResponse, format!("{error:#}")),
                );
            }
        },
        Err(error) => {
            session.online = false;
            session.last_status = None;
            let message = format!("{error:#}");
            if session.last_offline.as_deref() != Some(message.as_str()) {
                session.last_offline = Some(message.clone());
                let _ = events.try_send(Event::Offline(message));
                ctx.request_repaint();
            }
        }
    }
}

fn send_checked(command: &str) -> anyhow::Result<()> {
    let response = ipc::send(command)?;
    ipc::ensure_ok(&response)
}

/// Reports a daemon command result: success clears any stale offline notice,
/// failure surfaces the localized error without blocking the GUI.
fn apply_result(
    result: anyhow::Result<()>,
    events: &SyncSender<Event>,
    ctx: &egui::Context,
    session: &mut Session,
    key: Key,
) {
    match result {
        Ok(()) => session.last_offline = None,
        Err(error) => send_error(
            events,
            ctx,
            message(session.lang, key, format!("{error:#}")),
        ),
    }
}

fn send_error(events: &SyncSender<Event>, ctx: &egui::Context, message: String) {
    let _ = events.try_send(Event::Error(message));
    ctx.request_repaint();
}

fn message(lang: Lang, key: Key, detail: impl std::fmt::Display) -> String {
    let detail = detail.to_string();
    i18n::tr(lang, key)
        .replace("{:#}", &detail)
        .replace("{}", &detail)
}

fn ensure_daemon(events: &SyncSender<Event>, ctx: &egui::Context, session: &mut Session) {
    match ipc::send_or_spawn_with_hotkeys(
        "STATUS",
        &session.hotkey,
        Some(session.hold_hotkey.as_str()),
    ) {
        Ok(response) => match ipc::ensure_ok(&response) {
            Ok(()) => {
                session.online = true;
                session.last_offline = None;
            }
            Err(error) => send_error(
                events,
                ctx,
                message(session.lang, Key::WorkerStartDaemon, format!("{error:#}")),
            ),
        },
        Err(error) => send_error(
            events,
            ctx,
            message(session.lang, Key::WorkerStartDaemon, format!("{error:#}")),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::PROTOCOL;

    fn status(enabled: bool, starting: bool, paused: bool, clicks: u64) -> Status {
        Status {
            protocol: PROTOCOL,
            enabled,
            paused,
            settings: Settings::default(),
            actual_cps: 12.0,
            clicks,
            session_clicks: clicks,
            session_elapsed_ms: clicks * 10,
            starting,
            delay_left_ms: 0,
            deadline_left_ms: 0,
            stop_reason: None,
            hotkey: String::new(),
            hotkey_active: String::new(),
            hold_hotkey: String::new(),
            hold_hotkey_active: String::new(),
            hold_active: false,
            hotkey_paused: false,
            hotkey_backend: String::new(),
            hotkey_fallback: String::new(),
            hotkey_error: None,
            last_error: None,
        }
    }

    fn session_with(last: Option<Status>) -> Session {
        Session {
            online: last.is_some(),
            last_offline: None,
            last_status: last.map(Arc::new),
            last_status_sent: Instant::now(),
            hotkey: String::new(),
            hold_hotkey: String::new(),
            lang: Lang::En,
        }
    }

    #[test]
    fn hidden_poll_interval_ignores_active_clicking() {
        let visible = AtomicBool::new(false);
        let session = session_with(Some(status(true, false, false, 10)));
        assert_eq!(poll_interval(&session, &visible), HIDDEN_POLL_INTERVAL);

        visible.store(true, Ordering::Relaxed);
        assert_eq!(poll_interval(&session, &visible), ACTIVE_POLL_INTERVAL);
        assert_eq!(
            poll_interval(&session_with(None), &visible),
            IDLE_POLL_INTERVAL
        );
        assert_eq!(
            poll_interval(&session_with(Some(status(false, false, true, 0))), &visible),
            ACTIVE_POLL_INTERVAL
        );

        visible.store(false, Ordering::Relaxed);
        assert_eq!(
            poll_interval(
                &session_with(Some(status(false, false, false, 0))),
                &visible
            ),
            HIDDEN_POLL_INTERVAL
        );
    }

    #[test]
    fn hidden_status_forwards_only_coarse_state_changes() {
        let previous = status(true, false, false, 5);
        assert!(hidden_status_changed(None, &previous));
        assert!(!hidden_status_changed(
            Some(&previous),
            &status(true, false, false, 500)
        ));
        assert!(hidden_status_changed(
            Some(&previous),
            &status(false, false, false, 5)
        ));
        assert!(hidden_status_changed(
            Some(&previous),
            &status(true, true, false, 5)
        ));
        assert!(hidden_status_changed(
            Some(&previous),
            &status(true, false, true, 5)
        ));
    }
}
