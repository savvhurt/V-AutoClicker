//! Wayland global hotkeys through `org.freedesktop.portal.GlobalShortcuts`.
//!
//! The portal is the primary backend on Wayland: it does not need access to
//! input devices and works across KDE Plasma, GNOME 48+, Hyprland and other
//! portal hosts. If the portal service or the GlobalShortcuts interface is not
//! available, the caller falls back to the evdev backend.

use std::collections::VecDeque;
use std::fmt;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};

use super::linux::{
    HotkeyCommand, clear_wake_channel, create_wake_channel, drain_wake, respond,
    take_hotkey_command, wake_ready,
};
use crate::dbus::{Message, SyncConn, Value, Writer};
use crate::hotkey::Hotkey;
use crate::linux_desktop::{self, APP_ID};
use crate::state::SharedState;

const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS_IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";
const SESSION_IFACE: &str = "org.freedesktop.portal.Session";
const HOST_REGISTRY_IFACE: &str = "org.freedesktop.host.portal.Registry";

const READY_TIMEOUT: Duration = Duration::from_secs(5);
const CALL_TIMEOUT: Duration = Duration::from_secs(5);
const PAUSE_TIMEOUT: Duration = Duration::from_secs(30);

pub(super) enum StartError {
    Unavailable(String),
    Failed(String),
}

#[derive(Debug)]
struct CallError {
    name: Option<String>,
    detail: String,
}

impl CallError {
    fn unsupported(&self) -> bool {
        self.name.as_deref().is_some_and(|name| {
            name.contains("UnknownMethod")
                || name.contains("UnknownInterface")
                || name.contains("UnknownObject")
                || name.contains("UnknownProperty")
                || name.contains("ServiceUnknown")
                || name.contains("NameHasNoOwner")
                || name.contains("NotSupported")
        })
    }
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = &self.name {
            write!(f, "{}: {}", name, self.detail)
        } else {
            f.write_str(&self.detail)
        }
    }
}

impl std::error::Error for CallError {}

struct RequestResponse {
    code: u32,
    results: Value,
}

struct PortalClient {
    conn: SyncConn,
    queued: VecDeque<Message>,
    tokens: u32,
}

impl PortalClient {
    fn new(conn: SyncConn) -> Self {
        Self {
            conn,
            queued: VecDeque::new(),
            tokens: 0,
        }
    }

    fn next_token(&mut self, prefix: &str) -> String {
        self.tokens = self.tokens.wrapping_add(1);
        if self.tokens == 0 {
            self.tokens = 1;
        }
        format!(
            "v_autoclicker_{}_{prefix}_{}",
            std::process::id(),
            self.tokens
        )
    }

    fn send_call(
        &mut self,
        destination: &str,
        path: &str,
        interface: &str,
        member: &str,
        signature: &str,
        body: &Writer,
    ) -> Result<()> {
        let serial = self.conn.next_serial();
        let bytes = crate::dbus::method_call(
            serial,
            destination,
            path,
            interface,
            member,
            signature,
            body,
        );
        self.conn
            .stream
            .write_all(&bytes)
            .context("failed to write to the D-Bus session bus")
    }

    fn call_sync(
        &mut self,
        destination: &str,
        path: &str,
        interface: &str,
        member: &str,
        signature: &str,
        body: &Writer,
    ) -> std::result::Result<Vec<Value>, CallError> {
        let serial = self.conn.next_serial();
        let bytes = crate::dbus::method_call(
            serial,
            destination,
            path,
            interface,
            member,
            signature,
            body,
        );
        self.conn
            .stream
            .write_all(&bytes)
            .map_err(|error| CallError {
                name: None,
                detail: format!("failed to write to the D-Bus session bus: {error}"),
            })?;
        loop {
            let message = self.conn.read_message().map_err(|error| CallError {
                name: None,
                detail: error.to_string(),
            })?;
            if message.fields.reply_serial != Some(serial) {
                self.queued.push_back(message);
                continue;
            }
            match message.kind {
                2 => return Ok(message.body),
                3 => {
                    let detail = message
                        .body
                        .first()
                        .and_then(Value::as_str)
                        .unwrap_or("D-Bus call failed")
                        .to_string();
                    return Err(CallError {
                        name: message.fields.error_name,
                        detail,
                    });
                }
                _ => continue,
            }
        }
    }

