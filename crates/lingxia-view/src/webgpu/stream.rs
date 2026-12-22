//! The decoder of a device's command stream. Every word is checked against the stream's length
//! and every id against the device's table and the kinds the argument allows: a malformed stream
//! is a runtime bug that loses the device, never a panic.
use super::generated::{self, Command, DICTS, ENUMS, KINDS, OP_BITS};

/// The id an object of another device crosses as: a validation error at execution, not a
/// malformed stream.
pub const FOREIGN: u32 = u32::MAX;

/// A stream type, as the generated tables spell them.
#[derive(Debug, Clone, Copy)]
pub enum Ty {
    U32,
    I32,
    U64,
    F32,
    F64,
    Bool,
    U16c,
    Str,
    Bytes,
    Enum(usize),
    Id { kinds: u32, nullable: bool },
    AnyId,
    New(usize),
    Opt(&'static Ty),
    List(&'static Ty),
    Record(&'static Ty),
    Dict(usize),
    Union(usize, &'static Ty),
}

/// A list of words straight from the stream: offsets, ids.
pub type Words<'a> = &'a [u32];

/// A decoded dictionary, union or list: the shape exec reads descriptors through.
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    U32(u32),
    I32(i32),
    U64(u64),
    F32(f32),
    F64(f64),
    Bool(bool),
    Enum(usize, u32),
    Id(u32),
    Str(&'a str),
    Bytes(&'a [u8]),
    Opt(Option<Box<Value<'a>>>),
    List(Vec<Value<'a>>),
    Record(Vec<(&'a str, Value<'a>)>),
    /// A dictionary's members in table order.
    Dict(usize, Vec<Value<'a>>),
}

impl<'a> Value<'a> {
    /// Member `name` of a dictionary.
    pub fn member(&self, name: &str) -> Option<&Value<'a>> {
        match self {
            Value::Dict(dict, values) => DICTS[*dict]
                .1
                .iter()
                .position(|(member, _)| *member == name)
                .and_then(|index| values.get(index)),
            _ => None,
        }
    }

    pub fn to_json(&self, ty: &Ty) -> serde_json::Value {
        use serde_json::json;
        match (self, ty) {
            (Value::U32(v), _) => json!(v),
            (Value::I32(v), _) => json!(v),
            (Value::U64(v), _) => json!(v),
            (Value::F32(v), _) => json!(f64::from(*v)),
            (Value::F64(v), _) => json!(v),
            (Value::Bool(v), _) => json!(v),
            (Value::Enum(e, v), _) => json!(ENUMS[*e][*v as usize]),
            (Value::Id(v), _) => json!(v),
            (Value::Str(v), _) => json!(v),
            (Value::Bytes(v), _) => json!(v),
            (Value::Opt(None), _) => serde_json::Value::Null,
            (Value::Opt(Some(v)), Ty::Opt(inner)) => v.to_json(inner),
            (Value::List(items), Ty::List(inner)) => {
                serde_json::Value::Array(items.iter().map(|item| item.to_json(inner)).collect())
            }
            (Value::Record(items), Ty::Record(inner)) => serde_json::Value::Array(
                items
                    .iter()
                    .map(|(key, item)| json!([key, item.to_json(inner)]))
                    .collect(),
            ),
            (Value::Dict(dict, values), _) => {
                let mut map = serde_json::Map::new();
                for ((name, member), value) in DICTS[*dict].1.iter().zip(values) {
                    map.insert((*name).to_owned(), value.to_json(member));
                }
                serde_json::Value::Object(map)
            }
            (value, Ty::Union(_, wire)) => value.to_json(wire),
            (value, ty) => json!(format!("{value:?} as {ty:?}")),
        }
    }
}

/// A typed command field as the round-trip test compares it.
pub trait Field {
    fn json(&self, ty: &Ty) -> serde_json::Value;
}

impl Field for u32 {
    fn json(&self, ty: &Ty) -> serde_json::Value {
        match ty {
            Ty::Enum(e) => serde_json::json!(ENUMS[*e][*self as usize]),
            _ => serde_json::json!(self),
        }
    }
}

macro_rules! plain_field {
    ($($t:ty),*) => {$(
        impl Field for $t {
            fn json(&self, _: &Ty) -> serde_json::Value {
                serde_json::json!(self)
            }
        }
    )*};
}
plain_field!(i32, u64, f64, bool, &str, &[u8], &[u32]);

impl Field for f32 {
    fn json(&self, _: &Ty) -> serde_json::Value {
        serde_json::json!(f64::from(*self))
    }
}

impl<T: Field> Field for Option<T> {
    fn json(&self, ty: &Ty) -> serde_json::Value {
        match (self, ty) {
            (Some(value), Ty::Opt(inner)) => value.json(inner),
            (Some(value), ty) => value.json(ty),
            (None, _) => serde_json::Value::Null,
        }
    }
}

impl Field for Value<'_> {
    fn json(&self, ty: &Ty) -> serde_json::Value {
        self.to_json(ty)
    }
}

pub fn json_field<T: Field + ?Sized>(ty: &Ty, value: &T) -> serde_json::Value {
    value.json(ty)
}

/// The device's id table as the decoder sees it: each live id and its kind.
pub trait Ids {
    fn kind(&self, id: u32) -> Option<u8>;
    /// Registers `id` as `kind`; false when it is 0, the foreign id or already live.
    fn create(&mut self, id: u32, kind: u8) -> bool;
    /// Frees `id`; false when it is not live.
    fn remove(&mut self, id: u32) -> bool;
}

/// Kinds only: what the decoder checks ids against.
#[derive(Default, Debug)]
pub struct KindTable {
    kinds: Vec<u8>,
    live: usize,
}

const FREE: u8 = u8::MAX;

impl KindTable {
    pub fn live(&self) -> usize {
        self.live
    }
}

impl Ids for KindTable {
    fn kind(&self, id: u32) -> Option<u8> {
        self.kinds
            .get(id as usize)
            .copied()
            .filter(|kind| *kind != FREE)
    }

    fn create(&mut self, id: u32, kind: u8) -> bool {
        // Ids are dense from 1; one past what is reasonable for a page is a broken stream.
        if id == 0 || id == FOREIGN || id > 1 << 24 {
            return false;
        }
        let index = id as usize;
        if index >= self.kinds.len() {
            self.kinds.resize(index + 1, FREE);
        }
        if self.kinds[index] != FREE {
            return false;
        }
        self.kinds[index] = kind;
        self.live += 1;
        true
    }

    fn remove(&mut self, id: u32) -> bool {
        match self.kinds.get_mut(id as usize) {
            Some(kind) if *kind != FREE => {
                *kind = FREE;
                self.live -= 1;
                true
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamError(pub String);

impl StreamError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for StreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Reads one command's arguments within its own words.
pub struct Reader<'a> {
    words: &'a [u32],
    arena: &'a [u8],
    at: usize,
}

/// Lists past this many items are a broken stream, whatever the words left.
const MAX_LIST: usize = 1 << 20;
/// Nesting past this depth is a broken stream: no descriptor nests that deep.
const MAX_DEPTH: u32 = 16;

impl<'a> Reader<'a> {
    fn word(&mut self) -> Result<u32, StreamError> {
        let word = *self
            .words
            .get(self.at)
            .ok_or_else(|| StreamError::new("a command ran past its words"))?;
        self.at += 1;
        Ok(word)
    }

    pub fn u32(&mut self) -> Result<u32, StreamError> {
        self.word()
    }

    pub fn i32(&mut self) -> Result<i32, StreamError> {
        Ok(self.word()? as i32)
    }

    pub fn u64(&mut self) -> Result<u64, StreamError> {
        let low = self.word()? as u64;
        let high = self.word()? as u64;
        Ok(low | high << 32)
    }

    pub fn f32(&mut self) -> Result<f32, StreamError> {
        Ok(f32::from_bits(self.word()?))
    }

    pub fn f64(&mut self) -> Result<f64, StreamError> {
        let low = self.word()? as u64;
        let high = self.word()? as u64;
        Ok(f64::from_bits(low | high << 32))
    }

    pub fn bool(&mut self) -> Result<bool, StreamError> {
        match self.word()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(StreamError::new(format!("{other} is not a boolean"))),
        }
    }

    pub fn enumeration(&mut self, e: usize) -> Result<u32, StreamError> {
        let value = self.word()?;
        if value as usize >= ENUMS[e].len() {
            return Err(StreamError::new(format!(
                "{value} is past enum {}",
                generated::ENUM_NAMES[e]
            )));
        }
        Ok(value)
    }

    pub fn bytes(&mut self) -> Result<&'a [u8], StreamError> {
        let offset = self.word()? as usize;
        let length = self.word()? as usize;
        let arena = self.arena;
        offset
            .checked_add(length)
            .and_then(|end| arena.get(offset..end))
            .ok_or_else(|| StreamError::new("a span runs past the arena"))
    }

    pub fn str(&mut self) -> Result<&'a str, StreamError> {
        std::str::from_utf8(self.bytes()?).map_err(|_| StreamError::new("a string is not UTF-8"))
    }

    pub fn id(&mut self, kinds: u32, nullable: bool, ids: &dyn Ids) -> Result<u32, StreamError> {
        let id = self.word()?;
        if id == FOREIGN || (id == 0 && nullable) {
            return Ok(id);
        }
        match ids.kind(id) {
            Some(kind) if kinds & (1 << kind) != 0 => Ok(id),
            Some(kind) => Err(StreamError::new(format!(
                "id {id} is a {}, not a {}",
                KINDS[kind as usize],
                kind_names(kinds)
            ))),
            None => Err(StreamError::new(format!("id {id} is not live"))),
        }
    }

    pub fn any_id(&mut self, ids: &mut dyn Ids) -> Result<u32, StreamError> {
        let id = self.word()?;
        if !ids.remove(id) {
            return Err(StreamError::new(format!("dropped id {id} is not live")));
        }
        Ok(id)
    }

    pub fn new_id(&mut self, kind: usize, ids: &mut dyn Ids) -> Result<u32, StreamError> {
        let id = self.word()?;
        if !ids.create(id, kind as u8) {
            return Err(StreamError::new(format!(
                "new {} id {id} is in use or out of range",
                KINDS[kind]
            )));
        }
        Ok(id)
    }

    fn count(&mut self) -> Result<usize, StreamError> {
        let count = self.word()? as usize;
        // Every item takes at least a word, so a count past the words left is a lie.
        if count > MAX_LIST || count > self.words.len() - self.at {
            return Err(StreamError::new(format!(
                "a list of {count} runs past its command"
            )));
        }
        Ok(count)
    }

    pub fn words(&mut self) -> Result<Words<'a>, StreamError> {
        let count = self.count()?;
        let words = &self.words[self.at..self.at + count];
        self.at += count;
        Ok(words)
    }

    pub fn ids(
        &mut self,
        kinds: u32,
        nullable: bool,
        ids: &dyn Ids,
    ) -> Result<Words<'a>, StreamError> {
        let count = self.count()?;
        let from = self.at;
        for _ in 0..count {
            self.id(kinds, nullable, ids)?;
        }
        Ok(&self.words[from..from + count])
    }

    pub fn value(&mut self, ty: &Ty, ids: &mut dyn Ids) -> Result<Value<'a>, StreamError> {
        self.value_at(ty, ids, 0)
    }

    fn value_at(
        &mut self,
        ty: &Ty,
        ids: &mut dyn Ids,
        depth: u32,
    ) -> Result<Value<'a>, StreamError> {
        if depth > MAX_DEPTH {
            return Err(StreamError::new("a value nests too deep"));
        }
        Ok(match ty {
            Ty::U32 | Ty::U16c => Value::U32(self.u32()?),
            Ty::I32 => Value::I32(self.i32()?),
            Ty::U64 => Value::U64(self.u64()?),
            Ty::F32 => Value::F32(self.f32()?),
            Ty::F64 => Value::F64(self.f64()?),
            Ty::Bool => Value::Bool(self.bool()?),
            Ty::Str => Value::Str(self.str()?),
            Ty::Bytes => Value::Bytes(self.bytes()?),
            Ty::Enum(e) => Value::Enum(*e, self.enumeration(*e)?),
            Ty::Id { kinds, nullable } => Value::Id(self.id(*kinds, *nullable, ids)?),
            Ty::AnyId => Value::Id(self.any_id(ids)?),
            Ty::New(kind) => Value::Id(self.new_id(*kind, ids)?),
            Ty::Opt(inner) => Value::Opt(if self.bool()? {
                Some(Box::new(self.value_at(inner, ids, depth + 1)?))
            } else {
                None
            }),
            Ty::List(inner) => {
                let count = self.count()?;
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    items.push(self.value_at(inner, ids, depth + 1)?);
                }
                Value::List(items)
            }
            Ty::Record(inner) => {
                let count = self.count()?;
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    let key = self.str()?;
                    items.push((key, self.value_at(inner, ids, depth + 1)?));
                }
                Value::Record(items)
            }
            Ty::Dict(dict) => {
                let members = DICTS[*dict].1;
                let mut values = Vec::with_capacity(members.len());
                for (_, member) in members {
                    values.push(self.value_at(member, ids, depth + 1)?);
                }
                Value::Dict(*dict, values)
            }
            Ty::Union(_, wire) => self.value_at(wire, ids, depth + 1)?,
        })
    }
}

