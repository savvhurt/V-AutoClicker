//! Linux StatusNotifierItem + DBusMenu tray backend.
//!
//! The implementation speaks the small subset of the D-Bus wire protocol and
//! the SNI/DBusMenu protocols needed by modern desktop trays (KDE Plasma,
//! XFCE, GNOME AppIndicator, Waybar and similar hosts). Keeping the protocol
//! in-process avoids adding a D-Bus client dependency and keeps the tray
//! thread completely independent from the GUI thread: snapshots arrive
//! through shared state and a wake socket pair, and menu actions leave through
//! the same action queue as the Windows tray.

use std::borrow::Cow;
use std::env;
use std::ffi::OsString;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::path::PathBuf;
use std::process;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};

use super::{Action, Snapshot, language, push_action, snapshot};
use crate::i18n::{Key, Lang};

const SNI_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
const SNI_IFACE: &str = "org.kde.StatusNotifierItem";
const MENU_IFACE: &str = "com.canonical.dbusmenu";
const PROPS_IFACE: &str = "org.freedesktop.DBus.Properties";
const PEER_IFACE: &str = "org.freedesktop.DBus.Peer";
const INTROSPECT_IFACE: &str = "org.freedesktop.DBus.Introspectable";
const WATCHER_SERVICE: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const WATCHER_IFACE: &str = "org.kde.StatusNotifierWatcher";
const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon/v-autoclicker-256.png");

const ID_ROOT: i32 = 0;
const ID_TOGGLE: i32 = 1;
const ID_PROFILES: i32 = 2;
const ID_SHOW: i32 = 3;
const ID_SEPARATOR: i32 = 4;
const ID_EXIT: i32 = 5;
const ID_PROFILE_BASE: i32 = 100;

const WAKE_TOOLTIP: u32 = 1;
const WAKE_LAYOUT: u32 = 2;

const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;
const STARTUP_TIMEOUT: Duration = Duration::from_secs(3);

static PENDING: AtomicU32 = AtomicU32::new(0);
static WAKE_TX: Mutex<Option<UnixStream>> = Mutex::new(None);

pub struct Tray {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    id: u64,
}

impl Tray {
    pub fn start(_ctx: egui::Context, _lang: Lang, id: u64) -> Result<Self> {
        if WAKE_TX.lock().unwrap().is_some() {
            bail!("the tray icon is already running");
        }

        let (wake_tx, wake_rx) = UnixStream::pair().context("failed to create tray wake socket")?;
        wake_tx
            .set_nonblocking(true)
            .context("failed to configure tray wake socket")?;
        wake_rx
            .set_nonblocking(true)
            .context("failed to configure tray wake socket")?;
        *WAKE_TX.lock().unwrap() = Some(wake_tx);
        PENDING.store(0, Ordering::Relaxed);
        super::register_active(id);

        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let (done_tx, done_rx) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("v-autoclicker-tray".to_string())
            .spawn(move || {
                if let Err(error) = run_thread(id, wake_rx, done_tx, thread_stop) {
                    super::log_error(format!("tray thread: {error:#}"));
                }
            });
        let handle = match spawned {
            Ok(handle) => handle,
            Err(error) => {
                *WAKE_TX.lock().unwrap() = None;
                bail!("could not start the tray thread: {error}");
            }
        };

        match done_rx.recv_timeout(STARTUP_TIMEOUT) {
            Ok(Ok(())) => Ok(Self {
                stop,
                handle: Some(handle),
                id,
            }),
            Ok(Err(message)) => {
                stop.store(true, Ordering::Relaxed);
                wake_raw();
                *WAKE_TX.lock().unwrap() = None;
                let _ = handle.join();
                super::log_error(format!("tray start: {message}"));
                Err(anyhow!(message))
            }
            Err(error) => {
                stop.store(true, Ordering::Relaxed);
                wake_raw();
                *WAKE_TX.lock().unwrap() = None;
                super::log_error(format!("tray start timed out: {error}"));
                bail!("the tray icon did not start")
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        wake_raw();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        *WAKE_TX.lock().unwrap() = None;
        let _ = self.id;
    }
}

fn notify(bits: u32) {
    PENDING.fetch_or(bits, Ordering::Release);
    wake_raw();
}

fn wake_raw() {
    if let Ok(guard) = WAKE_TX.lock() {
        if let Some(tx) = guard.as_ref() {
            let byte = b"w";
            unsafe {
                libc::send(
                    tx.as_raw_fd(),
                    byte.as_ptr().cast(),
                    byte.len(),
                    libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL,
                );
            }
        }
    }
}

pub(super) fn language_changed() {
    notify(WAKE_TOOLTIP | WAKE_LAYOUT);
}

pub(super) fn snapshot_changed() {
    notify(WAKE_TOOLTIP | WAKE_LAYOUT);
}

pub(super) fn show_window() {}

pub(super) fn force_close() {}

struct TrayIcon {
    width: i32,
    height: i32,
    argb: Vec<u8>,
}

impl TrayIcon {
    fn load() -> Result<Self> {
        let image = image::load_from_memory(ICON_PNG)
            .context("could not decode the tray icon")?
            .to_rgba8();
        let resized =
            image::imageops::resize(&image, 64, 64, image::imageops::FilterType::Triangle);
        let (width, height) = resized.dimensions();
        let mut argb = Vec::with_capacity((width * height * 4) as usize);
        for pixel in resized.pixels() {
            let [red, green, blue, alpha] = pixel.0;
            argb.extend_from_slice(&[alpha, red, green, blue]);
        }
        Ok(Self {
            width: width as i32,
            height: height as i32,
            argb,
        })
    }
}

/// A single parsed D-Bus message. Only the fields needed by the tray are kept.
struct Message {
    kind: u8,
    flags: u8,
    serial: u32,
    fields: HeaderFields,
    body: Vec<Value>,
}

#[derive(Default)]
struct HeaderFields {
    path: Option<String>,
    interface: Option<String>,
    member: Option<String>,
    error_name: Option<String>,
    reply_serial: Option<u32>,
    destination: Option<String>,
    sender: Option<String>,
    signature: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Byte(u8),
    Bool(bool),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    Str(String),
    Sig(String),
    Variant(String, Box<Value>),
    Array(Vec<Value>),
    Struct(Vec<Value>),
    Bytes(Vec<u8>),
}

impl Value {
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(value) => Some(value),
            _ => None,
        }
    }

    fn as_u32(&self) -> Option<u32> {
        match self {
            Self::U32(value) => Some(*value),
            _ => None,
        }
    }
}

fn type_end(signature: &str, start: usize) -> Result<usize> {
    let bytes = signature.as_bytes();
    let first = *bytes
        .get(start)
        .ok_or_else(|| anyhow!("truncated D-Bus signature"))?;
    match first {
        b'a' => type_end(signature, start + 1),
        b'(' => {
            let mut index = start + 1;
            while *bytes
                .get(index)
                .ok_or_else(|| anyhow!("unterminated struct signature"))?
                != b')'
            {
                index = type_end(signature, index)?;
            }
            Ok(index + 1)
        }
        b'{' => {
            let mut index = start + 1;
            while *bytes
                .get(index)
                .ok_or_else(|| anyhow!("unterminated dict-entry signature"))?
                != b'}'
            {
                index = type_end(signature, index)?;
            }
            Ok(index + 1)
        }
        _ => Ok(start + 1),
    }
}