    fn add_match(&mut self, interface: &str) -> Result<()> {
        let mut body = Writer::new();
        body.string(&format!("type='signal',interface='{interface}'"));
        self.call_sync(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "AddMatch",
            "s",
            &body,
        )
        .map_err(|error| anyhow!("failed to subscribe to {interface} signals: {error}"))?;
        Ok(())
    }

    fn register_app_id_call(&mut self) -> std::result::Result<(), CallError> {
        let mut body = Writer::new();
        body.string(APP_ID);
        body.array(8, |_| {});
        self.call_sync(
            PORTAL_DEST,
            PORTAL_PATH,
            HOST_REGISTRY_IFACE,
            "Register",
            "sa{sv}",
            &body,
        )
        .map(|_| ())
    }

    fn register_app_id(&mut self) -> std::result::Result<(), String> {
        // xdg-desktop-portal 1.20+ exposes this host registry so unsandboxed
        // applications can identify themselves to portals. Older portals
        // reject it with UnknownInterface; the portal may still work there.
        let error = match self.register_app_id_call() {
            Ok(()) => return Ok(()),
            Err(error) if error.unsupported() => return Ok(()),
            Err(error) => error,
        };

        // The registry resolves the ID through the XDG application directories.
        // Packaged installs already have the entry; portable and development
        // builds need a user entry before the retry. The portal notices a new
        // desktop file asynchronously through GAppInfoMonitor, so give it a
        // few short retries instead of failing on the first lookup.
        if let Err(install_error) = linux_desktop::ensure_menu_entry_for_current_exe() {
            return Err(format!(
                "the desktop portal could not register app id {APP_ID} ({error}); \
                 also failed to install {APP_ID}.desktop: {install_error:#}"
            ));
        }
        let mut last_error = error;
        for _ in 0..5 {
            thread::sleep(Duration::from_millis(100));
            match self.register_app_id_call() {
                Ok(()) => return Ok(()),
                Err(retry_error) if retry_error.unsupported() => return Ok(()),
                Err(retry_error) => last_error = retry_error,
            }
        }
        Err(format!(
            "the desktop portal could not register app id {APP_ID} \
             (ensure {APP_ID}.desktop is installed in an XDG data directory): {last_error}"
        ))
    }

    fn portal_version(&mut self) -> std::result::Result<u32, CallError> {
        let mut body = Writer::new();
        body.string(SHORTCUTS_IFACE);
        body.string("version");
        let reply = self.call_sync(
            PORTAL_DEST,
            PORTAL_PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
            "ss",
            &body,
        )?;
        let version = reply
            .first()
            .map(unwrap_variant)
            .and_then(Value::as_u32)
            .unwrap_or(0);
        Ok(version)
    }

    fn wait_response_sync(
        &mut self,
        request_path: &str,
    ) -> std::result::Result<RequestResponse, CallError> {
        if let Some(index) = self
            .queued
            .iter()
            .position(|message| parse_response(message, request_path).is_some())
        {
            let message = self
                .queued
                .remove(index)
                .expect("index came from the queue");
            if let Some(response) = parse_response(&message, request_path) {
                return Ok(response);
            }
        }
        loop {
            let message = self.conn.read_message().map_err(|error| CallError {
                name: None,
                detail: error.to_string(),
            })?;
            if let Some(response) = parse_response(&message, request_path) {
                return Ok(response);
            }
            self.queued.push_back(message);
        }
    }

    fn close_object(&mut self, path: &str, interface: &str, member: &str) {
        let _ = self.send_call(PORTAL_DEST, path, interface, member, "", &Writer::new());
    }
}

fn unwrap_variant(value: &Value) -> &Value {
    match value {
        Value::Variant(_, inner) => unwrap_variant(inner),
        other => other,
    }
}

fn dict_get<'a>(dict: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Array(entries) = dict else {
        return None;
    };
    for entry in entries {
        let Value::Struct(pair) = entry else {
            continue;
        };
        let [entry_key, value] = pair.as_slice() else {
            continue;
        };
        if entry_key.as_str() == Some(key) {
            return Some(unwrap_variant(value));
        }
    }
    None
}

fn parse_response(message: &Message, request_path: &str) -> Option<RequestResponse> {
    if message.kind != 4
        || message.fields.interface.as_deref() != Some(REQUEST_IFACE)
        || message.fields.member.as_deref() != Some("Response")
        || message.fields.path.as_deref() != Some(request_path)
    {
        return None;
    }
    let code = message.body.first().and_then(Value::as_u32)?;
    let results = message
        .body
        .get(1)
        .cloned()
        .unwrap_or(Value::Array(Vec::new()));
    Some(RequestResponse { code, results })
}

