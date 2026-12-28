// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Named records and the named-state line (moments).
//!
//! **Records.** A record is a struct that names its fields one by one to a `Visitor` (`Named`). The same visit writes
//! it, reads it back, lists its names or fills it from a settings file. `write_record` keeps it as one of our own files,
//! `<data>/<KIND>/<name>.rec`; `read_record` reads it back.
//!
//! The file is self-describing and has no fixed sizes: every field carries its name and its kind, every list its own
//! length, every number its own width, so no count or size is decided by the format. It is little-endian. It starts
//! with an eight-byte mark and the format's version (`FORMAT_VERSION`); the rest is one zstd frame with a checksum, so
//! a damaged file is found, never read as wrong values. A write goes to a temporary file beside the record and is
//! renamed into place, so a reader never sees half a record.
//!
//! A reader finds fields by name. A field the file lacks keeps the value it had (its default); a field the file holds
//! that the record no longer names is skipped; a whole number read into a wider or narrower whole number is kept when it
//! fits. So a record can grow (RULES 7) and an older file still reads. Anything else that does not match (a list where a
//! number is asked for, a number that does not fit) is an error that names the field.
//!
//! The visit's shape: `leaf` for one value, `enter`/`leave` around a nested struct, `list` with the list's length
//! followed by exactly that many element visits (each a leaf, an entered struct, or a list). A reader sets the length
//! to the file's before the elements are visited.
//!
//! **Moments.** The named-state line is a run's named values written at its moments, one JSON object a line
//! (moments.jsonl): `{"moment": "game_state=konami_logo", "time": 0.000000, "values": {...}}`, the values sorted by
//! name. `Moments` decides the moments from the watched names, frame by frame; `moment_line` writes one line.

use std::fmt::Write as _;
use std::io::{self, Read as _, Write as _};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

// ---- The visit ------------------------------------------------------------------------------------------------------