fn alignment_of(signature: &str) -> usize {
    match signature.as_bytes().first().copied() {
        Some(b'y' | b'g' | b'v') => 1,
        Some(b'n' | b'q') => 2,
        Some(b'b' | b'i' | b'u' | b'h' | b's' | b'o' | b'a') => 4,
        Some(b'x' | b't' | b'd' | b'(' | b'{') => 8,
        _ => 1,
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn align(&mut self, alignment: usize) -> Result<()> {
        let rem = self.pos % alignment;
        if rem != 0 {
            self.pos += alignment - rem;
        }
        if self.pos > self.data.len() {
            bail!("truncated D-Bus message");
        }
        Ok(())
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(length)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| anyhow!("truncated D-Bus message"))?;
        let bytes = &self.data[self.pos..end];
        self.pos = end;
        Ok(bytes)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn i32(&mut self) -> Result<i32> {
        self.align(4)?;
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32> {
        self.align(4)?;
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn i64(&mut self) -> Result<i64> {
        self.align(8)?;
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64> {
        self.align(8)?;
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn string(&mut self) -> Result<String> {
        self.align(4)?;
        let length = u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize;
        let bytes = self.take(length)?;
        let nul = self.u8()?;
        if nul != 0 {
            bail!("D-Bus string is not NUL terminated");
        }
        String::from_utf8(bytes.to_vec()).map_err(|_| anyhow!("D-Bus string is not valid UTF-8"))
    }

    fn signature(&mut self) -> Result<String> {
        let length = self.u8()? as usize;
        let bytes = self.take(length)?;
        let nul = self.u8()?;
        if nul != 0 {
            bail!("D-Bus signature is not NUL terminated");
        }
        String::from_utf8(bytes.to_vec()).map_err(|_| anyhow!("D-Bus signature is not UTF-8"))
    }

    fn parse_one(&mut self, signature: &str, pos: &mut usize) -> Result<Value> {
        let bytes = signature.as_bytes();
        let code = *bytes
            .get(*pos)
            .ok_or_else(|| anyhow!("missing type in D-Bus signature"))?;
        *pos += 1;
        Ok(match code {
            b'y' => Value::Byte(self.u8()?),
            b'b' => {
                self.align(4)?;
                Value::Bool(self.u32()? != 0)
            }
            b'n' => {
                self.align(2)?;
                Value::I32(i16::from_le_bytes(self.take(2)?.try_into().unwrap()) as i32)
            }
            b'q' => {
                self.align(2)?;
                Value::U32(u16::from_le_bytes(self.take(2)?.try_into().unwrap()) as u32)
            }
            b'i' => Value::I32(self.i32()?),
            b'u' | b'h' => Value::U32(self.u32()?),
            b'x' => Value::I64(self.i64()?),
            b't' => Value::U64(self.u64()?),
            b's' | b'o' => Value::Str(self.string()?),
            b'g' => Value::Sig(self.signature()?),
            b'v' => {
                let inner = self.signature()?;
                let mut inner_pos = 0;
                let value = self.parse_one(&inner, &mut inner_pos)?;
                Value::Variant(inner, Box::new(value))
            }
            b'a' => {
                let start = *pos;
                let end = type_end(signature, start)?;
                let element = &signature[start..end];
                *pos = end;
                let length = self.u32()? as usize;
                self.align(alignment_of(element))?;
                let data_end = self
                    .pos
                    .checked_add(length)
                    .filter(|end| *end <= self.data.len())
                    .ok_or_else(|| anyhow!("truncated D-Bus array"))?;
                if element == "y" {
                    let bytes = self.take(length)?.to_vec();
                    Value::Bytes(bytes)
                } else {
                    let mut items = Vec::new();
                    while self.pos < data_end {
                        let mut element_pos = 0;
                        items.push(self.parse_one(element, &mut element_pos)?);
                    }
                    if self.pos != data_end {
                        bail!("D-Bus array length mismatch");
                    }
                    Value::Array(items)
                }
            }
            b'(' | b'{' => {
                let close = if code == b'(' { b')' } else { b'}' };
                self.align(8)?;
                let mut items = Vec::new();
                while bytes.get(*pos).copied() != Some(close) {
                    items.push(self.parse_one(signature, pos)?);
                }
                *pos += 1;
                Value::Struct(items)
            }
            other => bail!("unsupported D-Bus type code {:?}", other as char),
        })
    }
}

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn align(&mut self, alignment: usize) {
        let rem = self.buf.len() % alignment;
        if rem != 0 {
            self.buf.resize(self.buf.len() + alignment - rem, 0);
        }
    }

    fn raw(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    fn u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    fn bool(&mut self, value: bool) {
        self.align(4);
        self.raw(&(u32::from(value)).to_le_bytes());
    }

    fn i32(&mut self, value: i32) {
        self.align(4);
        self.raw(&value.to_le_bytes());
    }

    fn u32(&mut self, value: u32) {
        self.align(4);
        self.raw(&value.to_le_bytes());
    }

    fn string(&mut self, value: &str) {
        self.align(4);
        self.raw(&(value.len() as u32).to_le_bytes());
        self.raw(value.as_bytes());
        self.u8(0);
    }

    fn signature(&mut self, value: &str) {
        self.u8(value.len() as u8);
        self.raw(value.as_bytes());
        self.u8(0);
    }

    fn array(&mut self, element_alignment: usize, write: impl FnOnce(&mut Self)) {
        self.align(4);
        let length_pos = self.buf.len();
        self.raw(&[0; 4]);
        self.align(element_alignment);
        let start = self.buf.len();
        write(self);
        let length = (self.buf.len() - start) as u32;
        self.buf[length_pos..length_pos + 4].copy_from_slice(&length.to_le_bytes());
    }
}

fn encode_message(kind: u8, flags: u8, serial: u32, fields: &HeaderFields, body: &[u8]) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.raw(b"l");
    writer.u8(kind);
    writer.u8(flags);
    writer.u8(1);
    writer.raw(&(body.len() as u32).to_le_bytes());
    writer.raw(&serial.to_le_bytes());

    writer.align(4);
    let array_len_pos = writer.buf.len();
    writer.raw(&[0; 4]);
    writer.align(8);
    let array_start = writer.buf.len();

    let mut field = |code: u8, signature: &str, value: &dyn Fn(&mut Writer)| {
        writer.align(8);
        writer.u8(code);
        writer.signature(signature);
        value(&mut writer);
    };
    if let Some(path) = &fields.path {
        field(1, "o", &|writer| writer.string(path));
    }
    if let Some(interface) = &fields.interface {
        field(2, "s", &|writer| writer.string(interface));
    }
    if let Some(member) = &fields.member {
        field(3, "s", &|writer| writer.string(member));
    }
    if let Some(error_name) = &fields.error_name {
        field(4, "s", &|writer| writer.string(error_name));
    }
    if let Some(reply_serial) = fields.reply_serial {
        field(5, "u", &|writer| writer.u32(reply_serial));
    }
    if let Some(destination) = &fields.destination {
        field(6, "s", &|writer| writer.string(destination));
    }
    if let Some(sender) = &fields.sender {
        field(7, "s", &|writer| writer.string(sender));
    }
    if let Some(signature) = &fields.signature {
        field(8, "g", &|writer| writer.signature(signature));
    }

    let array_len = (writer.buf.len() - array_start) as u32;
    writer.buf[array_len_pos..array_len_pos + 4].copy_from_slice(&array_len.to_le_bytes());
    writer.align(8);
    writer.raw(body);
    writer.buf
}

fn frame_len(buffer: &[u8]) -> Result<Option<usize>> {
    if buffer.len() < 16 {
        return Ok(None);
    }
    if buffer[0] != b'l' {
        bail!("unsupported D-Bus byte order");
    }
    let body_len = u32::from_le_bytes(buffer[4..8].try_into().unwrap()) as usize;
    let fields_len = u32::from_le_bytes(buffer[12..16].try_into().unwrap()) as usize;
    let header_end = 16usize
        .checked_add(fields_len)
        .and_then(|end| end.checked_add(7))
        .map(|end| end & !7)
        .ok_or_else(|| anyhow!("invalid D-Bus header length"))?;
    let total = header_end
        .checked_add(body_len)
        .ok_or_else(|| anyhow!("invalid D-Bus body length"))?;
    if total > MAX_MESSAGE_BYTES {
        bail!("D-Bus message is too large");
    }
    if buffer.len() < total {
        Ok(None)
    } else {
        Ok(Some(total))
    }
}

fn decode_message(data: &[u8]) -> Result<Message> {
    let total = frame_len(data)?.ok_or_else(|| anyhow!("incomplete D-Bus message"))?;
    if total != data.len() {
        bail!("D-Bus message length mismatch");
    }
    let kind = data[1];
    let flags = data[2];
    let serial = u32::from_le_bytes(data[8..12].try_into().unwrap());
    let fields_len = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;

    let mut reader = Reader::new(data);
    reader.pos = 12;
    let array_len = reader.u32()? as usize;
    if array_len != fields_len {
        bail!("D-Bus header field length mismatch");
    }
    reader.align(8)?;
    let array_end = reader
        .pos
        .checked_add(array_len)
        .ok_or_else(|| anyhow!("D-Bus header overflow"))?;
    if array_end > total {
        bail!("D-Bus header extends past message");
    }
    let mut fields = HeaderFields::default();
    while reader.pos < array_end {
        reader.align(8)?;
        let code = reader.u8()?;
        let signature = reader.signature()?;
        let mut pos = 0;
        let value = reader.parse_one(&signature, &mut pos)?;
        match code {
            1 => fields.path = Some(value.as_str().unwrap_or_default().to_string()),
            2 => fields.interface = Some(value.as_str().unwrap_or_default().to_string()),
            3 => fields.member = Some(value.as_str().unwrap_or_default().to_string()),
            4 => fields.error_name = Some(value.as_str().unwrap_or_default().to_string()),
            5 => fields.reply_serial = value.as_u32(),
            6 => fields.destination = Some(value.as_str().unwrap_or_default().to_string()),
            7 => fields.sender = Some(value.as_str().unwrap_or_default().to_string()),
            8 => {
                fields.signature = match value {
                    Value::Sig(value) => Some(value),
                    Value::Str(value) => Some(value),
                    _ => None,
                }
            }
            _ => {}
        }
    }
    reader.pos = array_end;
    reader.align(8)?;
    let body_start = reader.pos;

    let mut body = Vec::new();
    if let Some(signature) = &fields.signature {
        let mut signature_pos = 0;
        let mut body_reader = Reader::new(data);
        body_reader.pos = body_start;
        while signature_pos < signature.len() {
            body.push(body_reader.parse_one(signature, &mut signature_pos)?);
        }
    }

    Ok(Message {
        kind,
        flags,
        serial,
        fields,
        body,
    })
}

fn method_call(
    serial: u32,
    destination: &str,
    path: &str,
    interface: &str,
    member: &str,
    signature: &str,
    body: &Writer,
) -> Vec<u8> {
    let fields = HeaderFields {
        path: Some(path.to_string()),
        interface: Some(interface.to_string()),
        member: Some(member.to_string()),
        destination: Some(destination.to_string()),
        signature: (!signature.is_empty()).then(|| signature.to_string()),
        ..Default::default()
    };
    encode_message(1, 0, serial, &fields, &body.buf)
}

struct SyncConn {
    stream: UnixStream,
    serial: u32,
}

impl SyncConn {
    fn connect() -> Result<(Self, String)> {
        let mut stream = open_session_bus()?;
        stream.set_read_timeout(Some(STARTUP_TIMEOUT))?;
        stream.set_write_timeout(Some(STARTUP_TIMEOUT))?;
        authenticate(&mut stream)?;
        let mut conn = Self { stream, serial: 0 };
        let hello = conn.call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "Hello",
            "",
            &Writer::new(),
        )?;
        let unique = hello
            .first()
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("D-Bus Hello returned no connection name"))?
            .to_string();
        Ok((conn, unique))
    }

    fn next_serial(&mut self) -> u32 {
        self.serial = self.serial.wrapping_add(1);
        if self.serial == 0 {
            self.serial = 1;
        }
        self.serial
    }

    fn call(
        &mut self,
        destination: &str,
        path: &str,
        interface: &str,
        member: &str,
        signature: &str,
        body: &Writer,
    ) -> Result<Vec<Value>> {
        let serial = self.next_serial();
        let bytes = method_call(
            serial,
            destination,
            path,
            interface,
            member,
            signature,
            body,
        );
        self.stream.write_all(&bytes)?;
        loop {
            let mut header = [0u8; 16];
            self.stream.read_exact(&mut header)?;
            if header[0] != b'l' {
                bail!("unsupported D-Bus byte order");
            }
            let body_len = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
            let fields_len = u32::from_le_bytes(header[12..16].try_into().unwrap()) as usize;
            let header_end = (16 + fields_len + 7) & !7;
            let total = header_end
                .checked_add(body_len)
                .filter(|total| *total <= MAX_MESSAGE_BYTES)
                .ok_or_else(|| anyhow!("invalid D-Bus message size"))?;
            let mut message = vec![0u8; total];
            message[..16].copy_from_slice(&header);
            self.stream.read_exact(&mut message[16..])?;
            let decoded = decode_message(&message)?;
            if decoded.fields.reply_serial != Some(serial) {
                continue;
            }
            match decoded.kind {
                2 => return Ok(decoded.body),
                3 => {
                    let detail = decoded
                        .body
                        .first()
                        .and_then(Value::as_str)
                        .unwrap_or("D-Bus call failed");
                    bail!("{interface}.{member}: {detail}");
                }
                _ => {}
            }
        }
    }
}

fn open_session_bus() -> Result<UnixStream> {
    let address = env::var("DBUS_SESSION_BUS_ADDRESS")
        .ok()
        .filter(|value| !value.is_empty());
    if let Some(address) = address {
        let mut last_error = None;
        for entry in address.split(';') {
            let Some(rest) = entry.strip_prefix("unix:") else {
                continue;
            };
            let mut path = None;
            let mut abstract_name = None;
            for part in rest.split(',') {
                if let Some(value) = part.strip_prefix("path=") {
                    match unix_path(value) {
                        Ok(value) => path = Some(value),
                        Err(error) => last_error = Some(error),
                    }
                } else if let Some(value) = part.strip_prefix("abstract=") {
                    match percent_decode(value) {
                        Ok(bytes) => abstract_name = Some(bytes),
                        Err(error) => last_error = Some(error),
                    }
                }
            }
            if let Some(path) = path {
                match UnixStream::connect(&path) {
                    Ok(stream) => return Ok(stream),
                    Err(error) => last_error = Some(error.into()),
                }
            }
            if let Some(name) = abstract_name {
                let result = SocketAddr::from_abstract_name(&name)
                    .map_err(anyhow::Error::from)
                    .and_then(|address| {
                        UnixStream::connect_addr(&address).map_err(anyhow::Error::from)
                    });
                match result {
                    Ok(stream) => return Ok(stream),
                    Err(error) => last_error = Some(error),
                }
            }
        }
        if let Some(error) = last_error {
            return Err(error.context("could not connect to the session D-Bus"));
        }
        bail!("no usable unix address in DBUS_SESSION_BUS_ADDRESS");
    }

    let uid = unsafe { libc::getuid() };
    let path = PathBuf::from(format!("/run/user/{uid}/bus"));
    UnixStream::connect(&path).with_context(|| format!("could not connect to {}", path.display()))
}

fn unix_path(value: &str) -> Result<PathBuf> {
    let bytes = percent_decode(value)?;
    Ok(PathBuf::from(OsString::from_vec(bytes)))
}

fn percent_decode(value: &str) -> Result<Vec<u8>> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                bail!("invalid escape in D-Bus address");
            }
            let high = (bytes[index + 1] as char)
                .to_digit(16)
                .ok_or_else(|| anyhow!("invalid escape in D-Bus address"))?;
            let low = (bytes[index + 2] as char)
                .to_digit(16)
                .ok_or_else(|| anyhow!("invalid escape in D-Bus address"))?;
            decoded.push(((high << 4) | low) as u8);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    Ok(decoded)
}