fn write_str_variant(writer: &mut Writer, key: &str, value: &str) {
    writer.align(8);
    writer.string(key);
    writer.signature("s");
    writer.string(value);
}

fn write_shortcut_properties(writer: &mut Writer, description: &str, trigger: Option<&str>) {
    writer.array(8, |writer| {
        write_str_variant(writer, "description", description);
        if let Some(trigger) = trigger {
            write_str_variant(writer, "preferred_trigger", trigger);
        }
    });
}

fn write_shortcut(writer: &mut Writer, id: &str, description: &str, trigger: Option<&str>) {
    writer.align(8);
    writer.string(id);
    write_shortcut_properties(writer, description, trigger);
}

struct PortalRuntime {
    client: PortalClient,
    shared: Arc<SharedState>,
    wake_read: UnixStream,
    toggle: Hotkey,
    hold: Option<Hotkey>,
    session: Option<String>,
    pending_bind: Option<String>,
    bound: bool,
    paused: bool,
    resume_deadline: Option<Instant>,
}

impl PortalRuntime {
    fn create_session(&mut self) -> std::result::Result<String, String> {
        let handle_token = self.client.next_token("create");
        let session_token = self.client.next_token("session");
        let mut body = Writer::new();
        body.array(8, |writer| {
            write_str_variant(writer, "handle_token", &handle_token);
            write_str_variant(writer, "session_handle_token", &session_token);
        });
        let reply = self
            .client
            .call_sync(
                PORTAL_DEST,
                PORTAL_PATH,
                SHORTCUTS_IFACE,
                "CreateSession",
                "a{sv}",
                &body,
            )
            .map_err(|error| format!("failed to create a global shortcuts session: {error}"))?;
        let request_path = reply
            .first()
            .and_then(Value::as_str)
            .ok_or_else(|| "the global shortcuts portal returned no request handle".to_string())?
            .to_string();
        let response = self
            .client
            .wait_response_sync(&request_path)
            .map_err(|error| format!("failed to create a global shortcuts session: {error}"))?;
        if response.code != 0 {
            return Err(format!(
                "the global shortcuts portal could not create a session (response {})",
                response.code
            ));
        }
        dict_get(&response.results, "session_handle")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .ok_or_else(|| "the global shortcuts portal returned no session handle".to_string())
    }

    fn bind_shortcuts(&mut self) -> std::result::Result<(), String> {
        let Some(session) = self.session.clone() else {
            return Err("the global shortcuts session is not open".to_string());
        };
        let handle_token = self.client.next_token("bind");
        let toggle_trigger = self.toggle.portal_trigger();
        let hold_trigger = self.hold.as_ref().map(Hotkey::portal_trigger);
        let mut body = Writer::new();
        body.string(&session);
        body.array(8, |writer| {
            write_shortcut(
                writer,
                "toggle",
                "Toggle clicking",
                toggle_trigger.as_deref(),
            );
            if self.hold.is_some() {
                write_shortcut(
                    writer,
                    "hold",
                    "Hold to click",
                    hold_trigger.as_ref().and_then(Option::as_deref),
                );
            }
        });
        body.string("");
        body.array(8, |writer| {
            write_str_variant(writer, "handle_token", &handle_token);
        });
        let reply = self
            .client
            .call_sync(
                PORTAL_DEST,
                PORTAL_PATH,
                SHORTCUTS_IFACE,
                "BindShortcuts",
                "oa(sa{sv})sa{sv}",
                &body,
            )
            .map_err(|error| format!("failed to bind global shortcuts: {error}"))?;
        let request_path = reply
            .first()
            .and_then(Value::as_str)
            .ok_or_else(|| "the global shortcuts portal returned no bind request".to_string())?
            .to_string();
        self.pending_bind = Some(request_path);
        Ok(())
    }

    fn stop_hold_session(&self) {
        if self.shared.hold_active() {
            self.shared.hold_release();
        }
    }

    fn close_session(&mut self) {
        self.stop_hold_session();
        if let Some(request) = self.pending_bind.take() {
            self.client.close_object(&request, REQUEST_IFACE, "Close");
        }
        if let Some(session) = self.session.take() {
            self.client.close_object(&session, SESSION_IFACE, "Close");
        }
        self.bound = false;
        self.shared.clear_hotkey_active();
        self.shared.clear_hold_hotkey_active();
    }