fn kind_names(kinds: u32) -> String {
    KINDS
        .iter()
        .enumerate()
        .filter(|(index, _)| kinds & (1 << index) != 0)
        .map(|(_, name)| *name)
        .collect::<Vec<_>>()
        .join(" or ")
}

/// Walks a stream command by command.
pub struct Commands<'a> {
    words: &'a [u32],
    arena: &'a [u8],
    at: usize,
}

impl<'a> Commands<'a> {
    pub fn new(words: &'a [u32], arena: &'a [u8]) -> Self {
        Self {
            words,
            arena,
            at: 0,
        }
    }

    /// The next command, `None` at the stream's end. After an error the stream is not read on.
    pub fn next(&mut self, ids: &mut dyn Ids) -> Option<Result<Command<'a>, StreamError>> {
        let header = *self.words.get(self.at)?;
        let code = header & ((1 << OP_BITS) - 1);
        let length = (header >> OP_BITS) as usize;
        let at = self.at;
        let Some(words) = (length > 0)
            .then(|| self.words.get(at..at + length))
            .flatten()
        else {
            self.at = self.words.len();
            return Some(Err(StreamError::new(format!(
                "command {code} at word {at} claims {length} words past the stream"
            ))));
        };
        self.at += length;
        let mut reader = Reader {
            words,
            arena: self.arena,
            at: 1,
        };
        let command = generated::decode_args(code, &mut reader, ids).and_then(|command| {
            if reader.at == words.len() {
                Ok(command)
            } else {
                Err(StreamError::new(format!(
                    "command {code} left {} words unread",
                    words.len() - reader.at
                )))
            }
        });
        if command.is_err() {
            self.at = self.words.len();
        }
        Some(command)
    }
}