fn authenticate(stream: &mut UnixStream) -> Result<()> {
    stream.write_all(&[0])?;
    let uid = unsafe { libc::getuid() }.to_string();
    let mut encoded = String::with_capacity(uid.len() * 2);
    for byte in uid.as_bytes() {
        use std::fmt::Write as _;
        let _ = write!(encoded, "{byte:02x}");
    }
    stream.write_all(format!("AUTH EXTERNAL {encoded}\r\n").as_bytes())?;

    let mut response = Vec::new();
    loop {
        let mut byte = [0u8; 1];
        stream.read_exact(&mut byte)?;
        response.push(byte[0]);
        if byte[0] == b'\n' {
            break;
        }
        if response.len() > 4096 {
            bail!("D-Bus authentication response is too long");
        }
    }
    let response = String::from_utf8_lossy(&response);
    if !response.starts_with("OK ") {
        bail!("D-Bus authentication failed: {}", response.trim());
    }
    stream.write_all(b"BEGIN\r\n")?;
    Ok(())
}

fn run_thread(
    id: u64,
    wake_rx: UnixStream,
    done_tx: mpsc::Sender<std::result::Result<(), String>>,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    let icon = match TrayIcon::load() {
        Ok(icon) => icon,
        Err(error) => {
            let _ = done_tx.send(Err(format!("{error:#}")));
            return Err(error);
        }
    };
    let (mut conn, _unique) = match SyncConn::connect() {
        Ok(value) => value,
        Err(error) => {
            let _ = done_tx.send(Err(format!("{error:#}")));
            return Err(error);
        }
    };

    let service = format!("org.kde.StatusNotifierItem-{}-{}", process::id(), id);
    let mut request = Writer::new();
    request.string(&service);
    request.u32(4);
    let owner = match conn.call(
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "RequestName",
        "su",
        &request,
    ) {
        Ok(reply) => reply.first().and_then(Value::as_u32).unwrap_or(0),
        Err(error) => {
            let _ = done_tx.send(Err(format!("{error:#}")));
            return Err(error);
        }
    };
    if owner != 1 {
        let message = format!("could not own the tray bus name (reply {owner})");
        let _ = done_tx.send(Err(message.clone()));
        bail!(message);
    }

    let mut register = Writer::new();
    register.string(&service);
    if let Err(error) = conn.call(
        WATCHER_SERVICE,
        WATCHER_PATH,
        WATCHER_IFACE,
        "RegisterStatusNotifierItem",
        "s",
        &register,
    ) {
        let _ = done_tx.send(Err(format!("{error:#}")));
        return Err(error);
    }

    conn.stream.set_nonblocking(true)?;
    conn.stream.set_read_timeout(None)?;
    conn.stream.set_write_timeout(None)?;
    let client = Client {
        stream: conn.stream,
        read_buf: Vec::new(),
        write_buf: Vec::new(),
        serial: conn.serial,
        revision: 1,
        icon,
    };
    let _ = done_tx.send(Ok(()));
    client.run(wake_rx, &stop)
}

