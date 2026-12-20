//! `MessagePack` messages and binary encrypted columns (Rails `MessagePackMessageSerializer`,
//! `encrypts :logo, message_serializer: MessagePackMessageSerializer.new`; D1302).
//!
//! A `bytea`/`blob` column cannot hold the JSON message of a text column unless the payload is
//! base64'd, so binary attributes store the message as `MessagePack`: `{"p": bin, "h": {..}}`, a
//! nested message in a header as ext type 119. [`EncryptedBinary`] is that column type; the
//! text column [`Encrypted`](crate::Encrypted) cannot be given this serializer (its type is
//! `String`, so Rails' `Errors::Encoding` for "text columns cannot be serialized with message
//! pack" cannot arise).

pub mod wire;

use std::marker::PhantomData;

use crate::ast::Node;
use crate::crypto::{EncryptionError, ErrorKind, Header, Message, Properties, Res};
use crate::driver::Row;
use crate::encryption::Encryptor;
use crate::encryption_context::{self, Mode};
use crate::error::{Error, Result};
use crate::expr::bind_operand;
use crate::expr::{Fragment, IntoExpr, Operand, Present, Value};
use crate::key_provider::KeyProvider;
use crate::types::{Bind, LogicalType, NotNull, SqlType};

const EXT_MESSAGE: i8 = 119;

fn bad(m: &str) -> EncryptionError {
    EncryptionError::of(ErrorKind::Decryption, m)
}

/// Serializes a [`Message`] as `MessagePack` (Rails `MessagePackMessageSerializer`).
pub struct MessagePackSerializer;

impl MessagePackSerializer {
    /// The `MessagePack` bytes of `message`.
    #[must_use]
    pub fn dump(message: &Message) -> Vec<u8> {
        let mut out = Vec::new();
        write_message(&mut out, message);
        out
    }

    /// Parse a message. Anything else (random bytes, JSON, a message nested two deep) is a
    /// `Decryption` error.
    pub fn load(bytes: &[u8]) -> Res<Message> {
        let mut r = Reader { bytes, at: 0 };
        let message = read_message(&mut r, 0)?;
        if r.at != bytes.len() {
            return Err(bad("trailing data after the message"));
        }
        Ok(message)
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "deliberate `as` conversion; the range is bounded by the surrounding format or length checks, and a checked conversion would add a hot-path branch"
)]
fn write_sized(out: &mut Vec<u8>, len: usize, tags: [u8; 3]) {
    if let Ok(n) = u8::try_from(len) {
        out.extend([tags[0], n]);
    } else if let Ok(n) = u16::try_from(len) {
        out.push(tags[1]);
        out.extend(n.to_be_bytes());
    } else {
        out.push(tags[2]);
        out.extend((len as u32).to_be_bytes());
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "deliberate `as` conversion; the range is bounded by the surrounding format or length checks, and a checked conversion would add a hot-path branch"
)]
fn write_str(out: &mut Vec<u8>, s: &str) {
    if s.len() < 32 {
        out.push(0xa0 | s.len() as u8);
    } else {
        write_sized(out, s.len(), [0xd9, 0xda, 0xdb]);
    }
    out.extend(s.as_bytes());
}