/// Frees the ids a command consumes: an ended pass, a finished encoder, submitted command
/// buffers. JS reuses them from the next command on.
pub fn release_consumed(command: &Command<'_>, ids: &mut dyn Ids) {
    match command {
        Command::End { pass } => {
            ids.remove(*pass);
        }
        Command::Finish { encoder, .. } | Command::FinishBundle { encoder, .. } => {
            ids.remove(*encoder);
        }
        Command::Submit { buffers } => {
            for id in buffers.iter() {
                ids.remove(*id);
            }
        }
        _ => {}
    }
}

/// Decodes a whole stream against `ids`, dropping every command: the bench's decode-only mode
/// and the fuzz target. How many commands it read.
pub fn decode_all(words: &[u32], arena: &[u8], ids: &mut dyn Ids) -> Result<usize, StreamError> {
    let mut commands = Commands::new(words, arena);
    let mut count = 0;
    while let Some(command) = commands.next(ids) {
        release_consumed(&command?, ids);
        count += 1;
    }
    Ok(count)
}

/// The stream's words from the bytes JS sent: in place when aligned, which an `ArrayBuffer`'s
/// start always is; copied otherwise.
pub fn words_of(bytes: &[u8]) -> std::borrow::Cow<'_, [u32]> {
    let usable = bytes.len() / 4 * 4;
    // SAFETY: u32 has no invalid bit patterns; `align_to` splits off any misaligned head.
    let (head, words, _) = unsafe { bytes[..usable].align_to::<u32>() };
    if head.is_empty() && cfg!(target_endian = "little") {
        std::borrow::Cow::Borrowed(words)
    } else {
        std::borrow::Cow::Owned(
            bytes[..usable]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(op: &str, length: u32) -> u32 {
        let code = generated::OPS
            .iter()
            .position(|(name, _)| *name == op)
            .unwrap() as u32
            + 1;
        code | length << OP_BITS
    }

    #[test]
    fn a_draw_decodes_and_checks_its_pass_id() {
        let mut ids = KindTable::default();
        ids.create(1, 11);
        let words = [header("draw", 6), 1, 3, 1, 0, 0];
        assert_eq!(decode_all(&words, &[], &mut ids), Ok(1));
        let words = [header("draw", 6), 2, 3, 1, 0, 0];
        assert!(decode_all(&words, &[], &mut ids).is_err(), "a dead id");
        ids.create(2, 0);
        let error = decode_all(&words, &[], &mut ids).unwrap_err();
        assert!(error.0.contains("is a buffer"), "{error}");
    }

    #[test]
    fn malformed_streams_are_errors_not_panics() {
        let mut ids = KindTable::default();
        for words in [
            vec![header("draw", 0)],
            vec![header("draw", 9), 1],
            vec![1023 | 1 << OP_BITS],
            vec![header("submit", 3), u32::MAX, 0],
            vec![header("writeBuffer", 6), 0, 0, 0, 0, 99],
            vec![header("pushErrorScope", 2), 3],
            vec![header("draw", 7), 0, 0, 0, 0, 0, 0],
        ] {
            assert!(decode_all(&words, &[1, 2], &mut ids).is_err(), "{words:?}");
        }
    }

    /// Numbers compare by value: JSON from JS writes `0` where Rust writes `0.0`.
    fn same(a: &serde_json::Value, b: &serde_json::Value) -> bool {
        use serde_json::Value as J;
        match (a, b) {
            (J::Number(a), J::Number(b)) => a.as_f64() == b.as_f64(),
            (J::Array(a), J::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
            }
            (J::Object(a), J::Object(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .all(|(key, a)| b.get(key).is_some_and(|b| same(a, b)))
            }
            (a, b) => a == b,
        }
    }

    /// Every op, encoded by the runtime's own encoder in the View engine, decodes here to what the
    /// case says native must see.
    #[test]
    fn every_op_round_trips_from_the_js_encoder() {
        use rong::JSEngine as _;
        let runtime = crate::engine::RongJS::runtime();
        let context = runtime.context();
        context
            .eval::<()>(rong::Source::from_bytes(include_str!("cases.js")))
            .unwrap();
        let cases: String = context
            .eval(rong::Source::from_bytes("__webgpuCases()"))
            .unwrap();
        let cases: Vec<serde_json::Value> = serde_json::from_str(&cases).unwrap();
        let mut seen = std::collections::HashSet::new();
        for case in &cases {
            let words: Vec<u32> = serde_json::from_value(case["words"].clone()).unwrap();
            let arena: Vec<u8> = serde_json::from_value(case["arena"].clone()).unwrap();
            let mut ids = KindTable::default();
            for (id, kind) in case["ids"].as_object().unwrap() {
                assert!(ids.create(id.parse().unwrap(), kind.as_u64().unwrap() as u8));
            }
            let mut commands = Commands::new(&words, &arena);
            let decoded = commands
                .next(&mut ids)
                .expect("one command")
                .unwrap_or_else(|error| panic!("{} {}: {error}", case["op"], case["variant"]));
            assert!(commands.next(&mut ids).is_none(), "{}", case["op"]);
            let json = decoded.to_json();
            assert!(
                same(&json, &case["expect"]),
                "{} {}:\n  decoded {json}\n  expected {}",
                case["op"],
                case["variant"],
                case["expect"]
            );
            seen.insert(case["op"].as_str().unwrap().to_owned());
        }
        assert_eq!(seen.len(), generated::OPS.len(), "a case per op");
    }

    #[test]
    fn new_and_dropped_ids_keep_the_table() {
        let mut ids = KindTable::default();
        let words = [header("createCommandEncoder", 4), 5, 0, 0];
        assert_eq!(decode_all(&words, &[], &mut ids), Ok(1));
        assert_eq!(ids.kind(5), Some(10));
        assert!(decode_all(&words, &[], &mut ids).is_err(), "id 5 is in use");
        let drop = [header("drop", 2), 5];
        assert_eq!(decode_all(&drop, &[], &mut ids), Ok(1));
        assert_eq!(ids.live(), 0);
        assert!(decode_all(&drop, &[], &mut ids).is_err(), "dropped twice");
    }
}