struct Client {
    stream: UnixStream,
    read_buf: Vec<u8>,
    write_buf: Vec<u8>,
    serial: u32,
    revision: u32,
    icon: TrayIcon,
}

impl Client {
    fn next_serial(&mut self) -> u32 {
        self.serial = self.serial.wrapping_add(1);
        if self.serial == 0 {
            self.serial = 1;
        }
        self.serial
    }

    fn run(mut self, wake_rx: UnixStream, stop: &AtomicBool) -> Result<()> {
        loop {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let flags = PENDING.swap(0, Ordering::AcqRel);
            self.publish(flags);
            self.flush()?;

            let mut fds = [
                libc::pollfd {
                    fd: self.stream.as_raw_fd(),
                    events: libc::POLLIN
                        | if self.write_buf.is_empty() {
                            0
                        } else {
                            libc::POLLOUT
                        },
                    revents: 0,
                },
                libc::pollfd {
                    fd: wake_rx.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let timeout = if self.write_buf.is_empty() { -1 } else { 100 };
            let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout) };
            if ready < 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() == ErrorKind::Interrupted {
                    continue;
                }
                return Err(error.into());
            }
            if ready == 0 {
                continue;
            }

            if fds[1].revents & libc::POLLIN != 0 {
                let mut drain = [0u8; 64];
                loop {
                    match (&wake_rx).read(&mut drain) {
                        Ok(0) => break,
                        Ok(_) => continue,
                        Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                        Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            }

            if fds[0].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
                self.read_available()?;
            }
            if fds[0].revents & libc::POLLOUT != 0 {
                self.flush()?;
            }
            let flags = PENDING.swap(0, Ordering::AcqRel);
            self.publish(flags);
            self.flush()?;
        }
        Ok(())
    }

    fn publish(&mut self, flags: u32) {
        if flags & WAKE_TOOLTIP != 0 {
            let serial = self.next_serial();
            let fields = HeaderFields {
                path: Some(SNI_PATH.to_string()),
                interface: Some(SNI_IFACE.to_string()),
                member: Some("NewToolTip".to_string()),
                ..Default::default()
            };
            let bytes = encode_message(4, 0, serial, &fields, &[]);
            self.write_buf.extend_from_slice(&bytes);
        }
        if flags & WAKE_LAYOUT != 0 {
            self.revision = self.revision.wrapping_add(1);
            let serial = self.next_serial();
            let fields = HeaderFields {
                path: Some(MENU_PATH.to_string()),
                interface: Some(MENU_IFACE.to_string()),
                member: Some("LayoutUpdated".to_string()),
                signature: Some("ui".to_string()),
                ..Default::default()
            };
            let mut body = Writer::new();
            body.u32(self.revision);
            body.i32(ID_ROOT);
            let bytes = encode_message(4, 0, serial, &fields, &body.buf);
            self.write_buf.extend_from_slice(&bytes);
        }
    }