    fn start_session(&mut self) -> std::result::Result<(), String> {
        let session = self.create_session()?;
        self.session = Some(session);
        if let Err(error) = self.bind_shortcuts() {
            self.close_session();
            return Err(error);
        }
        Ok(())
    }

    fn restart_session(&mut self) -> std::result::Result<(), String> {
        self.close_session();
        self.start_session()
    }

    fn apply_shortcut_list(&mut self, shortcuts: Option<&Value>, report_missing: bool) {
        let toggle = shortcuts.and_then(|list| shortcut_trigger(list, "toggle"));
        let hold = shortcuts.and_then(|list| shortcut_trigger(list, "hold"));
        let mut missing = Vec::new();

        match toggle {
            Some(trigger) => {
                let label = trigger
                    .map(ToString::to_string)
                    .unwrap_or_else(|| self.toggle.to_string());
                self.shared.set_hotkey_active(label);
            }
            None => {
                self.shared.clear_hotkey_active();
                missing.push("toggle");
            }
        }

        if self.hold.is_some() {
            match hold {
                Some(trigger) => {
                    let label = trigger.map(ToString::to_string).unwrap_or_else(|| {
                        self.hold
                            .as_ref()
                            .map(ToString::to_string)
                            .unwrap_or_default()
                    });
                    self.shared.set_hold_hotkey_active(label);
                }
                None => {
                    self.shared.clear_hold_hotkey_active();
                    if report_missing {
                        missing.push("hold");
                    }
                }
            }
        } else {
            self.shared.clear_hold_hotkey_active();
        }

        if !missing.is_empty() {
            let message = if missing == ["toggle"] {
                "the portal did not bind the toggle shortcut".to_string()
            } else if missing == ["hold"] {
                "the portal did not bind the hold shortcut".to_string()
            } else {
                "the portal did not bind the requested shortcuts".to_string()
            };
            self.shared.set_hotkey_error(message);
        }
    }

    fn handle_message(&mut self, message: Message) {
        if message.kind == 4 {
            let interface = message.fields.interface.as_deref();
            let member = message.fields.member.as_deref();
            if interface == Some(REQUEST_IFACE) && member == Some("Response") {
                let path = message.fields.path.clone().unwrap_or_default();
                if self.pending_bind.as_deref() == Some(path.as_str()) {
                    self.pending_bind = None;
                    let response = parse_response(&message, &path);
                    self.handle_bind_response(response);
                }
                return;
            }
            if interface == Some(SHORTCUTS_IFACE) {
                let Some(session) = message.body.first().and_then(Value::as_str) else {
                    return;
                };
                if self.session.as_deref() != Some(session) {
                    return;
                }
                match member {
                    Some("Activated") => {
                        if let Some(id) = message.body.get(1).and_then(Value::as_str) {
                            match id {
                                "toggle" => {
                                    self.shared.toggle();
                                }
                                "hold" if self.hold.is_some() => {
                                    let _ = self.shared.hold_press();
                                }
                                _ => {}
                            }
                        }
                    }
                    Some("Deactivated") => {
                        if let Some(id) = message.body.get(1).and_then(Value::as_str) {
                            if id == "hold" && self.shared.hold_active() {
                                self.shared.hold_release();
                            }
                        }
                    }
                    Some("ShortcutsChanged") => {
                        let list = message.body.get(1);
                        self.apply_shortcut_list(list, false);
                    }
                    _ => {}
                }
                return;
            }
            if interface == Some(SESSION_IFACE) && member == Some("Closed") {
                if let Some(session) = message.fields.path.as_deref() {
                    if self.session.as_deref() == Some(session) {
                        self.stop_hold_session();
                        self.session = None;
                        self.pending_bind = None;
                        self.bound = false;
                        self.shared.clear_hotkey_active();
                        self.shared.clear_hold_hotkey_active();
                        self.shared.set_hotkey_error(
                            "the global shortcuts session was closed by the desktop portal",
                        );
                    }
                }
            }
        }
    }