/// One value a visit hands over, by kind, to be read or written in place.
#[derive(Debug)]
pub enum Leaf<'a> {
    I8(&'a mut i8),
    I16(&'a mut i16),
    I32(&'a mut i32),
    I64(&'a mut i64),
    U8(&'a mut u8),
    U16(&'a mut u16),
    U32(&'a mut u32),
    U64(&'a mut u64),
    F32(&'a mut f32),
    Bool(&'a mut bool),
    Text(&'a mut String),
    /// A run of bytes kept whole (a `Vec<u8>` field).
    Bytes(&'a mut Vec<u8>),
}

/// What a `Named` visit talks to: a writer, a reader, a lister of names.
pub trait Visitor {
    /// One value under its name.
    fn leaf(&mut self, name: &str, value: Leaf<'_>);
    /// A nested struct begins; its fields follow until `leave`.
    fn enter(&mut self, name: &str);
    /// The nested struct last entered ends.
    fn leave(&mut self);
    /// A list begins: `len` is its length (a reader sets it to the length it holds), and exactly `len` element visits
    /// follow.
    fn list(&mut self, name: &str, len: &mut usize);
}

/// A struct that names its fields to a visitor.
pub trait Named {
    fn visit(&mut self, v: &mut dyn Visitor);
}

/// A value that can be one field of a `Named` struct: the numbers, `bool`, `String`, a `Named` struct (entered),
/// `Vec`, arrays and `Option` (a list of none or one) of fields.
pub trait Field {
    fn visit_field(&mut self, name: &str, v: &mut dyn Visitor);

    /// A `Vec` of this field: its length, then each element under the list's name. (Bytes are kept whole instead.)
    fn visit_vec(list: &mut Vec<Self>, name: &str, v: &mut dyn Visitor)
    where
        Self: Sized + Default,
    {
        let mut len = list.len();
        v.list(name, &mut len);
        list.resize_with(len, Self::default);
        for item in list.iter_mut() {
            item.visit_field(name, v);
        }
    }
}

/// A record kept in its own file: `<data>/<KIND>/<name>.rec`. Several record types may share a kind (its folder).
pub trait Record: Named + Default {
    const KIND: &'static str;
}

macro_rules! leaf_fields {
    ($($t:ty => $kind:ident),* $(,)?) => {$(
        impl Field for $t {
            fn visit_field(&mut self, name: &str, v: &mut dyn Visitor) {
                v.leaf(name, Leaf::$kind(self));
            }
        }
    )*};
}

leaf_fields!(i8 => I8, i16 => I16, i32 => I32, i64 => I64, u16 => U16, u32 => U32, u64 => U64, f32 => F32,
    bool => Bool, String => Text);

impl Field for u8 {
    fn visit_field(&mut self, name: &str, v: &mut dyn Visitor) {
        v.leaf(name, Leaf::U8(self));
    }

    fn visit_vec(list: &mut Vec<u8>, name: &str, v: &mut dyn Visitor) {
        v.leaf(name, Leaf::Bytes(list));
    }
}

impl<T: Named> Field for T {
    fn visit_field(&mut self, name: &str, v: &mut dyn Visitor) {
        v.enter(name);
        self.visit(v);
        v.leave();
    }
}

impl<T: Field + Default> Field for Vec<T> {
    fn visit_field(&mut self, name: &str, v: &mut dyn Visitor) {
        T::visit_vec(self, name, v);
    }
}

/// An array as a list of its length. A file holding fewer elements leaves the rest as they were; more, the extra are
/// read and dropped.
impl<T: Field + Default, const N: usize> Field for [T; N] {
    fn visit_field(&mut self, name: &str, v: &mut dyn Visitor) {
        let mut len = N;
        v.list(name, &mut len);
        elements(self, len, name, v);
    }
}

/// None or one value, as a list of none or one.
impl<T: Field + Default> Field for Option<T> {
    fn visit_field(&mut self, name: &str, v: &mut dyn Visitor) {
        let mut len = usize::from(self.is_some());
        v.list(name, &mut len);
        if len == 0 {
            *self = None;
            return;
        }
        let value = self.get_or_insert_with(T::default);
        elements(std::slice::from_mut(value), len, name, v);
    }
}

/// Visits `len` elements: `slots` first, any past them into a value that is dropped.
fn elements<T: Field + Default>(slots: &mut [T], len: usize, name: &str, v: &mut dyn Visitor) {
    for i in 0..len {
        match slots.get_mut(i) {
            Some(slot) => slot.visit_field(name, v),
            None => T::default().visit_field(name, v),
        }
    }
}

// ---- The file -------------------------------------------------------------------------------------------------------

/// The version of the record format this engine writes and reads. A file of another version is an error, never
/// guessed at (the disc reader writes the records again).
pub const FORMAT_VERSION: u32 = 1;

/// The record files' extension.
pub const EXTENSION: &str = "rec";

/// The first bytes of every record file.
const MARK: &[u8; 8] = b"NAMEDREC";

/// zstd's level for records: quick to write, small enough.
const LEVEL: i32 = 3;

const TAG_STRUCT: u8 = 0x20;
const TAG_LIST: u8 = 0x21;
/// A list of numbers (or bools) of one kind, kept as their bytes one after another.
const TAG_PACKED: u8 = 0x22;

/// A leaf's kind, as its tag in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    I8 = 1,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F32,
    Bool,
    Text,
    Bytes,
}

impl Kind {
    fn from_tag(tag: u8) -> Option<Kind> {
        use Kind::*;
        [I8, I16, I32, I64, U8, U16, U32, U64, F32, Bool, Text, Bytes].into_iter().find(|k| *k as u8 == tag)
    }

    /// The width of one value in bytes (None: text and bytes carry their own length).
    fn width(self) -> Option<usize> {
        use Kind::*;
        match self {
            I8 | U8 | Bool => Some(1),
            I16 | U16 => Some(2),
            I32 | U32 | F32 => Some(4),
            I64 | U64 => Some(8),
            Text | Bytes => None,
        }
    }

    fn word(self) -> &'static str {
        use Kind::*;
        match self {
            I8 => "an i8",
            I16 => "an i16",
            I32 => "an i32",
            I64 => "an i64",
            U8 => "a u8",
            U16 => "a u16",
            U32 => "a u32",
            U64 => "a u64",
            F32 => "an f32",
            Bool => "a bool",
            Text => "text",
            Bytes => "bytes",
        }
    }

    /// A whole number of this kind from its bytes.
    fn whole(self, b: &[u8]) -> Option<i128> {
        use Kind::*;
        Some(match self {
            I8 => i8::from_le_bytes(b.try_into().ok()?).into(),
            I16 => i16::from_le_bytes(b.try_into().ok()?).into(),
            I32 => i32::from_le_bytes(b.try_into().ok()?).into(),
            I64 => i64::from_le_bytes(b.try_into().ok()?).into(),
            U8 => u8::from_le_bytes(b.try_into().ok()?).into(),
            U16 => u16::from_le_bytes(b.try_into().ok()?).into(),
            U32 => u32::from_le_bytes(b.try_into().ok()?).into(),
            U64 => u64::from_le_bytes(b.try_into().ok()?).into(),
            F32 | Bool | Text | Bytes => return None,
        })
    }
}

fn kind_of(leaf: &Leaf<'_>) -> Kind {
    match leaf {
        Leaf::I8(_) => Kind::I8,
        Leaf::I16(_) => Kind::I16,
        Leaf::I32(_) => Kind::I32,
        Leaf::I64(_) => Kind::I64,
        Leaf::U8(_) => Kind::U8,
        Leaf::U16(_) => Kind::U16,
        Leaf::U32(_) => Kind::U32,
        Leaf::U64(_) => Kind::U64,
        Leaf::F32(_) => Kind::F32,
        Leaf::Bool(_) => Kind::Bool,
        Leaf::Text(_) => Kind::Text,
        Leaf::Bytes(_) => Kind::Bytes,
    }
}

fn put_count(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let low = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

fn put_text(out: &mut Vec<u8>, text: &[u8]) {
    put_count(out, text.len() as u64);
    out.extend_from_slice(text);
}

/// A leaf's value without its tag.
fn put_value(out: &mut Vec<u8>, leaf: &Leaf<'_>) {
    match leaf {
        Leaf::I8(x) => out.extend_from_slice(&x.to_le_bytes()),
        Leaf::I16(x) => out.extend_from_slice(&x.to_le_bytes()),
        Leaf::I32(x) => out.extend_from_slice(&x.to_le_bytes()),
        Leaf::I64(x) => out.extend_from_slice(&x.to_le_bytes()),
        Leaf::U8(x) => out.push(**x),
        Leaf::U16(x) => out.extend_from_slice(&x.to_le_bytes()),
        Leaf::U32(x) => out.extend_from_slice(&x.to_le_bytes()),
        Leaf::U64(x) => out.extend_from_slice(&x.to_le_bytes()),
        Leaf::F32(x) => out.extend_from_slice(&x.to_le_bytes()),
        Leaf::Bool(x) => out.push(u8::from(**x)),
        Leaf::Text(x) => put_text(out, x.as_bytes()),
        Leaf::Bytes(x) => put_text(out, x),
    }
}

/// A packed list's bytes as tagged elements, for a list whose elements turn out not all of one kind.
fn unpack(kind: Kind, packed: &[u8]) -> Vec<u8> {
    let width = kind.width().unwrap_or(1);
    let mut out = Vec::with_capacity(packed.len() + packed.len() / width);
    for value in packed.chunks(width) {
        out.push(kind as u8);
        out.extend_from_slice(value);
    }
    out
}

/// What the writer is inside of.
enum Frame {
    Struct { name: String, count: u64, body: Vec<u8> },
    /// A list still waiting for `remaining` elements; while every element so far is a number of one kind, packed.
    List { name: String, remaining: usize, count: u64, packed: Option<Kind>, body: Vec<u8> },
}

/// The visitor that writes a record's body.
struct Writer {
    stack: Vec<Frame>,
    error: Option<String>,
}

impl Writer {
    fn new() -> Writer {
        Writer { stack: vec![Frame::Struct { name: String::new(), count: 0, body: Vec::new() }], error: None }
    }

    fn fail(&mut self, error: String) {
        self.error.get_or_insert(error);
    }

    /// Adds one field (in a struct, under its name) or one element (in a list), written by `put`.
    fn add(&mut self, name: &str, put: impl FnOnce(&mut Vec<u8>)) {
        match self.stack.last_mut() {
            Some(Frame::Struct { count, body, .. }) => {
                put_text(body, name.as_bytes());
                put(body);
                *count += 1;
            }
            Some(Frame::List { count, packed, body, .. }) => {
                if let Some(kind) = packed.take() {
                    *body = unpack(kind, body);
                }
                put(body);
                *count += 1;
                self.element_done();
            }
            None => self.fail(format!("'{name}' visited after the record's end")),
        }
    }

    /// One element of the list on top is done: a list that has all its elements is closed into its parent.
    fn element_done(&mut self) {
        loop {
            let Some(Frame::List { remaining, .. }) = self.stack.last_mut() else { return };
            *remaining -= 1;
            if *remaining > 0 {
                return;
            }
            let Some(Frame::List { name, count, packed, body, .. }) = self.stack.pop() else { return };
            let mut node = Vec::with_capacity(body.len() + 12);
            match packed {
                Some(kind) => {
                    node.push(TAG_PACKED);
                    node.push(kind as u8);
                }
                None => node.push(TAG_LIST),
            }
            put_count(&mut node, count);
            node.extend_from_slice(&body);
            match self.stack.last_mut() {
                Some(Frame::Struct { count, body, .. }) => {
                    put_text(body, name.as_bytes());
                    body.extend_from_slice(&node);
                    *count += 1;
                    return;
                }
                Some(Frame::List { count, packed, body, .. }) => {
                    if let Some(kind) = packed.take() {
                        *body = unpack(kind, body);
                    }
                    body.extend_from_slice(&node);
                    *count += 1;
                    // The parent list's element is done too: go round.
                }
                None => return self.fail(format!("list '{name}' closed outside the record")),
            }
        }
    }

    /// The record's body: its root struct.
    fn finish(mut self) -> Result<Vec<u8>, String> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if self.stack.len() != 1 {
            let open = match self.stack.last() {
                Some(Frame::Struct { name, .. }) => format!("struct '{name}' was entered and never left"),
                Some(Frame::List { name, remaining, .. }) => format!("list '{name}' still waits for {remaining} elements"),
                None => "the record's root was left".to_string(),
            };
            return Err(open);
        }
        let Some(Frame::Struct { count, body, .. }) = self.stack.pop() else {
            return Err("the record's root is not a struct".to_string());
        };
        let mut out = Vec::with_capacity(body.len() + 12);
        out.push(TAG_STRUCT);
        put_count(&mut out, count);
        out.extend_from_slice(&body);
        Ok(out)
    }
}

impl Visitor for Writer {
    fn leaf(&mut self, name: &str, value: Leaf<'_>) {
        let kind = kind_of(&value);
        if let Some(Frame::List { count, packed, body, .. }) = self.stack.last_mut()
            && kind.width().is_some()
            && (*count == 0 || *packed == Some(kind))
        {
            *packed = Some(kind);
            put_value(body, &value);
            *count += 1;
            self.element_done();
            return;
        }
        self.add(name, |body| {
            body.push(kind as u8);
            put_value(body, &value);
        });
    }

    fn enter(&mut self, name: &str) {
        self.stack.push(Frame::Struct { name: name.to_string(), count: 0, body: Vec::new() });
    }

    fn leave(&mut self) {
        if self.stack.len() <= 1 {
            return self.fail("left more structs than were entered".to_string());
        }
        match self.stack.pop() {
            Some(Frame::Struct { name, count, body }) => self.add(&name, |out| {
                out.push(TAG_STRUCT);
                put_count(out, count);
                out.extend_from_slice(&body);
            }),
            Some(Frame::List { name, remaining, .. }) => {
                self.fail(format!("left a struct while list '{name}' still waits for {remaining} elements"))
            }
            None => {}
        }
    }

    fn list(&mut self, name: &str, len: &mut usize) {
        if *len == 0 {
            self.add(name, |out| {
                out.push(TAG_LIST);
                put_count(out, 0);
            });
        } else {
            self.stack.push(Frame::List {
                name: name.to_string(),
                remaining: *len,
                count: 0,
                packed: None,
                body: Vec::new(),
            });
        }
    }
}

/// A record's body read back as a tree; the values still the file's bytes.
#[derive(Debug)]
enum Node<'a> {
    Leaf(Kind, &'a [u8]),
    Struct(Vec<(&'a str, Node<'a>)>),
    List(Vec<Node<'a>>),
    /// `count` values of one kind, one after another.
    Packed(Kind, usize, &'a [u8]),
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
    /// How many structs and lists it is inside of now.
    depth: usize,
}

/// How deep a record's structs and lists go at the most (ours: of the 23,570 records of a prepared game none goes past
/// 9). A file made to go on inward would use up the thread's stack, which ends the program.
const DEEPEST: usize = 32;

impl<'a> Parser<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&end| end <= self.bytes.len()).ok_or("the body ends too soon")?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn count(&mut self) -> Result<usize, String> {
        let mut n: u64 = 0;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            n |= u64::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                return usize::try_from(n).map_err(|_| "a count too large for this machine".to_string());
            }
        }
        Err("a count longer than 64 bits".to_string())
    }

    /// A count of things each at least `least` bytes long: never more than the bytes left could hold.
    fn count_of(&mut self, least: usize) -> Result<usize, String> {
        let n = self.count()?;
        if n > (self.bytes.len() - self.at) / least {
            return Err(format!("a count of {n} past the body's end"));
        }
        Ok(n)
    }

    fn text(&mut self) -> Result<&'a [u8], String> {
        let n = self.count()?;
        self.take(n)
    }

    fn node(&mut self) -> Result<Node<'a>, String> {
        if self.depth > DEEPEST {
            return Err(format!("structs and lists more than {DEEPEST} deep"));
        }
        self.depth += 1;
        let node = self.node_here();
        self.depth -= 1;
        node
    }

    fn node_here(&mut self) -> Result<Node<'a>, String> {
        match self.byte()? {
            TAG_STRUCT => {
                let n = self.count_of(2)?;
                let mut fields = Vec::with_capacity(n);
                for _ in 0..n {
                    let name = std::str::from_utf8(self.text()?).map_err(|_| "a field name that is not UTF-8")?;
                    fields.push((name, self.node()?));
                }
                Ok(Node::Struct(fields))
            }
            TAG_LIST => {
                let n = self.count_of(1)?;
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.node()?);
                }
                Ok(Node::List(items))
            }
            TAG_PACKED => {
                let tag = self.byte()?;
                let kind = Kind::from_tag(tag).ok_or(format!("a packed list of unknown kind {tag}"))?;
                let width = kind.width().ok_or("a packed list of text or bytes")?;
                let n = self.count()?;
                let len = n.checked_mul(width).ok_or("a packed list too long")?;
                Ok(Node::Packed(kind, n, self.take(len)?))
            }
            tag => {
                let kind = Kind::from_tag(tag).ok_or(format!("an unknown tag {tag}"))?;
                let value = match kind.width() {
                    Some(width) => self.take(width)?,
                    None => self.text()?,
                };
                Ok(Node::Leaf(kind, value))
            }
        }
    }
}

/// Where the reader is.
enum Cursor<'t, 'a> {
    Struct { fields: &'t [(&'a str, Node<'a>)], next: usize },
    /// A list the file holds, `remaining` element visits still to come.
    List { items: Items<'t, 'a>, next: usize, remaining: usize },
    /// A struct the file lacks: everything in it keeps its value.
    Missing,
    /// A list the file lacks: its elements keep their values.
    MissingList { remaining: usize },
}

#[derive(Clone, Copy)]
enum Items<'t, 'a> {
    Nodes(&'t [Node<'a>]),
    Packed(Kind, &'a [u8]),
}

/// What the file holds for the next visit.
enum Found<'t, 'a> {
    Node(&'t Node<'a>),
    Value(Kind, &'a [u8]),
    Missing,
}

/// The visitor that reads a record from its tree.
struct Reader<'t, 'a> {
    stack: Vec<Cursor<'t, 'a>>,
    error: Option<String>,
}

impl<'t, 'a> Reader<'t, 'a> {
    fn fail(&mut self, error: String) {
        self.error.get_or_insert(error);
    }

    /// The file's field `name` (in a struct, by name) or the next element (in a list).
    fn next(&mut self, name: &str) -> Found<'t, 'a> {
        match self.stack.last_mut() {
            Some(Cursor::Struct { fields, next }) => {
                let fields: &'t [(&'a str, Node<'a>)] = fields;
                let at = match fields.get(*next) {
                    Some((n, _)) if *n == name => Some(*next),
                    _ => fields.iter().position(|(n, _)| *n == name),
                };
                match at {
                    Some(i) => {
                        *next = i + 1;
                        Found::Node(&fields[i].1)
                    }
                    None => Found::Missing,
                }
            }
            Some(Cursor::List { items, next, .. }) => {
                let i = *next;
                *next += 1;
                match *items {
                    Items::Nodes(nodes) => nodes.get(i).map_or(Found::Missing, Found::Node),
                    Items::Packed(kind, bytes) => {
                        let width = kind.width().unwrap_or(1);
                        bytes.get(i * width..(i + 1) * width).map_or(Found::Missing, |b| Found::Value(kind, b))
                    }
                }
            }
            Some(Cursor::Missing | Cursor::MissingList { .. }) | None => Found::Missing,
        }
    }

    /// One element of the list on top is done; a list with all its elements is left.
    fn element_done(&mut self) {
        while let Some(Cursor::List { remaining, .. } | Cursor::MissingList { remaining }) = self.stack.last_mut() {
            *remaining -= 1;
            if *remaining > 0 {
                return;
            }
            self.stack.pop();
        }
    }
}

/// `value` set from the file's `kind` and bytes.
fn assign(name: &str, value: Leaf<'_>, kind: Kind, b: &[u8]) -> Result<(), String> {
    let wanted = kind_of(&value);
    let mismatch = || format!("field '{name}': the file holds {}, the record asks for {}", kind.word(), wanted.word());
    macro_rules! whole {
        ($x:ident, $t:ty) => {{
            let n = kind.whole(b).ok_or_else(mismatch)?;
            *$x = <$t>::try_from(n).map_err(|_| format!("field '{name}': {n} does not fit {}", wanted.word()))?;
        }};
    }
    match value {
        Leaf::I8(x) => whole!(x, i8),
        Leaf::I16(x) => whole!(x, i16),
        Leaf::I32(x) => whole!(x, i32),
        Leaf::I64(x) => whole!(x, i64),
        Leaf::U8(x) => whole!(x, u8),
        Leaf::U16(x) => whole!(x, u16),
        Leaf::U32(x) => whole!(x, u32),
        Leaf::U64(x) => whole!(x, u64),
        Leaf::F32(x) if kind == Kind::F32 => *x = f32::from_le_bytes(b.try_into().map_err(|_| mismatch())?),
        Leaf::Bool(x) if kind == Kind::Bool => *x = b.first().is_some_and(|&v| v != 0),
        Leaf::Text(x) if kind == Kind::Text => {
            *x = String::from_utf8(b.to_vec()).map_err(|_| format!("field '{name}': text that is not UTF-8"))?
        }
        Leaf::Bytes(x) if kind == Kind::Bytes => *x = b.to_vec(),
        _ => return Err(mismatch()),
    }
    Ok(())
}

impl Visitor for Reader<'_, '_> {
    fn leaf(&mut self, name: &str, value: Leaf<'_>) {
        let result = match self.next(name) {
            Found::Node(Node::Leaf(kind, b)) => assign(name, value, *kind, b),
            Found::Value(kind, b) => assign(name, value, kind, b),
            // Bytes kept as a list of u8 (or an empty list) read whole.
            Found::Node(Node::Packed(Kind::U8, _, b)) if matches!(value, Leaf::Bytes(_)) => {
                if let Leaf::Bytes(x) = value {
                    *x = b.to_vec();
                }
                Ok(())
            }
            Found::Node(Node::List(items)) if items.is_empty() && matches!(value, Leaf::Bytes(_)) => {
                if let Leaf::Bytes(x) = value {
                    x.clear();
                }
                Ok(())
            }
            Found::Node(_) => Err(format!("field '{name}': the file holds a list or struct, the record asks for one value")),
            Found::Missing => Ok(()),
        };
        if let Err(e) = result {
            self.fail(e);
        }
        self.element_done();
    }

    fn enter(&mut self, name: &str) {
        let cursor = match self.next(name) {
            Found::Node(Node::Struct(fields)) => Cursor::Struct { fields, next: 0 },
            Found::Missing => Cursor::Missing,
            Found::Node(_) | Found::Value(..) => {
                self.fail(format!("field '{name}': the file holds no struct there"));
                Cursor::Missing
            }
        };
        self.stack.push(cursor);
    }

    fn leave(&mut self) {
        match self.stack.last() {
            Some(Cursor::Struct { .. } | Cursor::Missing) if self.stack.len() > 1 => {
                self.stack.pop();
                self.element_done();
            }
            _ => self.fail("left a struct that was not entered".to_string()),
        }
    }

    fn list(&mut self, name: &str, len: &mut usize) {
        let items = match self.next(name) {
            Found::Node(Node::List(nodes)) => Some((Items::Nodes(nodes), nodes.len())),
            Found::Node(Node::Packed(kind, count, b)) => Some((Items::Packed(*kind, b), *count)),
            Found::Node(Node::Leaf(Kind::Bytes, b)) => Some((Items::Packed(Kind::U8, b), b.len())),
            Found::Missing => None,
            Found::Node(_) | Found::Value(..) => {
                self.fail(format!("field '{name}': the file holds no list there"));
                None
            }
        };
        match items {
            Some((items, count)) => {
                *len = count;
                if count > 0 {
                    self.stack.push(Cursor::List { items, next: 0, remaining: count });
                    return;
                }
            }
            None if *len > 0 => {
                self.stack.push(Cursor::MissingList { remaining: *len });
                return;
            }
            None => {}
        }
        // An empty list is one element done of the list it is in.
        self.element_done();
    }
}

fn bad_data(error: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.into())
}

/// A record's whole file: the mark, the format's version, then its body compressed with a checksum.
pub fn encode(record: &mut dyn Named) -> io::Result<Vec<u8>> {
    let mut writer = Writer::new();
    record.visit(&mut writer);
    let body = writer.finish().map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let mut out = Vec::with_capacity(body.len() / 2 + 16);
    out.extend_from_slice(MARK);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    let mut encoder = zstd::stream::Encoder::new(out, LEVEL)?;
    encoder.include_checksum(true)?;
    encoder.write_all(&body)?;
    encoder.finish()
}

/// Reads a record's whole file (as `encode` makes it) into `record`, field by field by name.
pub fn decode_into(record: &mut dyn Named, file: &[u8]) -> io::Result<()> {
    decode_up_to(record, file, u64::MAX)
}

/// The same for a file that may be a stranger's: refused when its body unpacks to more than `most` bytes (a small file
/// can be made to unpack to more than the computer's memory), no more than that ever unpacked.
fn decode_up_to(record: &mut dyn Named, file: &[u8], most: u64) -> io::Result<()> {
    let head = MARK.len() + 4;
    if file.len() < head || &file[..MARK.len()] != MARK {
        return Err(bad_data("not a record file"));
    }
    let version = u32::from_le_bytes([file[8], file[9], file[10], file[11]]);
    if version != FORMAT_VERSION {
        return Err(bad_data(format!(
            "a record of format version {version}; this engine reads version {FORMAT_VERSION} (convert the disc again)"
        )));
    }
    let mut body = Vec::new();
    zstd::stream::Decoder::new(&file[head..])
        .and_then(|packed| packed.take(most.saturating_add(1)).read_to_end(&mut body))
        .map_err(|e| bad_data(format!("a damaged record: {e}")))?;
    if body.len() as u64 > most {
        return Err(bad_data(format!("a record that unpacks to more than {most} bytes")));
    }
    let mut parser = Parser { bytes: &body, at: 0, depth: 0 };
    let root = parser.node().map_err(|e| bad_data(format!("a damaged record: {e}")))?;
    if parser.at != body.len() {
        return Err(bad_data("a damaged record: bytes after its end"));
    }
    let Node::Struct(fields) = &root else {
        return Err(bad_data("a damaged record: its root is not a struct"));
    };
    let mut reader = Reader { stack: vec![Cursor::Struct { fields, next: 0 }], error: None };
    record.visit(&mut reader);
    if let Some(e) = reader.error {
        return Err(bad_data(e));
    }
    if reader.stack.len() != 1 {
        return Err(bad_data("the record's visit left a struct or a list unfinished"));
    }
    Ok(())
}

/// A record read from its whole file.
pub fn decode<T: Named + Default>(file: &[u8]) -> io::Result<T> {
    let mut record = T::default();
    decode_into(&mut record, file)?;
    Ok(record)
}

/// As `decode`, for a file that may be a stranger's: its body no more than `most` bytes (`decode_up_to`).
pub fn decode_within<T: Named + Default>(file: &[u8], most: u64) -> io::Result<T> {
    let mut record = T::default();
    decode_up_to(&mut record, file, most)?;
    Ok(record)
}

/// The file of the record `<kind>/<name>` under `data` (a loader's request is that `<kind>/<name>`).
pub fn file_of(data: &Path, request: &str) -> io::Result<PathBuf> {
    let path = Path::new(request);
    let plain = path.components().all(|c| matches!(c, Component::Normal(_)));
    if request.is_empty() || !plain {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("'{request}' is not a record's name")));
    }
    Ok(data.join(format!("{request}.{EXTENSION}")))
}

/// The file of the record `name` of kind `T::KIND` under `data`.
pub fn record_file<T: Record>(data: &Path, name: &str) -> io::Result<PathBuf> {
    file_of(data, &format!("{}/{name}", T::KIND))
}

/// Reads the record `name` of kind `T::KIND` from under `data`. A record not written is `NotFound`; a damaged one, one
/// of another format version or one that does not match `T` is `InvalidData`.
pub fn read_record<T: Record>(data: impl AsRef<Path>, name: &str) -> io::Result<T> {
    let path = record_file::<T>(data.as_ref(), name)?;
    let file = std::fs::read(&path)?;
    decode(&file).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
}

/// Writes the record `name` of kind `T::KIND` under `data` (its folder made if needed): written to a temporary file
/// beside it, then renamed into place.
pub fn write_record<T: Record>(data: impl AsRef<Path>, name: &str, record: &mut T) -> io::Result<()> {
    let path = record_file::<T>(data.as_ref(), name)?;
    let file = encode(record)?;
    write_into_place(&path, &file)
}

/// Writes `bytes` to `path` through a temporary file in the same folder, renamed into place.
fn write_into_place(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let folder = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder)?;
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let n = WRITES.fetch_add(1, Ordering::Relaxed);
    let temporary = folder.join(format!(".{file_name}.{}-{n}.part", std::process::id()));
    let result = std::fs::write(&temporary, bytes).and_then(|()| std::fs::rename(&temporary, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

// ---- Moments --------------------------------------------------------------------------------------------------------

/// A named value on the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Int(i64),
    Text(String),
    List(Vec<Value>),
}

impl Value {
    /// The value as a moment writes it after `name=`: a number, the text, a list's elements joined by `_`.
    pub fn moment_text(&self) -> String {
        match self {
            Value::Int(n) => n.to_string(),
            Value::Text(t) => t.clone(),
            Value::List(items) => items.iter().map(Value::moment_text).collect::<Vec<_>>().join("_"),
        }
    }

    fn json(&self, out: &mut String) {
        match self {
            Value::Int(n) => {
                let _ = write!(out, "{n}");
            }
            Value::Text(t) => json_text(out, t),
            Value::List(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    item.json(out);
                }
                out.push(']');
            }
        }
    }
}

fn json_text(out: &mut String, text: &str) {
    out.push_str(&serde_json::Value::String(text.to_string()).to_string());
}

/// One line of moments.jsonl: `{"moment": <moment>, "time": <seconds, 6 places>, "values": {<name>: <value>, ...}}`,
/// the values sorted by name (the first of a name given twice kept).
pub fn moment_line(moment: &str, time: f64, values: &[(String, Value)]) -> String {
    let mut sorted: Vec<&(String, Value)> = Vec::with_capacity(values.len());
    for value in values {
        if !sorted.iter().any(|kept| kept.0 == value.0) {
            sorted.push(value);
        }
    }
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = String::with_capacity(64 + values.len() * 24);
    out.push_str("{\"moment\": ");
    json_text(&mut out, moment);
    let _ = write!(out, ", \"time\": {time:.6}, \"values\": {{");
    for (i, (name, value)) in sorted.into_iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        json_text(&mut out, name);
        out.push_str(": ");
        value.json(&mut out);
    }
    out.push_str("}}");
    out
}

/// The moments of a run: nothing until the start value is first seen (that frame's one moment is the start's); from
/// then on, each frame, a moment for each watched name whose value differs from the frame before's, appearing included
/// (a name that goes away makes none), in the watched names' order.
#[derive(Clone, Debug)]
pub struct Moments {
    watched: Vec<String>,
    start: (String, Value),
    started: bool,
    /// The watched names' values on the frame before (None: not named).
    before: Vec<Option<Value>>,
}

impl Moments {
    /// Moments of the `watched` names, from the first frame where `start`'s name has its value.
    pub fn new(watched: &[&str], start: (&str, Value)) -> Moments {
        Moments {
            watched: watched.iter().map(|w| w.to_string()).collect(),
            start: (start.0.to_string(), start.1),
            started: false,
            before: vec![None; watched.len()],
        }
    }

    /// Whether the start has been seen.
    pub fn started(&self) -> bool {
        self.started
    }

    /// This frame's moments, each as `name=value` and its line.
    pub fn frame(&mut self, time: f64, values: &[(String, Value)]) -> Vec<(String, String)> {
        let get = |name: &str| values.iter().find(|(n, _)| n == name).map(|(_, v)| v);
        let mut moments: Vec<String> = Vec::new();
        if !self.started {
            if get(&self.start.0) != Some(&self.start.1) {
                return Vec::new();
            }
            self.started = true;
            moments.push(format!("{}={}", self.start.0, self.start.1.moment_text()));
        } else {
            for (name, before) in self.watched.iter().zip(&self.before) {
                if let Some(now) = get(name)
                    && before.as_ref() != Some(now)
                {
                    moments.push(format!("{name}={}", now.moment_text()));
                }
            }
        }
        for (name, before) in self.watched.iter().zip(self.before.iter_mut()) {
            *before = get(name).cloned();
        }
        moments.into_iter().map(|m| (m.clone(), moment_line(&m, time, values))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- Records ----

    /// A record file of the body `body`, whatever it holds.
    fn file_with(body: &[u8]) -> Vec<u8> {
        [&MARK[..], &FORMAT_VERSION.to_le_bytes(), &zstd::stream::encode_all(body, LEVEL).unwrap()].concat()
    }

    /// A small file made to unpack to very much, and one whose lists go on inward, are refused as damaged ones are; a
    /// record of the very size allowed is read.
    #[test]
    fn a_file_made_to_do_harm_is_refused() {
        let file = encode(&mut Every::default()).unwrap();
        let body = zstd::stream::decode_all(&file[MARK.len() + 4..]).unwrap().len() as u64;
        assert_eq!(decode_within::<Every>(&file, body).unwrap(), Every::default());
        assert!(decode_within::<Every>(&file, body - 1).is_err());
        let large = file_with(&vec![0; 64 << 20]);
        assert!(large.len() < 1 << 14);
        let refused = |file: &[u8]| decode_within::<Every>(file, 1 << 16).unwrap_err().to_string();
        assert!(refused(&large).contains("unpacks to more"));
        // (A struct of one field with no name, holding a list of one list of one list, and on.)
        let deep = |n: usize| [vec![TAG_STRUCT, 1, 0], [TAG_LIST, 1].repeat(n), vec![Kind::U8 as u8, 7]].concat();
        assert!(refused(&file_with(&deep(20_000))).contains("deep"));
        assert!(decode::<Every>(&file_with(&deep(100_000))).is_err());
        assert!(decode::<Every>(&file_with(&deep(DEEPEST - 1))).is_ok());
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Every {
        a: i8,
        b: i16,
        c: i32,
        d: i64,
        e: u8,
        f: u16,
        g: u32,
        h: u64,
        i: f32,
        j: bool,
        k: String,
        bytes: Vec<u8>,
    }

    impl Named for Every {
        fn visit(&mut self, v: &mut dyn Visitor) {
            self.a.visit_field("a", v);
            self.b.visit_field("b", v);
            self.c.visit_field("c", v);
            self.d.visit_field("d", v);
            self.e.visit_field("e", v);
            self.f.visit_field("f", v);
            self.g.visit_field("g", v);
            self.h.visit_field("h", v);
            self.i.visit_field("i", v);
            self.j.visit_field("j", v);
            self.k.visit_field("k", v);
            self.bytes.visit_field("bytes", v);
        }
    }

    impl Record for Every {
        const KIND: &'static str = "every";
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Point {
        x: i16,
        y: i16,
    }

    impl Named for Point {
        fn visit(&mut self, v: &mut dyn Visitor) {
            self.x.visit_field("x", v);
            self.y.visit_field("y", v);
        }
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Shape {
        name: String,
        points: Vec<Point>,
        centre: Point,
        corners: [[u32; 2]; 4],
        colour: [u8; 3],
        material: Option<u32>,
        parent: Option<Point>,
        rows: Vec<Vec<i16>>,
        names: Vec<String>,
        blobs: Vec<Vec<u8>>,
        samples: Vec<i16>,
        flags: Vec<bool>,
        every: Every,
    }

    impl Named for Shape {
        fn visit(&mut self, v: &mut dyn Visitor) {
            self.name.visit_field("name", v);
            self.points.visit_field("points", v);
            self.centre.visit_field("centre", v);
            self.corners.visit_field("corners", v);
            self.colour.visit_field("colour", v);
            self.material.visit_field("material", v);
            self.parent.visit_field("parent", v);
            self.rows.visit_field("rows", v);
            self.names.visit_field("names", v);
            self.blobs.visit_field("blobs", v);
            self.samples.visit_field("samples", v);
            self.flags.visit_field("flags", v);
            self.every.visit_field("every", v);
        }
    }

    impl Record for Shape {
        const KIND: &'static str = "shapes";
    }

    /// A fresh folder for one test, removed when dropped.
    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("engine-named-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Folder(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn every() -> Every {
        Every {
            a: -128,
            b: -30_000,
            c: i32::MIN,
            d: i64::MAX,
            e: 255,
            f: 65_535,
            g: u32::MAX,
            h: u64::MAX,
            i: -1.5e-7,
            j: true,
            k: "Harry \"quoted\" \u{e9}\n".into(),
            bytes: (0..=255).collect(),
        }
    }

    fn shape() -> Shape {
        Shape {
            name: "a shape".into(),
            points: vec![Point { x: 1, y: -2 }, Point { x: 300, y: -32_768 }],
            centre: Point { x: 7, y: 8 },
            corners: [[1, 2], [3, 70_000], [5, 6], [0, u32::MAX]],
            colour: [10, 20, 30],
            material: Some(70_000),
            parent: Some(Point { x: -1, y: -1 }),
            rows: vec![vec![1, 2, 3], vec![], vec![-4]],
            names: vec!["one".into(), String::new(), "three".into()],
            blobs: vec![vec![1, 2], vec![], vec![255]],
            samples: (-500..500).collect(),
            flags: vec![true, false, true],
            every: every(),
        }
    }

    #[test]
    fn every_kind_reads_back() {
        let dir = Folder::new("every");
        let mut written = every();
        write_record(&dir.0, "all", &mut written).unwrap();
        assert!(dir.0.join("every/all.rec").is_file());
        let back: Every = read_record(&dir.0, "all").unwrap();
        assert_eq!(back, written);
    }

    #[test]
    fn nested_structs_lists_arrays_and_options_read_back() {
        let dir = Folder::new("nested");
        let mut written = shape();
        write_record(&dir.0, "THING-1.X", &mut written).unwrap();
        let back: Shape = read_record(&dir.0, "THING-1.X").unwrap();
        assert_eq!(back, written);
        // None and empty lists read back as None and empty.
        let mut empty = Shape { material: None, parent: None, corners: [[0; 2]; 4], ..Shape::default() };
        write_record(&dir.0, "empty", &mut empty).unwrap();
        let back: Shape = read_record(&dir.0, "empty").unwrap();
        assert_eq!(back, empty);
    }

    #[test]
    fn a_record_of_any_size() {
        // No count or size is fixed: a long list, a long text and large numbers.
        let mut big = Shape {
            samples: (0..200_000).map(|n| (n % 65_536 - 32_768) as i16).collect(),
            points: (0..20_000).map(|n| Point { x: n as i16, y: -(n as i16) }).collect(),
            name: "x".repeat(100_000),
            ..shape()
        };
        let file = encode(&mut big).unwrap();
        let back: Shape = decode(&file).unwrap();
        assert_eq!(back, big);
    }

    #[test]
    fn writes_replace_the_record_and_leave_no_temporary_file() {
        let dir = Folder::new("replace");
        let mut first = every();
        write_record(&dir.0, "one", &mut first).unwrap();
        let mut second = Every { c: 5, ..Every::default() };
        write_record(&dir.0, "one", &mut second).unwrap();
        let back: Every = read_record(&dir.0, "one").unwrap();
        assert_eq!(back, second);
        let names: Vec<_> = std::fs::read_dir(dir.0.join("every")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["one.rec"]);
    }

    #[test]
    fn a_record_not_written_is_not_found() {
        let dir = Folder::new("missing");
        let error = read_record::<Every>(&dir.0, "nothing").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(file_of(&dir.0, "../up").is_err() && file_of(&dir.0, "").is_err() && file_of(&dir.0, "/root").is_err());
        assert_eq!(file_of(&dir.0, "pictures/A-B.C").unwrap(), dir.0.join("pictures/A-B.C.rec"));
    }

    #[test]
    fn another_format_version_is_an_error() {
        let mut file = encode(&mut every()).unwrap();
        assert_eq!(&file[..8], MARK);
        assert_eq!(file[8..12], FORMAT_VERSION.to_le_bytes());
        file[8..12].copy_from_slice(&(FORMAT_VERSION + 1).to_le_bytes());
        let error = decode::<Every>(&file).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("format version 2"), "{error}");
    }

    #[test]
    fn a_damaged_file_is_an_error() {
        let file = encode(&mut shape()).unwrap();
        // Every byte after the version changed in turn: never read as wrong values. (A change to the compressor's own
        // settings, such as its window size, may still give the whole record exactly; anything else is an error.)
        let mut errors = 0;
        for at in 12..file.len() {
            let mut damaged = file.clone();
            damaged[at] ^= 0x41;
            match decode::<Shape>(&damaged) {
                Ok(back) => assert_eq!(back, shape(), "byte {at} changed and read as other values"),
                Err(_) => errors += 1,
            }
        }
        assert!(errors >= file.len() - 12 - 4, "{errors} of {} changes found", file.len() - 12);
        // Cut short, not a record file at all, empty.
        assert!(decode::<Shape>(&file[..file.len() - 3]).is_err());
        assert!(decode::<Shape>(b"just some text, not a record").is_err());
        assert!(decode::<Shape>(&[]).is_err());
        // Damaged on disc: the error names the file.
        let dir = Folder::new("damaged");
        let mut written = shape();
        write_record(&dir.0, "s", &mut written).unwrap();
        let path = record_file::<Shape>(&dir.0, "s").unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        std::fs::write(&path, &bytes).unwrap();
        let error = read_record::<Shape>(&dir.0, "s").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("s.rec"), "{error}");
    }

    /// An older record (fewer fields, narrower numbers) and a newer one (more fields) read into today's.
    #[derive(Debug, Default, PartialEq)]
    struct Old {
        c: i16,
        k: String,
        gone: Vec<Point>,
    }

    impl Named for Old {
        fn visit(&mut self, v: &mut dyn Visitor) {
            self.gone.visit_field("gone", v);
            self.c.visit_field("c", v);
            self.k.visit_field("k", v);
        }
    }

    #[test]
    fn fields_found_by_name_so_a_record_can_grow() {
        let mut old = Old { c: -7, k: "kept".into(), gone: vec![Point { x: 1, y: 2 }] };
        let file = encode(&mut old).unwrap();
        // Today's record: c widened to i32, k kept, the rest missing (their values kept), `gone` skipped.
        let mut now = Every { a: 9, ..Every::default() };
        decode_into(&mut now, &file).unwrap();
        assert_eq!(now, Every { a: 9, c: -7, k: "kept".into(), ..Every::default() });
        // And back: the newer file read by the older record (c narrowed, as it fits; the new fields skipped).
        let file = encode(&mut Every { c: 1234, ..every() }).unwrap();
        let back: Old = decode(&file).unwrap();
        assert_eq!(back, Old { c: 1234, k: every().k, gone: vec![] });
    }

    #[test]
    fn a_number_that_does_not_fit_or_a_wrong_kind_is_an_error() {
        let file = encode(&mut every()).unwrap();
        let error = decode::<Old>(&file).unwrap_err();
        assert!(error.to_string().contains("field 'c'") && error.to_string().contains("does not fit"), "{error}");
        // A list where a value is asked for.
        #[derive(Debug, Default)]
        struct Wrong {
            bytes: String,
        }
        impl Named for Wrong {
            fn visit(&mut self, v: &mut dyn Visitor) {
                self.bytes.visit_field("bytes", v);
            }
        }
        let error = decode::<Wrong>(&file).unwrap_err();
        assert!(error.to_string().contains("field 'bytes'"), "{error}");
    }

    #[test]
    fn a_record_that_names_nothing_reads_any_record() {
        #[derive(Default)]
        struct Nothing;
        impl Named for Nothing {
            fn visit(&mut self, _: &mut dyn Visitor) {}
        }
        let file = encode(&mut shape()).unwrap();
        assert!(decode::<Nothing>(&file).is_ok());
    }

    /// A visit written by hand, as the game's own state does: list elements under other names, a list's elements
    /// of different kinds, a fixed list read from a longer one.
    #[derive(Debug, Default, PartialEq)]
    struct ByHand {
        pads: Vec<(u32, f32)>,
        mixed: (u8, String, i32),
        steps: [i32; 3],
    }

    impl Named for ByHand {
        fn visit(&mut self, v: &mut dyn Visitor) {
            let mut len = self.pads.len();
            v.list("pads", &mut len);
            self.pads.resize(len, (0, 0.0));
            for (held, x) in self.pads.iter_mut() {
                v.enter("pad");
                v.leaf("held", Leaf::U32(held));
                v.enter("left");
                v.leaf("x", Leaf::F32(x));
                v.leave();
                v.leave();
            }
            let mut len = 3;
            v.list("mixed", &mut len);
            v.leaf("mixed", Leaf::U8(&mut self.mixed.0));
            v.leaf("mixed", Leaf::Text(&mut self.mixed.1));
            v.leaf("mixed", Leaf::I32(&mut self.mixed.2));
            self.steps.visit_field("steps", v);
        }
    }

    #[test]
    fn a_visit_by_hand_reads_back() {
        let mut written = ByHand { pads: vec![(3, 0.5), (0, -1.0)], mixed: (7, "x".into(), -9), steps: [1, 2, 3] };
        let file = encode(&mut written).unwrap();
        assert_eq!(decode::<ByHand>(&file).unwrap(), written);
        // A list of 5 read into an array of 3: the extra dropped; a list of 2: the third kept.
        for (list, want) in [(vec![4, 5, 6, 7, 8], [4, 5, 6]), (vec![9, 10], [9, 10, 0])] {
            #[derive(Default)]
            struct Steps(Vec<i32>);
            impl Named for Steps {
                fn visit(&mut self, v: &mut dyn Visitor) {
                    self.0.visit_field("steps", v);
                }
            }
            let file = encode(&mut Steps(list)).unwrap();
            let back: ByHand = decode(&file).unwrap();
            assert_eq!(back.steps, want);
        }
    }

    #[test]
    fn an_unbalanced_visit_is_not_written() {
        struct Unbalanced(u8);
        impl Named for Unbalanced {
            fn visit(&mut self, v: &mut dyn Visitor) {
                match self.0 {
                    0 => v.enter("open"),
                    1 => v.leave(),
                    _ => {
                        let mut len = 2;
                        v.list("short", &mut len);
                        v.leaf("short", Leaf::U8(&mut 1));
                    }
                }
            }
        }
        for n in 0..3 {
            assert_eq!(encode(&mut Unbalanced(n)).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        }
    }

    #[test]
    fn numbers_of_one_kind_are_packed() {
        // 100,000 i16 samples take about their own bytes before compression, not a tag each as well.
        let mut writer = Writer::new();
        let mut samples: Vec<i16> = (0..100_000).map(|n| (n * 7919 % 65_536 - 32_768) as i16).collect();
        samples.visit_field("samples", &mut writer);
        let body = writer.finish().unwrap();
        assert!(body.len() < 200_100, "{}", body.len());
    }

    // ---- Moments ----

    fn values(state: &str, extra: &[(&str, Value)]) -> Vec<(String, Value)> {
        let mut v = vec![
            ("game_state".to_string(), Value::Text(state.into())),
            ("clock.ticks".to_string(), Value::Int(239)),
            ("sound.requests".to_string(), Value::List(vec![Value::Int(160), Value::Int(162)])),
        ];
        v.extend(extra.iter().map(|(n, x)| (n.to_string(), x.clone())));
        v
    }

    fn names(lines: Vec<(String, String)>) -> Vec<String> {
        lines.into_iter().map(|l| l.0).collect()
    }

    #[test]
    fn the_line_as_moments_jsonl_has_it() {
        let line = moment_line("game_state=konami_logo", 0.0, &values("konami_logo", &[]));
        assert_eq!(
            line,
            r#"{"moment": "game_state=konami_logo", "time": 0.000000, "values": {"clock.ticks": 239, "game_state": "konami_logo", "sound.requests": [160, 162]}}"#
        );
        let line = moment_line("m", 4.333_333_33, &[("t".into(), Value::Text("a \"b\"\\".into())), ("l".into(), Value::List(vec![]))]);
        assert_eq!(line, r#"{"moment": "m", "time": 4.333333, "values": {"l": [], "t": "a \"b\"\\"}}"#);
        let parsed: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(parsed["values"]["t"], "a \"b\"\\");
    }

    #[test]
    fn a_moments_text() {
        let controls = Value::List(vec![Value::Text("START+CROSS".into()), Value::Text("none".into())]);
        assert_eq!(controls.moment_text(), "START+CROSS_none");
        assert_eq!(Value::Int(-5).moment_text(), "-5");
        assert_eq!(Value::List(vec![]).moment_text(), "");
    }

    #[test]
    fn moments_from_the_start_by_change() {
        let mut m = Moments::new(&["game_state", "title.state", "map", "room"], ("game_state", Value::Text("konami_logo".into())));
        assert!(m.frame(0.0, &values("init", &[("title.state", Value::Int(1))])).is_empty());
        assert!(!m.started());
        // The start frame: its one moment, the other names only noted.
        let first = m.frame(0.1, &values("konami_logo", &[("title.state", Value::Int(1))]));
        assert!(m.started());
        assert_eq!(names(first.clone()), ["game_state=konami_logo"]);
        assert!(first[0].1.starts_with(r#"{"moment": "game_state=konami_logo", "time": 0.100000, "values": {"#));
        assert!(m.frame(0.2, &values("konami_logo", &[("title.state", Value::Int(1))])).is_empty());
        // Changes and names appearing, in the watched order; a name going makes no moment.
        let lines = m.frame(0.3, &values("main_load_screen", &[("room", Value::Int(3)), ("map", Value::Int(0))]));
        assert_eq!(names(lines), ["game_state=main_load_screen", "map=0", "room=3"]);
        assert!(m.frame(0.4, &values("main_load_screen", &[("map", Value::Int(0))])).is_empty());
        // A name back with its old value: it appears again, so a moment.
        let lines = m.frame(0.5, &values("main_load_screen", &[("map", Value::Int(0)), ("room", Value::Int(3))]));
        assert_eq!(names(lines), ["room=3"]);
        // The start's value again later is an ordinary change.
        let lines = m.frame(0.6, &values("konami_logo", &[("map", Value::Int(0)), ("room", Value::Int(3))]));
        assert_eq!(names(lines), ["game_state=konami_logo"]);
    }
}