    fn flush(&mut self) -> Result<()> {
        while !self.write_buf.is_empty() {
            match self.stream.write(&self.write_buf) {
                Ok(0) => bail!("D-Bus connection closed while writing"),
                Ok(written) => {
                    self.write_buf.drain(..written);
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    fn read_available(&mut self) -> Result<()> {
        let mut buffer = [0u8; 8192];
        loop {
            match self.stream.read(&mut buffer) {
                Ok(0) => bail!("the session D-Bus closed the connection"),
                Ok(read) => self.read_buf.extend_from_slice(&buffer[..read]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.into()),
            }
        }
        loop {
            let Some(length) = frame_len(&self.read_buf)? else {
                break;
            };
            let message = decode_message(&self.read_buf[..length])?;
            self.read_buf.drain(..length);
            if let Err(error) = self.handle_message(&message) {
                super::log_error(format!("tray D-Bus message: {error:#}"));
            }
        }
        Ok(())
    }

    fn queue_reply(&mut self, request: &Message, signature: &str, body: &Writer) {
        let serial = self.next_serial();
        let fields = HeaderFields {
            reply_serial: Some(request.serial),
            destination: request.fields.sender.clone(),
            signature: (!signature.is_empty()).then(|| signature.to_string()),
            ..Default::default()
        };
        let bytes = encode_message(2, 0, serial, &fields, &body.buf);
        self.write_buf.extend_from_slice(&bytes);
    }

    fn queue_error(&mut self, request: &Message, name: &str, text: &str) {
        let serial = self.next_serial();
        let fields = HeaderFields {
            error_name: Some(name.to_string()),
            reply_serial: Some(request.serial),
            destination: request.fields.sender.clone(),
            signature: Some("s".to_string()),
            ..Default::default()
        };
        let mut body = Writer::new();
        body.string(text);
        let bytes = encode_message(3, 0, serial, &fields, &body.buf);
        self.write_buf.extend_from_slice(&bytes);
    }

    fn no_reply(&self, message: &Message) -> bool {
        message.flags & 1 != 0
    }

    fn handle_message(&mut self, message: &Message) -> Result<()> {
        if message.kind != 1 {
            return Ok(());
        }
        let interface = message.fields.interface.as_deref().unwrap_or("");
        let member = message.fields.member.as_deref().unwrap_or("");
        let path = message.fields.path.as_deref().unwrap_or("/");

        // The watcher probes both /StatusNotifierItem and the legacy Ayatana
        // path. Answering the legacy path would make one process register two
        // tray entries, so only our real objects exist on this connection.
        if !matches!(path, SNI_PATH | MENU_PATH) {
            if !self.no_reply(message) {
                self.queue_error(
                    message,
                    "org.freedesktop.DBus.Error.UnknownObject",
                    &format!("unknown object path {path}"),
                );
            }
            return Ok(());
        }
        if (interface == SNI_IFACE && path != SNI_PATH)
            || (interface == MENU_IFACE && path != MENU_PATH)
        {
            if !self.no_reply(message) {
                self.queue_error(
                    message,
                    "org.freedesktop.DBus.Error.UnknownObject",
                    &format!("{interface} is not available at {path}"),
                );
            }
            return Ok(());
        }

        let result: Result<()> = (|| match member {
            "Ping" if interface == PEER_IFACE => {
                if !self.no_reply(message) {
                    self.queue_reply(message, "", &Writer::new());
                }
                Ok(())
            }
            "GetMachineId" if interface == PEER_IFACE => {
                let id = std::fs::read_to_string("/etc/machine-id")
                    .map(|value| value.trim().to_string())
                    .unwrap_or_else(|_| "00000000000000000000000000000000".to_string());
                let mut body = Writer::new();
                body.string(&id);
                if !self.no_reply(message) {
                    self.queue_reply(message, "s", &body);
                }
                Ok(())
            }
            "Introspect" if interface == INTROSPECT_IFACE => {
                let mut body = Writer::new();
                body.string(INTROSPECTION_XML);
                if !self.no_reply(message) {
                    self.queue_reply(message, "s", &body);
                }
                Ok(())
            }
            "Activate" | "SecondaryActivate" if interface == SNI_IFACE => {
                super::show_window();
                if !self.no_reply(message) {
                    self.queue_reply(message, "", &Writer::new());
                }
                Ok(())
            }
            "ContextMenu" | "Scroll" | "ProvideXdgActivationToken" if interface == SNI_IFACE => {
                if !self.no_reply(message) {
                    self.queue_reply(message, "", &Writer::new());
                }
                Ok(())
            }
            "Get" if interface == PROPS_IFACE => {
                let Some(property_interface) = message.body.first().and_then(Value::as_str) else {
                    self.queue_error(
                        message,
                        "org.freedesktop.DBus.Error.InvalidArgs",
                        "missing interface name",
                    );
                    return Ok(());
                };
                let Some(property) = message.body.get(1).and_then(Value::as_str) else {
                    self.queue_error(
                        message,
                        "org.freedesktop.DBus.Error.InvalidArgs",
                        "missing property name",
                    );
                    return Ok(());
                };
                let lang = language();
                let snapshot = snapshot();
                let mut body = Writer::new();
                let found = match (path, property_interface) {
                    (SNI_PATH, SNI_IFACE) => {
                        write_sni_property(&mut body, property, &self.icon, lang, &snapshot)
                    }
                    (MENU_PATH, MENU_IFACE) => write_menu_property(&mut body, property),
                    _ => false,
                };
                if found {
                    if !self.no_reply(message) {
                        self.queue_reply(message, "v", &body);
                    }
                } else {
                    self.queue_error(
                        message,
                        "org.freedesktop.DBus.Error.UnknownProperty",
                        &format!("unknown property {property_interface}.{property}"),
                    );
                }
                Ok(())
            }
            "GetAll" if interface == PROPS_IFACE => {
                let property_interface = message.body.first().and_then(Value::as_str).unwrap_or("");
                let lang = language();
                let snapshot = snapshot();
                let mut body = Writer::new();
                body.array(8, |writer| match (path, property_interface) {
                    (SNI_PATH, SNI_IFACE) => {
                        for property in SNI_PROPERTIES {
                            writer.align(8);
                            writer.string(property);
                            if !write_sni_property(writer, property, &self.icon, lang, &snapshot) {
                                // Every name in SNI_PROPERTIES is supported.
                                writer.signature("s");
                                writer.string("");
                            }
                        }
                    }
                    (MENU_PATH, MENU_IFACE) => {
                        for property in MENU_PROPERTIES {
                            writer.align(8);
                            writer.string(property);
                            if !write_menu_property(writer, property) {
                                writer.signature("s");
                                writer.string("");
                            }
                        }
                    }
                    _ => {}
                });
                if !self.no_reply(message) {
                    self.queue_reply(message, "a{sv}", &body);
                }
                Ok(())
            }
            "Set" if interface == PROPS_IFACE => {
                if !self.no_reply(message) {
                    self.queue_reply(message, "", &Writer::new());
                }
                Ok(())
            }
            "GetLayout" if interface == MENU_IFACE && path == MENU_PATH => {
                let lang = language();
                let snapshot = snapshot();
                let parent_id = match message.body.first() {
                    Some(Value::I32(id)) if menu_node_exists(*id, &snapshot) => *id,
                    _ => ID_ROOT,
                };
                let mut body = Writer::new();
                body.u32(self.revision);
                write_menu_node(&mut body, parent_id, lang, &snapshot);
                if !self.no_reply(message) {
                    self.queue_reply(message, "u(ia{sv}av)", &body);
                }
                Ok(())
            }
            "AboutToShow" if interface == MENU_IFACE => {
                let mut body = Writer::new();
                body.bool(false);
                if !self.no_reply(message) {
                    self.queue_reply(message, "b", &body);
                }
                Ok(())
            }
            "AboutToShowGroup" if interface == MENU_IFACE => {
                let mut body = Writer::new();
                body.array(4, |_| {});
                body.array(4, |_| {});
                if !self.no_reply(message) {
                    self.queue_reply(message, "aiai", &body);
                }
                Ok(())
            }
            "Event" if interface == MENU_IFACE => {
                let id = match message.body.first() {
                    Some(Value::I32(id)) => *id,
                    _ => -1,
                };
                let event = message.body.get(1).and_then(Value::as_str).unwrap_or("");
                if event == "clicked" {
                    self.handle_menu_click(id);
                }
                if !self.no_reply(message) {
                    self.queue_reply(message, "", &Writer::new());
                }
                Ok(())
            }
            "GetGroupProperties" if interface == MENU_IFACE => {
                let lang = language();
                let snapshot = snapshot();
                let ids: Vec<i32> = message
                    .body
                    .first()
                    .and_then(|value| match value {
                        Value::Array(items) => Some(
                            items
                                .iter()
                                .filter_map(|item| match item {
                                    Value::I32(id) => Some(*id),
                                    _ => None,
                                })
                                .collect(),
                        ),
                        _ => None,
                    })
                    .unwrap_or_default();
                let mut body = Writer::new();
                body.array(8, |writer| {
                    for id in ids {
                        writer.align(8);
                        writer.i32(id);
                        write_menu_node_properties(writer, id, lang, &snapshot);
                    }
                });
                if !self.no_reply(message) {
                    self.queue_reply(message, "a(ia{sv})", &body);
                }
                Ok(())
            }
            "GetProperty" if interface == MENU_IFACE => {
                let lang = language();
                let snapshot = snapshot();
                let id = match message.body.first() {
                    Some(Value::I32(id)) => *id,
                    _ => -1,
                };
                let name = message.body.get(1).and_then(Value::as_str).unwrap_or("");
                let mut body = Writer::new();
                if write_menu_node_property(&mut body, id, name, lang, &snapshot) {
                    if !self.no_reply(message) {
                        self.queue_reply(message, "v", &body);
                    }
                } else {
                    self.queue_error(
                        message,
                        "org.freedesktop.DBus.Error.UnknownProperty",
                        &format!("unknown menu property {name}"),
                    );
                }
                Ok(())
            }
            _ => {
                if !self.no_reply(message) {
                    self.queue_error(
                        message,
                        "org.freedesktop.DBus.Error.UnknownMethod",
                        &format!("unknown method {interface}.{member}"),
                    );
                }
                Ok(())
            }
        })();

        result
    }

    fn handle_menu_click(&self, id: i32) {
        let snapshot = snapshot();
        match id {
            ID_TOGGLE => push_action(Action::Toggle),
            ID_SHOW => super::show_window(),
            ID_EXIT => super::exit_app(),
            _ if id >= ID_PROFILE_BASE => {
                if let Some(item) = snapshot.profiles.get((id - ID_PROFILE_BASE) as usize) {
                    push_action(Action::Profile(item.key.clone()));
                }
            }
            _ => {}
        }
    }
}

enum PropValue<'a> {
    Str(Cow<'a, str>),
    Bool(bool),
    I32(i32),
    U32(u32),
    StrList(&'a [&'a str]),
}

fn write_variant(writer: &mut Writer, value: PropValue<'_>) {
    match value {
        PropValue::Str(value) => {
            writer.signature("s");
            writer.string(&value);
        }
        PropValue::Bool(value) => {
            writer.signature("b");
            writer.bool(value);
        }
        PropValue::I32(value) => {
            writer.signature("i");
            writer.i32(value);
        }
        PropValue::U32(value) => {
            writer.signature("u");
            writer.u32(value);
        }
        PropValue::StrList(values) => {
            writer.signature("as");
            writer.array(4, |writer| {
                for value in values {
                    writer.string(value);
                }
            });
        }
    }
}

fn write_dict_entry(writer: &mut Writer, key: &str, value: PropValue<'_>) {
    writer.align(8);
    writer.string(key);
    write_variant(writer, value);
}

const SNI_PROPERTIES: &[&str] = &[
    "Category",
    "Id",
    "Title",
    "Status",
    "WindowId",
    "IconThemePath",
    "IconName",
    "IconPixmap",
    "OverlayIconName",
    "OverlayIconPixmap",
    "AttentionIconName",
    "AttentionIconPixmap",
    "AttentionMovieName",
    "ToolTip",
    "ItemIsMenu",
    "Menu",
];

const MENU_PROPERTIES: &[&str] = &["Version", "TextDirection", "Status", "IconThemePath"];

fn write_sni_property(
    writer: &mut Writer,
    property: &str,
    icon: &TrayIcon,
    lang: Lang,
    snapshot: &Snapshot,
) -> bool {
    match property {
        "Category" => write_variant(writer, PropValue::Str(Cow::Borrowed("ApplicationStatus"))),
        "Id" => write_variant(writer, PropValue::Str(Cow::Borrowed("v-autoclicker"))),
        "Title" => write_variant(writer, PropValue::Str(Cow::Borrowed("V-AutoClicker"))),
        "Status" => write_variant(writer, PropValue::Str(Cow::Borrowed("Active"))),
        "WindowId" => write_variant(writer, PropValue::U32(0)),
        "IconThemePath" => write_variant(writer, PropValue::Str(Cow::Borrowed(""))),
        "IconName" => write_variant(writer, PropValue::Str(Cow::Borrowed("v-autoclicker"))),
        "IconPixmap" => {
            writer.signature("a(iiay)");
            // `write_pixmaps` writes only the array; the struct wrapper is
            // already part of the element type.
            write_icon_pixmaps(writer, icon, true);
        }
        "OverlayIconName" => write_variant(writer, PropValue::Str(Cow::Borrowed(""))),
        "OverlayIconPixmap" => {
            writer.signature("a(iiay)");
            write_icon_pixmaps(writer, icon, false);
        }
        "AttentionIconName" => write_variant(writer, PropValue::Str(Cow::Borrowed(""))),
        "AttentionIconPixmap" => {
            writer.signature("a(iiay)");
            write_icon_pixmaps(writer, icon, false);
        }
        "AttentionMovieName" => write_variant(writer, PropValue::Str(Cow::Borrowed(""))),
        "ToolTip" => {
            writer.signature("(sa(iiay)ss)");
            writer.align(8);
            writer.string("v-autoclicker");
            write_icon_pixmaps(writer, icon, false);
            writer.string("V-AutoClicker");
            writer.string(status_text(lang, snapshot));
        }
        "ItemIsMenu" => write_variant(writer, PropValue::Bool(false)),
        "Menu" => {
            writer.signature("o");
            writer.string(MENU_PATH);
        }
        _ => return false,
    }
    true
}

fn status_text(lang: Lang, snapshot: &Snapshot) -> &'static str {
    let key = if !snapshot.online && !snapshot.running {
        Key::TrayStatusStopped
    } else if snapshot.paused {
        Key::TrayStatusPaused
    } else if snapshot.running {
        Key::TrayStatusRunning
    } else {
        Key::TrayStatusStopped
    };
    crate::i18n::tr(lang, key)
}

fn write_icon_pixmaps(writer: &mut Writer, icon: &TrayIcon, include: bool) {
    writer.array(8, |writer| {
        if !include {
            return;
        }
        writer.align(8);
        writer.i32(icon.width);
        writer.i32(icon.height);
        writer.array(1, |writer| writer.raw(&icon.argb));
    });
}

fn write_menu_property(writer: &mut Writer, property: &str) -> bool {
    match property {
        "Version" => write_variant(writer, PropValue::U32(3)),
        "TextDirection" => write_variant(writer, PropValue::Str(Cow::Borrowed("ltr"))),
        "Status" => write_variant(writer, PropValue::Str(Cow::Borrowed("normal"))),
        "IconThemePath" => write_variant(writer, PropValue::StrList(&[])),
        _ => return false,
    }
    true
}

fn menu_node_exists(id: i32, snapshot: &Snapshot) -> bool {
    matches!(
        id,
        ID_ROOT | ID_TOGGLE | ID_PROFILES | ID_SHOW | ID_SEPARATOR | ID_EXIT
    ) || (id >= ID_PROFILE_BASE
        && snapshot
            .profiles
            .get((id - ID_PROFILE_BASE) as usize)
            .is_some())
}

fn menu_node_properties<'a>(
    id: i32,
    lang: Lang,
    snapshot: &'a Snapshot,
) -> Vec<(&'static str, PropValue<'a>)> {
    let toggle_enabled = snapshot.online || snapshot.running;
    match id {
        ID_ROOT => vec![("children-display", PropValue::Str(Cow::Borrowed("submenu")))],
        ID_TOGGLE => vec![
            (
                "label",
                PropValue::Str(Cow::Borrowed(crate::i18n::tr(
                    lang,
                    if snapshot.running {
                        Key::TrayStop
                    } else {
                        Key::TrayStart
                    },
                ))),
            ),
            ("enabled", PropValue::Bool(toggle_enabled)),
        ],
        ID_PROFILES => vec![
            (
                "label",
                PropValue::Str(Cow::Borrowed(crate::i18n::tr(lang, Key::TrayProfiles))),
            ),
            ("enabled", PropValue::Bool(!snapshot.profiles.is_empty())),
            ("children-display", PropValue::Str(Cow::Borrowed("submenu"))),
        ],
        ID_SHOW => vec![
            (
                "label",
                PropValue::Str(Cow::Borrowed(crate::i18n::tr(lang, Key::TrayShow))),
            ),
            ("enabled", PropValue::Bool(true)),
        ],
        ID_SEPARATOR => vec![("type", PropValue::Str(Cow::Borrowed("separator")))],
        ID_EXIT => vec![
            (
                "label",
                PropValue::Str(Cow::Borrowed(crate::i18n::tr(lang, Key::TrayExit))),
            ),
            ("enabled", PropValue::Bool(true)),
        ],
        _ if id >= ID_PROFILE_BASE => {
            let Some(item) = snapshot.profiles.get((id - ID_PROFILE_BASE) as usize) else {
                return Vec::new();
            };
            let active = item.key == snapshot.active;
            vec![
                ("label", PropValue::Str(Cow::Owned(item.label.clone()))),
                ("enabled", PropValue::Bool(true)),
                ("toggle-type", PropValue::Str(Cow::Borrowed("checkmark"))),
                ("toggle-state", PropValue::I32(if active { 1 } else { 0 })),
            ]
        }
        _ => Vec::new(),
    }
}

fn write_menu_node_properties(writer: &mut Writer, id: i32, lang: Lang, snapshot: &Snapshot) {
    writer.array(8, |writer| {
        for (key, value) in menu_node_properties(id, lang, snapshot) {
            write_dict_entry(writer, key, value);
        }
    });
}

fn write_menu_node_property(
    writer: &mut Writer,
    id: i32,
    name: &str,
    lang: Lang,
    snapshot: &Snapshot,
) -> bool {
    let Some((_, value)) = menu_node_properties(id, lang, snapshot)
        .into_iter()
        .find(|(key, _)| *key == name)
    else {
        return false;
    };
    write_variant(writer, value);
    true
}

fn write_menu_children(writer: &mut Writer, id: i32, lang: Lang, snapshot: &Snapshot) {
    writer.array(1, |writer| {
        let mut write_child = |child_id: i32| {
            writer.signature("(ia{sv}av)");
            write_menu_node(writer, child_id, lang, snapshot);
        };
        match id {
            ID_ROOT => {
                for child in [ID_TOGGLE, ID_PROFILES, ID_SHOW, ID_SEPARATOR, ID_EXIT] {
                    write_child(child);
                }
            }
            ID_PROFILES => {
                for index in 0..snapshot.profiles.len() {
                    write_child(ID_PROFILE_BASE + index as i32);
                }
            }
            _ => {}
        }
    });
}

fn write_menu_node(writer: &mut Writer, id: i32, lang: Lang, snapshot: &Snapshot) {
    writer.align(8);
    writer.i32(id);
    write_menu_node_properties(writer, id, lang, snapshot);
    write_menu_children(writer, id, lang, snapshot);
}

const INTROSPECTION_XML: &str = r#"<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN"
"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
  <interface name="org.freedesktop.DBus.Introspectable">
    <method name="Introspect">
      <arg name="xml_data" type="s" direction="out"/>
    </method>
  </interface>
  <interface name="org.freedesktop.DBus.Peer">
    <method name="Ping"/>
    <method name="GetMachineId">
      <arg name="machine_uuid" type="s" direction="out"/>
    </method>
  </interface>
  <interface name="org.freedesktop.DBus.Properties">
    <method name="Get">
      <arg name="interface_name" type="s" direction="in"/>
      <arg name="property_name" type="s" direction="in"/>
      <arg name="value" type="v" direction="out"/>
    </method>
    <method name="GetAll">
      <arg name="interface_name" type="s" direction="in"/>
      <arg name="properties" type="a{sv}" direction="out"/>
    </method>
    <method name="Set">
      <arg name="interface_name" type="s" direction="in"/>
      <arg name="property_name" type="s" direction="in"/>
      <arg name="value" type="v" direction="in"/>
    </method>
    <signal name="PropertiesChanged">
      <arg name="interface_name" type="s"/>
      <arg name="changed_properties" type="a{sv}"/>
      <arg name="invalidated_properties" type="as"/>
    </signal>
  </interface>
  <interface name="org.kde.StatusNotifierItem">
    <method name="Activate">
      <arg name="x" type="i" direction="in"/>
      <arg name="y" type="i" direction="in"/>
    </method>
    <method name="SecondaryActivate">
      <arg name="x" type="i" direction="in"/>
      <arg name="y" type="i" direction="in"/>
    </method>
    <method name="ContextMenu">
      <arg name="x" type="i" direction="in"/>
      <arg name="y" type="i" direction="in"/>
    </method>
    <method name="Scroll">
      <arg name="delta" type="i" direction="in"/>
      <arg name="orientation" type="s" direction="in"/>
    </method>
    <signal name="NewTitle"/>
    <signal name="NewIcon"/>
    <signal name="NewAttentionIcon"/>
    <signal name="NewOverlayIcon"/>
    <signal name="NewToolTip"/>
    <signal name="NewStatus">
      <arg name="status" type="s"/>
    </signal>
    <property name="Category" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="WindowId" type="u" access="read"/>
    <property name="IconThemePath" type="s" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="IconPixmap" type="a(iiay)" access="read"/>
    <property name="OverlayIconName" type="s" access="read"/>
    <property name="OverlayIconPixmap" type="a(iiay)" access="read"/>
    <property name="AttentionIconName" type="s" access="read"/>
    <property name="AttentionIconPixmap" type="a(iiay)" access="read"/>
    <property name="AttentionMovieName" type="s" access="read"/>
    <property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <property name="Menu" type="o" access="read"/>
  </interface>
  <interface name="com.canonical.dbusmenu">
    <method name="GetLayout">
      <arg name="parentId" type="i" direction="in"/>
      <arg name="recursionDepth" type="i" direction="in"/>
      <arg name="propertyNames" type="as" direction="in"/>
      <arg name="revision" type="u" direction="out"/>
      <arg name="layout" type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="GetGroupProperties">
      <arg name="ids" type="ai" direction="in"/>
      <arg name="propertyNames" type="as" direction="in"/>
      <arg name="properties" type="a(ia{sv})" direction="out"/>
    </method>
    <method name="GetProperty">
      <arg name="id" type="i" direction="in"/>
      <arg name="name" type="s" direction="in"/>
      <arg name="value" type="v" direction="out"/>
    </method>
    <method name="Event">
      <arg name="id" type="i" direction="in"/>
      <arg name="eventId" type="s" direction="in"/>
      <arg name="data" type="v" direction="in"/>
      <arg name="timestamp" type="u" direction="in"/>
    </method>
    <method name="EventGroup">
      <arg name="events" type="a(isvu)" direction="in"/>
      <arg name="idErrors" type="ai" direction="out"/>
    </method>
    <method name="AboutToShow">
      <arg name="id" type="i" direction="in"/>
      <arg name="needUpdate" type="b" direction="out"/>
    </method>
    <method name="AboutToShowGroup">
      <arg name="ids" type="ai" direction="in"/>
      <arg name="idErrors" type="ai" direction="out"/>
      <arg name="idUpdateNeeded" type="ai" direction="out"/>
    </method>
    <signal name="ItemsPropertiesUpdated">
      <arg name="updatedProps" type="a(ia{sv})"/>
      <arg name="removedProps" type="a(ias)"/>
    </signal>
    <signal name="LayoutUpdated">
      <arg name="revision" type="u"/>
      <arg name="parent" type="i"/>
    </signal>
    <property name="Version" type="u" access="read"/>
    <property name="TextDirection" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconThemePath" type="as" access="read"/>
  </interface>
</node>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_round_trip_preserves_fields_and_body() {
        let mut body = Writer::new();
        body.array(8, |writer| {
            write_dict_entry(writer, "label", PropValue::Str(Cow::Borrowed("Start")));
            write_dict_entry(writer, "enabled", PropValue::Bool(true));
            write_dict_entry(writer, "toggle-state", PropValue::I32(1));
        });
        let fields = HeaderFields {
            path: Some(MENU_PATH.to_string()),
            interface: Some(MENU_IFACE.to_string()),
            member: Some("GetLayout".to_string()),
            destination: Some("org.example.Service".to_string()),
            signature: Some("a{sv}".to_string()),
            ..Default::default()
        };
        let encoded = encode_message(1, 0, 42, &fields, &body.buf);
        assert_eq!(frame_len(&encoded).unwrap(), Some(encoded.len()));
        let decoded = decode_message(&encoded).unwrap();
        assert_eq!(decoded.kind, 1);
        assert_eq!(decoded.serial, 42);
        assert_eq!(decoded.fields.path.as_deref(), Some(MENU_PATH));
        assert_eq!(decoded.fields.member.as_deref(), Some("GetLayout"));
        assert_eq!(decoded.fields.signature.as_deref(), Some("a{sv}"));
        let Value::Array(entries) = &decoded.body[0] else {
            panic!("expected dictionary array");
        };
        assert_eq!(entries.len(), 3);
        let Value::Struct(first) = &entries[0] else {
            panic!("expected dict entry struct");
        };
        assert_eq!(first[0].as_str(), Some("label"));
        assert!(
            matches!(&first[1], Value::Variant(sig, value) if sig == "s" && value.as_str() == Some("Start"))
        );
    }