    fn handle_bind_response(&mut self, response: Option<RequestResponse>) {
        let Some(response) = response else {
            return;
        };
        if response.code != 0 {
            let detail = dict_get(&response.results, "error")
                .and_then(Value::as_str)
                .map(|value| format!(": {value}"))
                .unwrap_or_default();
            let message = if response.code == 1 {
                "the global shortcuts request was cancelled".to_string()
            } else {
                format!(
                    "the global shortcuts request failed (response {}){detail}",
                    response.code
                )
            };
            self.close_session();
            self.shared.set_hotkey_error(message);
            return;
        }
        let shortcuts = dict_get(&response.results, "shortcuts");
        self.apply_shortcut_list(shortcuts, true);
        if self.shared.status().hotkey_active.is_empty() {
            self.close_session();
            if self.shared.status().hotkey_error.is_none() {
                self.shared
                    .set_hotkey_error("the portal did not bind the toggle shortcut");
            }
        } else {
            self.bound = true;
        }
    }

    fn handle_reload_toggle(&mut self) {
        let Some(combo) = self.shared.take_hotkey_request() else {
            respond(Ok(()));
            return;
        };
        let hotkey = match Hotkey::parse(&combo) {
            Ok(hotkey) => hotkey,
            Err(error) => {
                let message = format!("invalid hotkey: {error:#}");
                self.shared.set_hotkey_error(message.clone());
                respond(Err(message));
                return;
            }
        };
        let canonical = hotkey.to_string();
        if self
            .shared
            .status()
            .hold_hotkey
            .eq_ignore_ascii_case(&canonical)
        {
            let message = "the toggle and hold hotkeys must differ".to_string();
            self.shared.set_hotkey_error(message.clone());
            respond(Err(message));
            return;
        }
        if self.paused {
            self.toggle = hotkey;
            self.shared.clear_hotkey_active();
            respond(Ok(()));
            return;
        }
        if self.toggle == hotkey && self.bound {
            respond(Ok(()));
            return;
        }
        self.toggle = hotkey;
        match self.restart_session() {
            Ok(()) => respond(Ok(())),
            Err(error) => {
                self.shared.set_hotkey_error(error.clone());
                respond(Err(error));
            }
        }
    }

    fn handle_reload_hold(&mut self) {
        let Some(combo) = self.shared.take_hold_hotkey_request() else {
            respond(Ok(()));
            return;
        };
        let hold = if combo.trim().is_empty() {
            None
        } else {
            match Hotkey::parse(&combo) {
                Ok(hotkey) => Some(hotkey),
                Err(error) => {
                    let message = format!("invalid hold hotkey: {error:#}");
                    self.shared.set_hotkey_error(message.clone());
                    respond(Err(message));
                    return;
                }
            }
        };
        if let Some(hold) = &hold {
            if self
                .shared
                .hotkey_requested()
                .eq_ignore_ascii_case(&hold.to_string())
            {
                let message = "the toggle and hold hotkeys must differ".to_string();
                self.shared.set_hotkey_error(message.clone());
                respond(Err(message));
                return;
            }
        }
        if self.paused {
            self.hold = hold;
            self.shared.clear_hold_hotkey_active();
            respond(Ok(()));
            return;
        }
        if self.hold == hold && self.bound {
            respond(Ok(()));
            return;
        }
        self.hold = hold;
        match self.restart_session() {
            Ok(()) => respond(Ok(())),
            Err(error) => {
                self.shared.set_hotkey_error(error.clone());
                respond(Err(error));
            }
        }
    }

    fn handle_pause(&mut self) {
        self.close_session();
        self.paused = true;
        self.shared.set_hotkey_paused(true);
        self.resume_deadline = Some(Instant::now() + PAUSE_TIMEOUT);
        respond(Ok(()));
    }

    fn resume(&mut self, reply: bool) {
        if !self.paused {
            if reply {
                respond(Ok(()));
            }
            return;
        }
        self.paused = false;
        self.resume_deadline = None;
        self.shared.set_hotkey_paused(false);
        match self.restart_session() {
            Ok(()) => {
                if reply {
                    respond(Ok(()));
                }
            }
            Err(error) => {
                self.shared.set_hotkey_error(error.clone());
                if reply {
                    respond(Err(error));
                }
            }
        }
    }

    fn handle_command(&mut self, command: HotkeyCommand) {
        match command {
            HotkeyCommand::ReloadToggle => self.handle_reload_toggle(),
            HotkeyCommand::ReloadHold => self.handle_reload_hold(),
            HotkeyCommand::Pause => self.handle_pause(),
            HotkeyCommand::Resume => self.resume(true),
        }
    }

