//! Minimal in-process D-Bus wire client used by the Linux tray and the
//! desktop-portal global-hotkey backend.

use std::env;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};

const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;
const STARTUP_TIMEOUT: Duration = Duration::from_secs(3);

/// A single parsed D-Bus message. Only the fields needed by the tray are kept.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub(crate) struct Message {
    pub(crate) kind: u8,
    pub(crate) flags: u8,
    pub(crate) serial: u32,
    pub(crate) fields: HeaderFields,
    pub(crate) body: Vec<Value>,
}

#[derive(Default)]
pub(crate) struct HeaderFields {
    pub(crate) path: Option<String>,
    pub(crate) interface: Option<String>,
    pub(crate) member: Option<String>,
    pub(crate) error_name: Option<String>,
    pub(crate) reply_serial: Option<u32>,
    pub(crate) destination: Option<String>,
    pub(crate) sender: Option<String>,
    pub(crate) signature: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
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
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn as_u32(&self) -> Option<u32> {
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

    pub(crate) fn align(&mut self, alignment: usize) -> Result<()> {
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

    pub(crate) fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub(crate) fn i32(&mut self) -> Result<i32> {
        self.align(4)?;
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub(crate) fn u32(&mut self) -> Result<u32> {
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

    pub(crate) fn string(&mut self) -> Result<String> {
        self.align(4)?;
        let length = u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize;
        let bytes = self.take(length)?;
        let nul = self.u8()?;
        if nul != 0 {
            bail!("D-Bus string is not NUL terminated");
        }
        String::from_utf8(bytes.to_vec()).map_err(|_| anyhow!("D-Bus string is not valid UTF-8"))
    }

    pub(crate) fn signature(&mut self) -> Result<String> {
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

pub(crate) struct Writer {
    pub(crate) buf: Vec<u8>,
}

impl Writer {
    pub(crate) fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub(crate) fn align(&mut self, alignment: usize) {
        let rem = self.buf.len() % alignment;
        if rem != 0 {
            self.buf.resize(self.buf.len() + alignment - rem, 0);
        }
    }

    pub(crate) fn raw(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub(crate) fn u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub(crate) fn bool(&mut self, value: bool) {
        self.align(4);
        self.raw(&(u32::from(value)).to_le_bytes());
    }

    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub(crate) fn i32(&mut self, value: i32) {
        self.align(4);
        self.raw(&value.to_le_bytes());
    }

    pub(crate) fn u32(&mut self, value: u32) {
        self.align(4);
        self.raw(&value.to_le_bytes());
    }

    pub(crate) fn string(&mut self, value: &str) {
        self.align(4);
        self.raw(&(value.len() as u32).to_le_bytes());
        self.raw(value.as_bytes());
        self.u8(0);
    }

    pub(crate) fn signature(&mut self, value: &str) {
        self.u8(value.len() as u8);
        self.raw(value.as_bytes());
        self.u8(0);
    }

    pub(crate) fn array(&mut self, element_alignment: usize, write: impl FnOnce(&mut Self)) {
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

pub(crate) fn encode_message(
    kind: u8,
    flags: u8,
    serial: u32,
    fields: &HeaderFields,
    body: &[u8],
) -> Vec<u8> {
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

pub(crate) fn frame_len(buffer: &[u8]) -> Result<Option<usize>> {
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

pub(crate) fn decode_message(data: &[u8]) -> Result<Message> {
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

pub(crate) fn method_call(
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

pub(crate) struct SyncConn {
    pub(crate) stream: UnixStream,
    pub(crate) serial: u32,
}

impl SyncConn {
    pub(crate) fn connect() -> Result<(Self, String)> {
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

    pub(crate) fn next_serial(&mut self) -> u32 {
        self.serial = self.serial.wrapping_add(1);
        if self.serial == 0 {
            self.serial = 1;
        }
        self.serial
    }

    #[allow(dead_code)]
    pub(crate) fn read_message(&mut self) -> Result<Message> {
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
        decode_message(&message)
    }

    pub(crate) fn call(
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

pub(crate) fn open_session_bus() -> Result<UnixStream> {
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

pub(crate) fn unix_path(value: &str) -> Result<PathBuf> {
    let bytes = percent_decode(value)?;
    Ok(PathBuf::from(OsString::from_vec(bytes)))
}

pub(crate) fn percent_decode(value: &str) -> Result<Vec<u8>> {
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

pub(crate) fn authenticate(stream: &mut UnixStream) -> Result<()> {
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