    #[test]
    fn frame_len_handles_partial_messages() {
        let body = Writer::new();
        let fields = HeaderFields {
            path: Some(SNI_PATH.to_string()),
            member: Some("NewToolTip".to_string()),
            ..Default::default()
        };
        let encoded = encode_message(4, 0, 7, &fields, &body.buf);
        assert_eq!(frame_len(&encoded[..8]).unwrap(), None);
        assert_eq!(frame_len(&encoded[..encoded.len() - 1]).unwrap(), None);
        assert_eq!(frame_len(&encoded).unwrap(), Some(encoded.len()));
    }

    #[test]
    fn menu_layout_contains_expected_nodes_and_profiles() {
        let snapshot = Snapshot {
            online: true,
            running: true,
            paused: false,
            profiles: vec![
                super::super::ProfileItem {
                    key: "preset:default".to_string(),
                    label: "Default".to_string(),
                },
                super::super::ProfileItem {
                    key: "user:Work".to_string(),
                    label: "Work".to_string(),
                },
            ],
            active: "user:Work".to_string(),
        };
        let mut body = Writer::new();
        body.u32(4);
        write_menu_node(&mut body, ID_ROOT, Lang::En, &snapshot);
        // Decode as the DBusMenu reply signature and verify the profile checkmark.
        let fields = HeaderFields {
            signature: Some("u(ia{sv}av)".to_string()),
            ..Default::default()
        };
        let message = encode_message(2, 0, 1, &fields, &body.buf);
        let decoded = decode_message(&message).unwrap();
        let Value::Struct(root) = &decoded.body[1] else {
            panic!("expected root node struct");
        };
        assert_eq!(root[0], Value::I32(ID_ROOT));
        let Value::Array(children) = &root[2] else {
            panic!("expected children array");
        };
        assert_eq!(children.len(), 5);
        // Find the Profiles child and inspect its submenu.
        let profiles = children
            .iter()
            .find_map(|child| match child {
                Value::Variant(_, node) => {
                    let Value::Struct(node) = node.as_ref() else {
                        return None;
                    };
                    (node[0] == Value::I32(ID_PROFILES)).then_some(node)
                }
                _ => None,
            })
            .expect("profiles submenu must exist");
        let Value::Array(profile_children) = &profiles[2] else {
            panic!("expected profile children");
        };
        assert_eq!(profile_children.len(), 2);
        let Value::Variant(_, second) = &profile_children[1] else {
            panic!("expected profile variant");
        };
        let Value::Struct(second) = second.as_ref() else {
            panic!("expected profile node");
        };
        assert_eq!(second[0], Value::I32(ID_PROFILE_BASE + 1));
        let Value::Array(props) = &second[1] else {
            panic!("expected properties array");
        };
        let active = props.iter().any(|entry| match entry {
            Value::Struct(pair) => {
                pair[0].as_str() == Some("toggle-state")
                    && matches!(&pair[1], Value::Variant(sig, value) if sig == "i" && value.as_ref() == &Value::I32(1))
            }
            _ => false,
        });
        assert!(active, "active profile must be checked");
    }