    fn run(mut self) {
        let dbus_fd = self.client.conn.stream.as_raw_fd();
        let wake_fd = self.wake_read.as_raw_fd();

        loop {
            loop {
                if let Some(message) = self.client.queued.pop_front() {
                    self.handle_message(message);
                    continue;
                }
                let mut fds = [libc::pollfd {
                    fd: dbus_fd,
                    events: libc::POLLIN,
                    revents: 0,
                }];
                let ready = unsafe { libc::poll(fds.as_mut_ptr(), 1, 0) };
                if ready > 0 && fds[0].revents & libc::POLLIN != 0 {
                    match self.client.conn.read_message() {
                        Ok(message) => self.handle_message(message),
                        Err(error) => {
                            self.stop_hold_session();
                            self.shared.set_hotkey_error(format!(
                                "the portal D-Bus connection failed: {error}"
                            ));
                            self.shared.clear_hotkey_active();
                            self.shared.clear_hold_hotkey_active();
                            return;
                        }
                    }
                    continue;
                }
                if ready > 0
                    && fds[0].revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0
                {
                    self.stop_hold_session();
                    self.shared
                        .set_hotkey_error("the portal D-Bus connection closed");
                    self.shared.clear_hotkey_active();
                    self.shared.clear_hold_hotkey_active();
                    return;
                }
                break;
            }

            if wake_ready(wake_fd) {
                drain_wake(&self.wake_read);
                if let Some(command) = take_hotkey_command() {
                    self.handle_command(command);
                }
            }

            if self
                .resume_deadline
                .is_some_and(|deadline| deadline <= Instant::now())
            {
                self.resume(false);
            }

            if self.shared.is_quit() {
                self.close_session();
                return;
            }

            let timeout_ms = match self.resume_deadline {
                Some(deadline) => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    i32::try_from(remaining.as_millis())
                        .unwrap_or(i32::MAX)
                        .max(1)
                }
                None => -1,
            };
            let mut fds = [
                libc::pollfd {
                    fd: dbus_fd,
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: wake_fd,
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let ready =
                unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
            if ready < 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                self.shared
                    .set_hotkey_error(format!("the portal hotkey poll failed: {error}"));
                self.stop_hold_session();
                self.shared.clear_hotkey_active();
                self.shared.clear_hold_hotkey_active();
                return;
            }
        }
    }
}

fn shortcut_trigger<'a>(shortcuts: &'a Value, id: &str) -> Option<Option<&'a str>> {
    let Value::Array(entries) = shortcuts else {
        return None;
    };
    for entry in entries {
        let Value::Struct(pair) = entry else {
            continue;
        };
        let [key, properties] = pair.as_slice() else {
            continue;
        };
        if key.as_str() != Some(id) {
            continue;
        }
        return Some(dict_get(properties, "trigger_description").and_then(Value::as_str));
    }
    None
}

pub(super) fn availability() -> std::result::Result<(), String> {
    let (mut conn, _) =
        SyncConn::connect().map_err(|error| format!("D-Bus session bus unavailable: {error:#}"))?;
    let mut body = Writer::new();
    body.string(SHORTCUTS_IFACE);
    body.string("version");
    let version = conn
        .call(
            PORTAL_DEST,
            PORTAL_PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
            "ss",
            &body,
        )
        .map_err(|error| format!("GlobalShortcuts portal unavailable: {error:#}"))?;
    let version = version
        .first()
        .map(unwrap_variant)
        .and_then(Value::as_u32)
        .ok_or_else(|| "GlobalShortcuts portal did not report a version".to_string())?;
    if version < 1 {
        return Err(format!(
            "GlobalShortcuts portal version {version} is too old"
        ));
    }
    Ok(())
}