fn write_bin(out: &mut Vec<u8>, b: &[u8]) {
    write_sized(out, b.len(), [0xc4, 0xc5, 0xc6]);
    out.extend(b);
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "deliberate `as` conversion; the range is bounded by the surrounding format or length checks, and a checked conversion would add a hot-path branch"
)]
fn write_map_len(out: &mut Vec<u8>, n: usize) {
    if n < 16 {
        out.push(0x80 | n as u8);
    } else {
        out.push(0xde);
        out.extend((n as u16).to_be_bytes());
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "deliberate `as` conversion; the range is bounded by the surrounding format or length checks, and a checked conversion would add a hot-path branch"
)]
fn write_message(out: &mut Vec<u8>, m: &Message) {
    write_map_len(out, 2);
    write_str(out, "p");
    match &m.payload {
        Some(p) => write_bin(out, p),
        None => out.push(0xc0),
    }
    write_str(out, "h");
    write_map_len(out, m.headers.len());
    for k in m.headers.keys() {
        write_str(out, k);
        match m.headers.get(k) {
            Some(Header::Str(s)) => write_str(out, s),
            Some(Header::Bool(b)) => out.push(if *b { 0xc3 } else { 0xc2 }),
            Some(Header::Int(i)) => {
                out.push(0xd3);
                out.extend(i.to_be_bytes());
            }
            Some(Header::Bytes(b)) => write_bin(out, b),
            Some(Header::Message(inner)) => {
                let mut body = Vec::new();
                write_message(&mut body, inner);
                out.push(0xc9);
                out.extend((body.len() as u32).to_be_bytes());
                out.push(EXT_MESSAGE as u8);
                out.extend(body);
            }
            None => out.push(0xc0),
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len());
        let end = end.ok_or_else(|| bad("truncated message"))?;
        let s = &self.bytes[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u8(&mut self) -> Res<u8> {
        Ok(self.take(1)?[0])
    }
    fn be(&mut self, n: usize) -> Res<usize> {
        Ok(self
            .take(n)?
            .iter()
            .fold(0usize, |a, b| (a << 8) | *b as usize))
    }
}

enum Val {
    Str(String),
    Bin(Vec<u8>),
    Bool(bool),
    Int(i64),
    Nil,
    Map(Vec<(String, Self)>),
    Msg(Message),
}

fn read_val(r: &mut Reader<'_>, depth: usize) -> Res<Val> {
    let tag = r.u8()?;
    let str_of = |r: &mut Reader<'_>, n: usize| -> Res<String> {
        String::from_utf8(r.take(n)?.to_vec()).map_err(|_| bad("invalid UTF-8"))
    };
    Ok(match tag {
        0xc0 => Val::Nil,
        0xc2 => Val::Bool(false),
        0xc3 => Val::Bool(true),
        0x00..=0x7f => Val::Int(i64::from(tag)),
        0xa0..=0xbf => Val::Str(str_of(r, usize::from(tag & 0x1f))?),
        0xd9..=0xdb => {
            // str 8, str 16, str 32: a one, two or four byte length.
            let n = r.be(match tag {
                0xd9 => 1,
                0xda => 2,
                _ => 4,
            })?;
            Val::Str(str_of(r, n)?)
        }
        0xc4..=0xc6 => {
            let n = r.be(1 << (tag - 0xc4))?;
            Val::Bin(r.take(n)?.to_vec())
        }
        0xd3 => Val::Int(i64::from_be_bytes(
            r.take(8)?.try_into().map_err(|_| bad("int"))?,
        )),
        0x80..=0x8f => read_map(r, usize::from(tag & 0x0f), depth)?,
        0xde => {
            let n = r.be(2)?;
            read_map(r, n, depth)?
        }
        0xc7..=0xc9 => read_ext(r, tag, depth)?,
        _ => return Err(bad("unsupported MessagePack type")),
    })
}

/// An extension value (`ext 8/16/32`): the one kind this format uses is a nested message.
#[allow(
    clippy::cast_possible_wrap,
    reason = "deliberate `as` conversion; the value is a count or index far below the signed maximum"
)]
fn read_ext(r: &mut Reader<'_>, tag: u8, depth: usize) -> Res<Val> {
    let n = r.be(1 << (tag - 0xc7))?;
    let kind = r.u8()? as i8;
    let body = r.take(n)?;
    if kind != EXT_MESSAGE {
        return Err(bad("unsupported extension type"));
    }
    if depth > 0 {
        return Err(bad("nested messages deeper than one level"));
    }
    let mut inner = Reader { bytes: body, at: 0 };
    Ok(Val::Msg(read_message(&mut inner, depth + 1)?))
}

fn read_map(r: &mut Reader<'_>, n: usize, depth: usize) -> Res<Val> {
    let mut entries = Vec::with_capacity(n.min(64));
    for _ in 0..n {
        let Val::Str(k) = read_val(r, depth)? else {
            return Err(bad("map keys must be strings"));
        };
        entries.push((k, read_val(r, depth)?));
    }
    Ok(Val::Map(entries))
}