    #[test]
    fn icon_properties_round_trip_as_valid_variants() {
        let icon = TrayIcon {
            width: 2,
            height: 1,
            argb: vec![255, 1, 2, 3, 128, 4, 5, 6],
        };
        let snapshot = Snapshot::default();
        let mut writer = Writer::new();
        assert!(write_sni_property(
            &mut writer,
            "IconPixmap",
            &icon,
            Lang::En,
            &snapshot
        ));
        assert!(write_sni_property(
            &mut writer,
            "ToolTip",
            &icon,
            Lang::En,
            &snapshot
        ));
        let fields = HeaderFields {
            signature: Some("vv".to_string()),
            ..Default::default()
        };
        let encoded = encode_message(2, 0, 1, &fields, &writer.buf);
        let decoded = decode_message(&encoded).unwrap();
        let Value::Variant(sig, pixmaps) = &decoded.body[0] else {
            panic!("expected icon variant");
        };
        assert_eq!(sig, "a(iiay)");
        let Value::Array(items) = pixmaps.as_ref() else {
            panic!("expected pixmap array");
        };
        let Value::Struct(pixmap) = &items[0] else {
            panic!("expected pixmap struct");
        };
        assert_eq!(pixmap[0], Value::I32(2));
        assert_eq!(pixmap[1], Value::I32(1));
        assert_eq!(pixmap[2], Value::Bytes(vec![255, 1, 2, 3, 128, 4, 5, 6]));
    }