pub(super) fn spawn_hotkey(
    shared: Arc<SharedState>,
    toggle: Hotkey,
    hold: Option<Hotkey>,
) -> std::result::Result<(), StartError> {
    if let Some(hold) = &hold {
        if hold.to_string() == toggle.to_string() {
            return Err(StartError::Failed(
                "the hold hotkey must differ from the toggle hotkey".to_string(),
            ));
        }
    }

    let wake_read =
        create_wake_channel().map_err(|error| StartError::Failed(format!("{error:#}")))?;
    let (ready_tx, ready_rx) = channel::<std::result::Result<(), StartError>>();
    let thread_shared = shared.clone();
    let spawned = thread::Builder::new()
        .name("portal-hotkeys".into())
        .spawn(move || {
            let initialize = || -> std::result::Result<PortalRuntime, StartError> {
                let (conn, _unique) = SyncConn::connect()
                    .map_err(|error| StartError::Unavailable(format!("{error:#}")))?;
                conn.stream
                    .set_read_timeout(Some(CALL_TIMEOUT))
                    .map_err(|error| StartError::Unavailable(format!("{error:#}")))?;
                conn.stream
                    .set_write_timeout(Some(CALL_TIMEOUT))
                    .map_err(|error| StartError::Unavailable(format!("{error:#}")))?;
                let mut client = PortalClient::new(conn);
                for interface in [SHORTCUTS_IFACE, REQUEST_IFACE, SESSION_IFACE] {
                    client
                        .add_match(interface)
                        .map_err(|error| StartError::Unavailable(format!("{error:#}")))?;
                }
                match client.portal_version() {
                    Ok(version) if version >= 1 => {}
                    Ok(version) => {
                        return Err(StartError::Unavailable(format!(
                            "the portal GlobalShortcuts version is {version}"
                        )));
                    }
                    Err(error) if error.unsupported() => {
                        return Err(StartError::Unavailable(format!(
                            "the portal has no GlobalShortcuts interface: {error}"
                        )));
                    }
                    Err(error) => {
                        return Err(StartError::Unavailable(format!(
                            "the desktop portal is unavailable: {error}"
                        )));
                    }
                }
                client.register_app_id().map_err(StartError::Unavailable)?;

                let mut runtime = PortalRuntime {
                    client,
                    shared: thread_shared,
                    wake_read,
                    toggle,
                    hold,
                    session: None,
                    pending_bind: None,
                    bound: false,
                    paused: false,
                    resume_deadline: None,
                };
                if let Err(error) = runtime.start_session() {
                    return Err(StartError::Unavailable(error));
                }
                Ok(runtime)
            };

            match initialize() {
                Ok(runtime) => {
                    let _ = ready_tx.send(Ok(()));
                    runtime.run();
                    clear_wake_channel();
                }
                Err(error) => {
                    let _ = ready_tx.send(Err(error));
                }
            }
        });

    if let Err(error) = spawned {
        clear_wake_channel();
        return Err(StartError::Failed(format!(
            "failed to start the portal hotkey thread: {error}"
        )));
    }

    match ready_rx.recv_timeout(READY_TIMEOUT) {
        Ok(Ok(())) => {
            shared.set_hotkey_backend("portal");
            shared.set_hotkey_fallback(String::new());
            Ok(())
        }
        Ok(Err(StartError::Unavailable(error))) => {
            clear_wake_channel();
            shared.clear_hotkey_active();
            Err(StartError::Unavailable(error))
        }
        Ok(Err(StartError::Failed(error))) => {
            clear_wake_channel();
            shared.clear_hotkey_active();
            Err(StartError::Failed(error))
        }
        Err(_) => {
            clear_wake_channel();
            Err(StartError::Failed(
                "the portal hotkey thread did not report readiness".to_string(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(entries: Vec<(&str, Value)>) -> Value {
        Value::Array(
            entries
                .into_iter()
                .map(|(key, value)| {
                    Value::Struct(vec![
                        Value::Str(key.to_string()),
                        Value::Variant("s".to_string(), Box::new(value)),
                    ])
                })
                .collect(),
        )
    }

    #[test]
    fn shortcut_trigger_reads_description() {
        let properties = Value::Array(vec![Value::Struct(vec![
            Value::Str("trigger_description".to_string()),
            Value::Variant(
                "s".to_string(),
                Box::new(Value::Str("Ctrl+Alt+C".to_string())),
            ),
        ])]);
        let shortcuts = Value::Array(vec![
            Value::Struct(vec![
                Value::Str("hold".to_string()),
                Value::Array(Vec::new()),
            ]),
            Value::Struct(vec![Value::Str("toggle".to_string()), properties]),
        ]);
        assert_eq!(
            shortcut_trigger(&shortcuts, "toggle"),
            Some(Some("Ctrl+Alt+C"))
        );
        assert_eq!(shortcut_trigger(&shortcuts, "missing"), None);
    }

    #[test]
    fn response_dict_parses_session_handle() {
        let results = dict(vec![(
            "session_handle",
            Value::Str("/org/freedesktop/portal/desktop/session/1/1".to_string()),
        )]);
        assert_eq!(
            dict_get(&results, "session_handle").and_then(Value::as_str),
            Some("/org/freedesktop/portal/desktop/session/1/1")
        );
    }

    fn test_runtime(shared: Arc<SharedState>) -> PortalRuntime {
        let (conn_stream, _conn_peer) = UnixStream::pair().unwrap();
        let conn = SyncConn {
            stream: conn_stream,
            serial: 0,
        };
        let (wake_read, _wake_write) = UnixStream::pair().unwrap();
        PortalRuntime {
            client: PortalClient::new(conn),
            shared,
            wake_read,
            toggle: Hotkey::parse("ctrl+alt+c").unwrap(),
            hold: None,
            session: None,
            pending_bind: None,
            bound: false,
            paused: false,
            resume_deadline: None,
        }
    }

    #[test]
    fn paused_reload_changes_bindings_without_opening_a_session() {
        let shared = Arc::new(SharedState::new(crate::state::Settings::default(), false));
        let mut runtime = test_runtime(shared.clone());
        runtime.handle_pause();
        assert!(runtime.paused);
        assert!(shared.status().hotkey_paused);
        assert!(shared.status().hotkey_active.is_empty());

        shared.request_hotkey("ctrl+alt+f8");
        runtime.handle_reload_toggle();
        assert_eq!(runtime.toggle.to_string(), "ctrl+alt+f8");
        assert!(shared.status().hotkey_active.is_empty());
        assert!(runtime.session.is_none());

        shared.request_hold_hotkey("ctrl+alt+f9");
        runtime.handle_reload_hold();
        assert_eq!(
            runtime.hold.as_ref().map(ToString::to_string),
            Some("ctrl+alt+f9".to_string())
        );
        assert!(shared.status().hold_hotkey_active.is_empty());
        assert!(runtime.session.is_none());
        assert!(runtime.pending_bind.is_none());
    }

    #[test]
    fn resume_without_pause_is_a_noop() {
        let shared = Arc::new(SharedState::new(crate::state::Settings::default(), false));
        let mut runtime = test_runtime(shared);
        runtime.resume(false);
        assert!(!runtime.paused);
        assert!(runtime.session.is_none());
        assert!(runtime.pending_bind.is_none());
    }

    fn shortcuts(toggle: &str, hold: &str) -> Value {
        Value::Array(vec![
            Value::Struct(vec![
                Value::Str("toggle".to_string()),
                dict(vec![(
                    "trigger_description",
                    Value::Str(toggle.to_string()),
                )]),
            ]),
            Value::Struct(vec![
                Value::Str("hold".to_string()),
                dict(vec![("trigger_description", Value::Str(hold.to_string()))]),
            ]),
        ])
    }

    #[test]
    fn bind_response_sets_real_portal_trigger_labels_and_reload_preserves_them() {
        let shared = Arc::new(SharedState::new(crate::state::Settings::default(), false));
        let mut runtime = test_runtime(shared.clone());
        runtime.hold = Some(Hotkey::parse("ctrl+alt+h").unwrap());
        runtime.session = Some("/org/freedesktop/portal/desktop/session/1/1".to_string());
        let results = dict(vec![(
            "shortcuts",
            shortcuts("Super+Shift+T", "Super+Shift+H"),
        )]);
        runtime.handle_bind_response(Some(RequestResponse { code: 0, results }));
        assert!(runtime.bound);
        assert_eq!(shared.status().hotkey_active, "Super+Shift+T");
        assert_eq!(shared.status().hold_hotkey_active, "Super+Shift+H");

        shared.request_hotkey("ctrl+alt+c");
        runtime.handle_reload_toggle();
        assert!(runtime.bound);
        assert_eq!(shared.status().hotkey_active, "Super+Shift+T");

        shared.request_hold_hotkey("ctrl+alt+h");
        runtime.handle_reload_hold();
        assert_eq!(shared.status().hold_hotkey_active, "Super+Shift+H");
    }

    #[test]
    fn cancelled_bind_reports_error_without_changing_backend() {
        let shared = Arc::new(SharedState::new(crate::state::Settings::default(), false));
        shared.set_hotkey_backend("portal");
        let mut runtime = test_runtime(shared.clone());
        runtime.session = Some("/org/freedesktop/portal/desktop/session/1/1".to_string());
        runtime.bound = true;
        runtime.handle_bind_response(Some(RequestResponse {
            code: 1,
            results: Value::Array(Vec::new()),
        }));
        assert!(!runtime.bound);
        assert!(runtime.session.is_none());
        assert!(shared.status().hotkey_active.is_empty());
        assert_eq!(shared.status().hotkey_backend, "portal");
        assert_eq!(
            shared.status().hotkey_error.as_deref(),
            Some("the global shortcuts request was cancelled")
        );
    }
}