fn read_message(r: &mut Reader<'_>, depth: usize) -> Res<Message> {
    let Val::Map(entries) = read_val(r, depth)? else {
        return Err(bad("not a message"));
    };
    let mut payload = None;
    let mut headers = None;
    for (k, v) in entries {
        match (k.as_str(), v) {
            ("p", Val::Bin(b)) => payload = Some(b),
            ("p", Val::Nil) => {}
            ("h", Val::Map(h)) => headers = Some(h),
            _ => return Err(bad("not a message")),
        }
    }
    let headers = headers.ok_or_else(|| bad("not a message"))?;
    let mut props = Properties::new();
    for (k, v) in headers {
        let header = match v {
            Val::Str(s) => Header::Str(s),
            Val::Bool(b) => Header::Bool(b),
            Val::Int(i) => Header::Int(i),
            Val::Bin(b) => Header::Bytes(b),
            Val::Msg(m) => Header::Message(Box::new(m)),
            Val::Nil | Val::Map(_) => return Err(bad("unsupported header type")),
        };
        props.add(&k, header)?;
    }
    let mut message = Message::new(payload);
    message.add_headers(&props)?;
    Ok(message)
}

// ---- The binary column --------------------------------------------------------------------

/// Which keys a binary attribute uses (see [`Scheme`](crate::Scheme)).
pub trait BinaryScheme: Send + Sync + 'static {
    /// `encrypts :logo, deterministic: true`.
    const DETERMINISTIC: bool = false;
    /// The key set.
    fn encryptor() -> &'static Encryptor;
    /// This attribute's own key provider.
    #[must_use]
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        None
    }
}

impl Encryptor {
    /// Encrypt bytes into a `MessagePack` message.
    pub fn encrypt_bytes(
        &self,
        clear: &[u8],
        deterministic: bool,
        own: Option<&dyn KeyProvider>,
    ) -> Res<Vec<u8>> {
        let ctx = encryption_context::current();
        if ctx.current_mode() == Mode::Null {
            return Ok(clear.to_vec());
        }
        let key = self.provider(deterministic, own, &ctx).encryption_key()?;
        let message = self.content().encrypt_message(clear, &key, deterministic)?;
        Ok(MessagePackSerializer::dump(&message))
    }

    /// Decrypt a `MessagePack` message.
    pub fn decrypt_bytes(
        &self,
        stored: &[u8],
        deterministic: bool,
        own: Option<&dyn KeyProvider>,
    ) -> Res<Vec<u8>> {
        let ctx = encryption_context::current();
        if ctx.current_mode() != Mode::Normal {
            return Ok(stored.to_vec());
        }
        let message = match MessagePackSerializer::load(stored) {
            Ok(m) => m,
            Err(_) if self.supports_unencrypted() => return Ok(stored.to_vec()),
            Err(e) => return Err(e),
        };
        let provider = self.provider(deterministic, own, &ctx);
        let keys = provider.decryption_keys(&message)?;
        if keys.is_empty() {
            return Err(bad("no key matches this message"));
        }
        self.content().decrypt_message(&message, &keys)
    }
}

/// A `bytea`/`blob` column holding an encrypted binary value, as `MessagePack`. The model field is
/// `Option<EncryptedBinary<S>>`; the plaintext bytes are `.0`.
pub struct EncryptedBinary<S: BinaryScheme>(pub Vec<u8>, PhantomData<S>);

impl<S: BinaryScheme> EncryptedBinary<S> {
    /// Wrap plaintext bytes for a write or an equality filter.
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self(bytes.into(), PhantomData)
    }
}

impl<S: BinaryScheme> Clone for EncryptedBinary<S> {
    fn clone(&self) -> Self {
        Self::new(self.0.clone())
    }
}

crate::encryption::filtered_impls!(EncryptedBinary, BinaryScheme);

impl<S: BinaryScheme> SqlType for EncryptedBinary<S> {
    const LOGICAL: LogicalType = LogicalType::Bytes;
    fn to_bind(&self) -> Bind {
        let stored = S::encryptor().encrypt_bytes(&self.0, S::DETERMINISTIC, S::key_provider());
        // See `Encrypted::to_bind`: an unencryptable value binds as an invalid message.
        Bind::Bytes(stored.unwrap_or_default())
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_bytes(index)? {
            None => Ok(None),
            Some(bytes) => S::encryptor()
                .decrypt_bytes(&bytes, S::DETERMINISTIC, S::key_provider())
                .map(|p| Some(Self::new(p)))
                .map_err(|e| Error::decode(index, e.to_string())),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Bytes(bytes) => S::encryptor()
                .decrypt_bytes(bytes, S::DETERMINISTIC, S::key_provider())
                .ok()
                .map(Self::new),
            _ => None,
        }
    }
}

bind_operand!([S: BinaryScheme] EncryptedBinary<S>);

impl<X, T, S: BinaryScheme> Present<X, T> for EncryptedBinary<S> {}