    fn test_client() -> (Client, UnixStream) {
        let (stream, peer) = UnixStream::pair().unwrap();
        let icon = TrayIcon {
            width: 1,
            height: 1,
            argb: vec![255, 1, 2, 3],
        };
        (
            Client {
                stream,
                read_buf: Vec::new(),
                write_buf: Vec::new(),
                serial: 1,
                revision: 1,
                icon,
            },
            peer,
        )
    }

    fn request_with_signature(
        path: &str,
        interface: &str,
        member: &str,
        signature: &str,
        body: &[u8],
    ) -> Message {
        decode_message(&encode_message(
            1,
            0,
            10,
            &HeaderFields {
                path: Some(path.to_string()),
                interface: Some(interface.to_string()),
                member: Some(member.to_string()),
                signature: (!signature.is_empty()).then(|| signature.to_string()),
                ..Default::default()
            },
            body,
        ))
        .unwrap()
    }

    fn request(path: &str, interface: &str, member: &str, body: &[u8]) -> Message {
        request_with_signature(path, interface, member, "s", body)
    }

    #[test]
    fn legacy_ayatana_path_is_rejected() {
        let (mut client, _peer) = test_client();
        let mut body = Writer::new();
        body.string(SNI_IFACE);
        let message = request(
            "/org/ayatana/NotificationItem",
            PROPS_IFACE,
            "GetAll",
            &body.buf,
        );
        client.handle_message(&message).unwrap();
        let decoded = decode_message(&client.write_buf).unwrap();
        assert_eq!(decoded.kind, 3);
        assert_eq!(
            decoded.fields.error_name.as_deref(),
            Some("org.freedesktop.DBus.Error.UnknownObject")
        );
    }

    #[test]
    fn sni_path_returns_sni_properties_and_menu_path_is_separate() {
        let (mut client, _peer) = test_client();
        let mut body = Writer::new();
        body.string(SNI_IFACE);
        client
            .handle_message(&request(SNI_PATH, PROPS_IFACE, "GetAll", &body.buf))
            .unwrap();
        let decoded = decode_message(&client.write_buf).unwrap();
        assert_eq!(decoded.kind, 2);
        assert_eq!(decoded.fields.signature.as_deref(), Some("a{sv}"));
        let Value::Array(props) = &decoded.body[0] else {
            panic!("expected properties dict");
        };
        assert!(!props.is_empty());

        client.write_buf.clear();
        let mut body = Writer::new();
        body.string(SNI_IFACE);
        client
            .handle_message(&request(MENU_PATH, PROPS_IFACE, "GetAll", &body.buf))
            .unwrap();
        let decoded = decode_message(&client.write_buf).unwrap();
        let Value::Array(props) = &decoded.body[0] else {
            panic!("expected properties dict");
        };
        assert!(props.is_empty(), "menu path must not expose SNI properties");
    }

    #[test]
    fn menu_has_start_stop_profiles_show_and_exit() {
        let snapshot = Snapshot::default();
        let mut body = Writer::new();
        body.u32(1);
        write_menu_node(&mut body, ID_ROOT, Lang::En, &snapshot);
        let encoded = encode_message(
            2,
            0,
            1,
            &HeaderFields {
                signature: Some("u(ia{sv}av)".to_string()),
                ..Default::default()
            },
            &body.buf,
        );
        let decoded = decode_message(&encoded).unwrap();
        let Value::Struct(root) = &decoded.body[1] else {
            panic!("expected root node");
        };
        let Value::Array(children) = &root[2] else {
            panic!("expected children");
        };
        assert_eq!(children.len(), 5);
        let ids: Vec<i32> = children
            .iter()
            .map(|child| match child {
                Value::Variant(_, node) => match node.as_ref() {
                    Value::Struct(node) => match &node[0] {
                        Value::I32(id) => *id,
                        _ => panic!("expected node id"),
                    },
                    _ => panic!("expected node struct"),
                },
                _ => panic!("expected variant node"),
            })
            .collect();
        assert_eq!(
            ids,
            vec![ID_TOGGLE, ID_PROFILES, ID_SHOW, ID_SEPARATOR, ID_EXIT]
        );
    }

    #[test]
    fn toggle_label_and_enabled_state_follow_session() {
        let label = |snapshot: &Snapshot| {
            menu_node_properties(ID_TOGGLE, Lang::En, snapshot)
                .into_iter()
                .find_map(|(key, value)| match (key, value) {
                    ("label", PropValue::Str(value)) => Some(value.into_owned()),
                    _ => None,
                })
                .expect("toggle label")
        };
        let enabled = |snapshot: &Snapshot| {
            menu_node_properties(ID_TOGGLE, Lang::En, snapshot)
                .into_iter()
                .find_map(|(key, value)| match (key, value) {
                    ("enabled", PropValue::Bool(value)) => Some(value),
                    _ => None,
                })
                .expect("toggle enabled")
        };

        let stopped = Snapshot::default();
        assert_eq!(label(&stopped), "Start");
        assert!(!enabled(&stopped));

        let online = Snapshot {
            online: true,
            ..Default::default()
        };
        assert_eq!(label(&online), "Start");
        assert!(enabled(&online));

        let running = Snapshot {
            online: true,
            running: true,
            ..Default::default()
        };
        assert_eq!(label(&running), "Stop");
        assert!(enabled(&running));

        let stale = Snapshot {
            running: true,
            ..Default::default()
        };
        assert_eq!(label(&stale), "Stop");
        assert!(enabled(&stale));
    }

    #[test]
    fn get_layout_returns_requested_profile_submenu() {
        super::super::set_snapshot(Snapshot {
            profiles: vec![
                super::super::ProfileItem {
                    key: "preset:default".to_string(),
                    label: "Default".to_string(),
                },
                super::super::ProfileItem {
                    key: "user:Work".to_string(),
                    label: "Work".to_string(),
                },
            ],
            ..Default::default()
        });
        let (mut client, _peer) = test_client();
        let mut body = Writer::new();
        body.i32(ID_PROFILES);
        body.i32(-1);
        body.array(4, |_| {});
        client
            .handle_message(&request_with_signature(
                MENU_PATH,
                MENU_IFACE,
                "GetLayout",
                "iias",
                &body.buf,
            ))
            .unwrap();
        let decoded = decode_message(&client.write_buf).unwrap();
        assert_eq!(decoded.kind, 2);
        let Value::Struct(node) = &decoded.body[1] else {
            panic!("expected layout node");
        };
        assert_eq!(node[0], Value::I32(ID_PROFILES));
        let Value::Array(children) = &node[2] else {
            panic!("expected profile children");
        };
        let ids: Vec<i32> = children
            .iter()
            .map(|child| match child {
                Value::Variant(_, node) => match node.as_ref() {
                    Value::Struct(node) => match &node[0] {
                        Value::I32(id) => *id,
                        _ => panic!("expected node id"),
                    },
                    _ => panic!("expected node struct"),
                },
                _ => panic!("expected variant node"),
            })
            .collect();
        assert_eq!(ids, vec![ID_PROFILE_BASE, ID_PROFILE_BASE + 1]);
        super::super::set_snapshot(Snapshot::default());
    }
}
