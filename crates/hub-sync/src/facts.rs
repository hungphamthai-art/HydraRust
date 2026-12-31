//! What a save says, as names and values, so that a rule can ask for them:
//! JSON, XML, INI, SQLite and Unreal's own saves, also packed ones. A save
//! is only read. What can't be read gives nothing, never a guess.

use std::io::Read;
use std::path::Path;

use serde_json::Value;

/// Bigger ones are worlds, not records.
pub const MOST: u64 = 48 << 20;
const MOST_FACTS: usize = 300_000;
const DEEPEST: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub enum Fact {
    Yes(bool),
    Number(f64),
    Text(String),
}

impl Fact {
    pub fn number(&self) -> Option<f64> {
        match self {
            Fact::Yes(yes) => Some(f64::from(u8::from(*yes))),
            Fact::Number(n) => Some(*n),
            Fact::Text(text) => text.trim().parse().ok(),
        }
    }

    /// Done, had, beaten: whatever isn't no, nothing or empty.
    pub fn holds(&self) -> bool {
        match self {
            Fact::Text(text) => !matches!(
                text.trim().to_lowercase().as_str(),
                "" | "0" | "false" | "no" | "none" | "null"
            ),
            other => other.number().is_some_and(|n| n != 0.),
        }
    }

    pub fn is(&self, value: &Value) -> bool {
        match value {
            Value::Bool(yes) => self.holds() == *yes,
            Value::Number(n) => {
                let (own, asked) = (self.number(), n.as_f64());
                own.zip(asked).is_some_and(|(a, b)| (a - b).abs() < 1e-6)
            }
            Value::String(text) => match self {
                Fact::Text(own) => own.eq_ignore_ascii_case(text),
                Fact::Yes(yes) => text.eq_ignore_ascii_case(if *yes { "true" } else { "false" }),
                Fact::Number(n) => text.trim().parse::<f64>().is_ok_and(|t| t == *n),
            },
            _ => false,
        }
    }

    pub fn json(&self) -> Value {
        match self {
            Fact::Yes(yes) => (*yes).into(),
            Fact::Number(n) => (*n).into(),
            Fact::Text(text) => text.chars().take(120).collect::<String>().into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// `json`, `xml`, `ini`, `sqlite`, `unreal`.
    pub kind: &'static str,
    /// Names go from the outside in: `player/level`, `quests/3/done`.
    pub all: Vec<(String, Fact)>,
}

impl Facts {
    fn add(&mut self, path: &str, fact: Fact) {
        if self.all.len() < MOST_FACTS {
            self.all.push((path.to_string(), fact));
        }
    }

    /// Those whose name fits: `*` is one part of it, `**` any number.
    pub fn like<'a>(&'a self, pattern: &str) -> impl Iterator<Item = &'a (String, Fact)> {
        let parts: Vec<String> = pattern.split('/').map(str::to_lowercase).collect();
        self.all.iter().filter(move |(path, _)| {
            let path = path.to_lowercase();
            fits(&parts, &path.split('/').collect::<Vec<_>>())
        })
    }
}

fn fits(pattern: &[String], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((one, rest)) if one == "**" => (0..=path.len()).any(|at| fits(rest, &path[at..])),
        Some((one, rest)) => path
            .split_first()
            .is_some_and(|(name, after)| word_fits(one, name) && fits(rest, after)),
    }
}

/// `quest_*` for `quest_12`.
pub fn word_fits(pattern: &str, word: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = word.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

fn join(path: &str, name: &str) -> String {
    let name = name.replace('/', "_");
    if path.is_empty() {
        name
    } else {
        format!("{path}/{name}")
    }
}

/// What a file says. `unpack`: what to do to its bytes first, for games that
/// hide them: `skip:16`, `xor:key`, `base64`, `gzip`, `zlib`.
pub fn read(file: &Path, unpack: &[String]) -> Option<Facts> {
    if std::fs::metadata(file).ok()?.len() > MOST {
        return None;
    }
    let bytes = std::fs::read(file).ok()?;
    if bytes.starts_with(b"SQLite format 3\0") {
        return sqlite(file);
    }
    of(&open(bytes, unpack)?)
}

/// The bytes as the game means them.
pub fn open(mut bytes: Vec<u8>, unpack: &[String]) -> Option<Vec<u8>> {
    for step in unpack {
        let (what, how) = step.split_once(':').unwrap_or((step, ""));
        bytes = match what {
            "skip" => bytes.get(how.parse::<usize>().ok()?..)?.to_vec(),
            "xor" if !how.is_empty() => bytes
                .iter()
                .zip(how.bytes().cycle())
                .map(|(a, b)| a ^ b)
                .collect(),
            "base64" => base64(&bytes)?,
            "gzip" => unzip(flate2::read::MultiGzDecoder::new(&bytes[..]))?,
            "zlib" => unzip(flate2::read::ZlibDecoder::new(&bytes[..]))?,
            _ => return None,
        };
    }
    // the common wrappings need no word
    for _ in 0..3 {
        let next = if bytes.starts_with(&[0x1f, 0x8b]) {
            unzip(flate2::read::MultiGzDecoder::new(&bytes[..]))
        } else if bytes.len() > 2
            && bytes[0] == 0x78
            && (u16::from(bytes[0]) * 256 + u16::from(bytes[1])).is_multiple_of(31)
        {
            unzip(flate2::read::ZlibDecoder::new(&bytes[..]))
        } else if bytes.len() > 40 && unpack.is_empty() {
            base64(&bytes).filter(|b| {
                b.starts_with(b"{") || b.starts_with(b"<") || b.starts_with(&[0x1f, 0x8b])
            })
        } else {
            None
        };
        match next {
            Some(next) => bytes = next,
            None => break,
        }
    }
    Some(bytes)
}

fn unzip(from: impl Read) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    from.take(MOST * 2).read_to_end(&mut out).ok()?;
    (!out.is_empty()).then_some(out)
}

fn base64(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    for byte in bytes {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\r' | b'\n' | 0 => continue,
            _ => return None,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub fn of(bytes: &[u8]) -> Option<Facts> {
    if bytes.starts_with(b"GVAS") {
        return unreal::read(bytes);
    }
    let text = text_of(bytes)?;
    let start = text.trim_start();
    let facts = if start.starts_with(['{', '[']) {
        // `[Story]` of an INI begins like a list
        json(start).or_else(|| ini(start))?
    } else if start.starts_with('<') {
        xml(start)?
    } else {
        ini(start)?
    };
    (!facts.all.is_empty()).then_some(facts)
}

fn text_of(bytes: &[u8]) -> Option<String> {
    let wide = |bytes: &[u8], from: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|p| from(*p)).collect();
        String::from_utf16(&units).ok()
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => Some(String::from_utf8_lossy(rest).into_owned()),
        _ => {
            let head = &bytes[..bytes.len().min(4096)];
            // a file of numbers, not of words
            let odd = head
                .iter()
                .filter(|b| **b < 9 || (14..32).contains(*b))
                .count();
            (odd == 0 && !head.is_empty()).then(|| String::from_utf8_lossy(bytes).into_owned())
        }
    }
}

fn json(text: &str) -> Option<Facts> {
    fn walk(value: &Value, path: &str, depth: usize, out: &mut Facts) {
        if depth > DEEPEST {
            return;
        }
        match value {
            Value::Object(map) => {
                for (name, value) in map {
                    walk(value, &join(path, name), depth + 1, out);
                }
            }
            Value::Array(list) => {
                for (at, value) in list.iter().enumerate() {
                    walk(value, &join(path, &at.to_string()), depth + 1, out);
                }
            }
            Value::Bool(yes) => out.add(path, Fact::Yes(*yes)),
            Value::Number(n) => out.add(path, Fact::Number(n.as_f64().unwrap_or(0.))),
            // a save within the save
            Value::String(text) if text.starts_with(['{', '[']) && text.len() > 2 => {
                match serde_json::from_str::<Value>(text) {
                    Ok(inside) => walk(&inside, path, depth + 1, out),
                    Err(_) => out.add(path, Fact::Text(text.clone())),
                }
            }
            Value::String(text) => out.add(path, Fact::Text(text.clone())),
            Value::Null => {}
        }
    }
    // some games write more after it
    let first = serde_json::Deserializer::from_str(text)
        .into_iter::<Value>()
        .next()?
        .ok()?;
    let mut out = Facts {
        kind: "json",
        ..Facts::default()
    };
    walk(&first, "", 0, &mut out);
    Some(out)
}

fn xml(text: &str) -> Option<Facts> {
    use quick_xml::events::Event;
    let mut out = Facts {
        kind: "xml",
        ..Facts::default()
    };
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().check_end_names = false;
    let mut path: Vec<String> = Vec::new();
    let mut said = String::new();
    let mut inside = false;
    let attributes = |tag: &quick_xml::events::BytesStart, at: &str, out: &mut Facts| {
        for one in tag.attributes().flatten() {
            let name = String::from_utf8_lossy(one.key.as_ref()).into_owned();
            let value = String::from_utf8_lossy(&one.value).into_owned();
            out.add(&join(at, &format!("@{name}")), plain(&value));
        }
    };
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag)) => {
                path.push(String::from_utf8_lossy(tag.name().as_ref()).into_owned());
                if path.len() > DEEPEST {
                    return None;
                }
                attributes(&tag, &path.join("/"), &mut out);
                said.clear();
                inside = true;
            }
            Ok(Event::Empty(tag)) => {
                let name = String::from_utf8_lossy(tag.name().as_ref()).into_owned();
                attributes(&tag, &join(&path.join("/"), &name), &mut out);
            }
            Ok(Event::Text(text)) => {
                said.push_str(&String::from_utf8_lossy(text.as_ref()));
            }
            Ok(Event::CData(text)) => {
                said.push_str(&String::from_utf8_lossy(text.as_ref()));
            }
            Ok(Event::End(_)) => {
                if inside && !said.trim().is_empty() {
                    out.add(&path.join("/"), plain(said.trim()));
                }
                inside = false;
                path.pop();
            }
            Ok(Event::Eof) => break,
            Err(_) => return None,
            _ => {}
        }
    }
    Some(out)
}

fn plain(text: &str) -> Fact {
    match text {
        "true" | "True" | "TRUE" => Fact::Yes(true),
        "false" | "False" | "FALSE" => Fact::Yes(false),
        _ => text
            .parse::<f64>()
            .map_or_else(|_| Fact::Text(text.to_string()), Fact::Number),
    }
}

fn ini(text: &str) -> Option<Facts> {
    let mut out = Facts {
        kind: "ini",
        ..Facts::default()
    };
    let mut section = String::new();
    let mut other = 0;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with([';', '#']) {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_string();
        } else if let Some((name, value)) = line.split_once('=')
            && !name.trim().is_empty()
            && name.len() < 200
        {
            out.add(
                &join(&section, name.trim()),
                plain(value.trim().trim_matches('"')),
            );
        } else {
            other += 1;
        }
    }
    // a text with an equals sign somewhere isn't one
    (out.all.len() > other).then_some(out)
}

/// Every table: `table/row/column`. The file is only opened to read.
fn sqlite(file: &Path) -> Option<Facts> {
    use rusqlite::types::ValueRef;
    use rusqlite::{Connection, OpenFlags};
    // a copy: the game's own is never locked
    let dir = std::env::temp_dir().join(format!("gamehub-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).ok()?;
    let copy = dir.join("save.db");
    let read = || -> Option<Facts> {
        std::fs::copy(file, &copy).ok()?;
        let base = Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
        let mut names = base
            .prepare("SELECT name FROM sqlite_master WHERE type='table'")
            .ok()?;
        let tables: Vec<String> = names
            .query_map([], |row| row.get(0))
            .ok()?
            .flatten()
            .collect();
        let mut out = Facts {
            kind: "sqlite",
            ..Facts::default()
        };
        for table in tables {
            let ask = format!(
                "SELECT * FROM \"{}\" LIMIT 5000",
                table.replace('"', "\"\"")
            );
            let Ok(mut all) = base.prepare(&ask) else {
                continue;
            };
            let columns: Vec<String> = all.column_names().into_iter().map(str::to_string).collect();
            let Ok(mut rows) = all.query([]) else {
                continue;
            };
            let mut at = 0;
            while let Ok(Some(row)) = rows.next() {
                for (i, column) in columns.iter().enumerate() {
                    let fact = match row.get_ref(i) {
                        Ok(ValueRef::Integer(n)) => Fact::Number(n as f64),
                        Ok(ValueRef::Real(n)) => Fact::Number(n),
                        Ok(ValueRef::Text(t)) => Fact::Text(String::from_utf8_lossy(t).into()),
                        _ => continue,
                    };
                    out.add(&join(&join(&table, &at.to_string()), column), fact);
                }
                at += 1;
            }
        }
        Some(out)
    };
    let out = read();
    let _ = std::fs::remove_dir_all(&dir);
    out
}

/// Unreal's `GVAS`, with the tags of version 4 and of 5.4 and later.
mod unreal {
    use super::{DEEPEST, Fact, Facts, join};

    struct Bytes<'a> {
        all: &'a [u8],
        at: usize,
        /// Tags since Unreal 5.4 name the whole type.
        new: bool,
    }

    /// `ArrayProperty` of `StructProperty` of `Vector`.
    #[derive(Clone, Debug, Default)]
    struct Kind {
        name: String,
        of: Vec<Kind>,
    }

    impl Kind {
        fn plain(name: String) -> Kind {
            Kind {
                name,
                of: Vec::new(),
            }
        }
        fn part(&self, at: usize) -> Kind {
            self.of.get(at).cloned().unwrap_or_default()
        }
    }

    impl<'a> Bytes<'a> {
        fn take(&mut self, count: usize) -> Option<&'a [u8]> {
            let end = self.at.checked_add(count)?;
            let out = self.all.get(self.at..end)?;
            self.at = end;
            Some(out)
        }
        fn u8(&mut self) -> Option<u8> {
            Some(self.take(1)?[0])
        }
        fn u16(&mut self) -> Option<u16> {
            Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
        }
        fn i32(&mut self) -> Option<i32> {
            Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
        }
        fn count(&mut self) -> Option<usize> {
            usize::try_from(self.i32()?).ok()
        }
        fn text(&mut self) -> Option<String> {
            let length = self.i32()?;
            if length == 0 {
                return Some(String::new());
            }
            if length < 0 {
                let units = self.take(usize::try_from(length.checked_neg()?).ok()? * 2)?;
                let units: Vec<u16> = units
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| u16::from_le_bytes(*p))
                    .take_while(|u| *u != 0)
                    .collect();
                return String::from_utf16(&units).ok();
            }
            let bytes = self.take(length as usize)?;
            let (last, text) = bytes.split_last()?;
            (*last == 0).then(|| String::from_utf8_lossy(text).into_owned())
        }
        fn kind(&mut self, depth: usize) -> Option<Kind> {
            let name = self.text()?;
            let count = self.count()?;
            if count > 8 || depth > 8 {
                return None;
            }
            let of = (0..count)
                .map(|_| self.kind(depth + 1))
                .collect::<Option<_>>()?;
            Some(Kind { name, of })
        }
    }

    struct Tag {
        name: String,
        kind: Kind,
        size: usize,
        yes: bool,
    }

    /// `None`: not one. `Some(None)`: the last one was before it.
    fn tag(read: &mut Bytes) -> Option<Option<Tag>> {
        let name = read.text()?;
        if name == "None" {
            return Some(None);
        }
        if name.is_empty() || name.len() > 512 {
            return None;
        }
        if read.new {
            let kind = read.kind(0)?;
            let size = read.count()?;
            let flags = read.u8()?;
            if flags & 1 != 0 {
                read.i32()?;
            }
            if flags & 2 != 0 {
                read.take(16)?;
            }
            if flags & 4 != 0 && read.u8()? & 2 != 0 {
                read.take(2)?;
            }
            return Some(Some(Tag {
                name,
                kind,
                size,
                yes: flags & 16 != 0,
            }));
        }
        let mut kind = Kind::plain(read.text()?);
        if !kind.name.ends_with("Property") {
            return None;
        }
        let size = read.count()?;
        read.i32()?;
        let mut yes = false;
        match kind.name.as_str() {
            "StructProperty" => {
                kind.of.push(Kind::plain(read.text()?));
                read.take(16)?;
            }
            "BoolProperty" => yes = read.u8()? != 0,
            "ByteProperty" | "EnumProperty" | "ArrayProperty" | "SetProperty" => {
                kind.of.push(Kind::plain(read.text()?));
            }
            "MapProperty" => {
                kind.of.push(Kind::plain(read.text()?));
                kind.of.push(Kind::plain(read.text()?));
            }
            _ => {}
        }
        if read.u8()? != 0 {
            read.take(16)?;
        }
        Some(Some(Tag {
            name,
            kind,
            size,
            yes,
        }))
    }

    fn properties(read: &mut Bytes, path: &str, depth: usize, out: &mut Facts) -> Option<()> {
        if depth > DEEPEST {
            return None;
        }
        while let Some(tag) = tag(read)? {
            let end = read.at.checked_add(tag.size)?;
            if end > read.all.len() {
                return None;
            }
            let path = join(path, &tag.name);
            if tag.kind.name == "BoolProperty" {
                out.add(&path, Fact::Yes(tag.yes));
            } else {
                // what isn't understood is passed over: the size says how far
                let _ = value(read, &tag.kind, end, &path, depth, out);
            }
            read.at = end;
        }
        Some(())
    }

    fn value(
        read: &mut Bytes,
        kind: &Kind,
        end: usize,
        path: &str,
        depth: usize,
        out: &mut Facts,
    ) -> Option<()> {
        if depth > DEEPEST {
            return None;
        }
        let number = match kind.name.as_str() {
            "IntProperty" => Some(f64::from(read.i32()?)),
            "UInt32Property" => Some(f64::from(read.i32()? as u32)),
            "Int64Property" | "UInt64Property" => {
                Some(i64::from_le_bytes(read.take(8)?.try_into().ok()?) as f64)
            }
            "Int16Property" => Some(f64::from(read.u16()? as i16)),
            "UInt16Property" => Some(f64::from(read.u16()?)),
            "Int8Property" => Some(f64::from(read.u8()? as i8)),
            "FloatProperty" => Some(f64::from(f32::from_le_bytes(
                read.take(4)?.try_into().ok()?,
            ))),
            "DoubleProperty" => Some(f64::from_le_bytes(read.take(8)?.try_into().ok()?)),
            // alone it is one byte, or a name when it is one of a kind
            "ByteProperty" if end - read.at == 1 => Some(f64::from(read.u8()?)),
            _ => None,
        };
        if let Some(number) = number {
            out.add(path, Fact::Number(number));
            return Some(());
        }
        match kind.name.as_str() {
            "BoolProperty" => out.add(path, Fact::Yes(read.u8()? != 0)),
            "StrProperty" | "NameProperty" | "EnumProperty" | "ByteProperty" | "ObjectProperty"
            | "SoftObjectProperty" => {
                let text = read.text()?;
                if kind.name == "SoftObjectProperty" {
                    read.text()?;
                }
                out.add(path, Fact::Text(text));
            }
            "StructProperty" => structure(read, &kind.part(0).name, end, path, depth, out)?,
            "ArrayProperty" | "SetProperty" => {
                if kind.name == "SetProperty" {
                    read.i32()?;
                }
                let count = read.count()?;
                let mut of = kind.part(0);
                if of.name == "ByteProperty" && end - read.at == count {
                    // a picture, or a save of the game's own
                    out.add(path, Fact::Number(count as f64));
                    return Some(());
                }
                if of.name == "StructProperty" && !read.new && kind.name == "ArrayProperty" {
                    of = tag(read)??.kind;
                }
                items(read, &of, count, end, |at| join(path, &at), depth, out)?;
            }
            "MapProperty" => {
                read.i32()?;
                let count = read.count()?;
                for at in 0..count {
                    if read.at >= end {
                        return None;
                    }
                    let mut key = Facts::default();
                    value(read, &kind.part(0), end, "", depth + 1, &mut key)?;
                    let name = match key.all.as_slice() {
                        [(_, Fact::Text(text))] => text.clone(),
                        [(_, Fact::Number(n))] => n.to_string(),
                        _ => at.to_string(),
                    };
                    let path = join(path, &name);
                    value(read, &kind.part(1), end, &path, depth + 1, out)?;
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn items(
        read: &mut Bytes,
        of: &Kind,
        count: usize,
        end: usize,
        path: impl Fn(String) -> String,
        depth: usize,
        out: &mut Facts,
    ) -> Option<()> {
        for at in 0..count {
            if read.at >= end {
                return None;
            }
            // a byte of a list isn't the last one there
            if of.name == "ByteProperty" && of.of.is_empty() {
                out.add(&path(at.to_string()), Fact::Number(f64::from(read.u8()?)));
            } else {
                value(read, of, end, &path(at.to_string()), depth + 1, out)?;
            }
        }
        Some(())
    }

    /// Those Unreal writes without tags.
    fn structure(
        read: &mut Bytes,
        name: &str,
        end: usize,
        path: &str,
        depth: usize,
        out: &mut Facts,
    ) -> Option<()> {
        let large = read.new || end - read.at == 24;
        let size = match name {
            "Vector" | "Rotator" => Some(if large { 24 } else { 12 }),
            "Guid" => Some(16),
            "Quat" => Some(if read.new { 32 } else { 16 }),
            "Vector2D" => Some(if read.new { 16 } else { 8 }),
            "LinearColor" => Some(16),
            "Color" => Some(4),
            "IntPoint" => Some(8),
            "IntVector" => Some(12),
            "DateTime" | "Timespan" => Some(8),
            _ => None,
        };
        if let Some(size) = size {
            read.take(size)?;
            return Some(());
        }
        properties(read, path, depth + 1, out)
    }

    pub fn read(bytes: &[u8]) -> Option<Facts> {
        let mut read = Bytes {
            all: bytes,
            at: 4,
            new: false,
        };
        let version = read.i32()?;
        read.i32()?;
        let fifth = if version >= 3 { read.i32()? } else { 0 };
        read.new = fifth >= 1012;
        read.take(6 + 4)?;
        read.text()?;
        read.i32()?;
        let customs = read.count()?;
        read.take(customs.checked_mul(20)?)?;
        read.text()?;
        if read.new {
            read.u8()?;
        }
        let mut out = Facts {
            kind: "unreal",
            ..Facts::default()
        };
        let whole = properties(&mut read, "", 0, &mut out);
        // half a save still says what it says
        (whole.is_some() || out.all.len() > 3).then_some(out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn text(name: &str) -> Vec<u8> {
        let mut out = (name.len() as i32 + 1).to_le_bytes().to_vec();
        out.extend(name.as_bytes());
        out.push(0);
        out
    }

    fn get(facts: &Facts, path: &str) -> Option<Fact> {
        facts.like(path).next().map(|f| f.1.clone())
    }

    #[test]
    fn plain_formats() {
        let json = br#"{"player":{"level":12,"dead":false},"quests":[{"id":"a","done":true},{"id":"b","done":false}],"more":"{\"x\":3}"} tail"#;
        let facts = of(json).unwrap();
        assert_eq!(get(&facts, "player/level"), Some(Fact::Number(12.)));
        assert_eq!(get(&facts, "more/x"), Some(Fact::Number(3.)));
        assert_eq!(facts.like("quests/*/done").count(), 2);
        assert_eq!(facts.like("**/done").count(), 2);
        assert_eq!(facts.like("QUESTS/1/i*").count(), 1);

        let xml = b"<?xml version=\"1.0\"?><Save v=\"2\"><Bosses><Boss id=\"wolf\">true</Boss><Boss id=\"bear\">false</Boss></Bosses><Gold>40</Gold><Empty/></Save>";
        let facts = of(xml).unwrap();
        assert_eq!(get(&facts, "Save/Gold"), Some(Fact::Number(40.)));
        assert_eq!(facts.like("Save/Bosses/Boss").count(), 2);
        assert_eq!(get(&facts, "Save/@v"), Some(Fact::Number(2.)));

        let facts = of(b"[Story]\nChapter=4\nEnding=\"good\"\n").unwrap();
        assert_eq!(get(&facts, "story/chapter"), Some(Fact::Number(4.)));
        assert!(of(b"Dear diary,\ntoday x = y\nand more\nlines").is_none());
        assert!(of(&[1, 2, 3, 0, 0, 7]).is_none());
    }

    #[test]
    fn packed_ones() {
        use std::io::Write;
        let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        zip.write_all(b"{\"a\":1}").unwrap();
        let bytes = open(zip.finish().unwrap(), &[]).unwrap();
        assert_eq!(of(&bytes).unwrap().all.len(), 1);
        let hidden: Vec<u8> = b"xx{\"a\":1}"
            .iter()
            .enumerate()
            .map(|(i, b)| if i < 2 { *b } else { b ^ b"key"[(i - 2) % 3] })
            .collect();
        let steps = ["skip:2".to_string(), "xor:key".to_string()];
        assert_eq!(open(hidden, &steps).unwrap(), b"{\"a\":1}");
        assert_eq!(base64(b"aGVsbG8=").unwrap(), b"hello");
    }

    #[test]
    fn a_database() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("save.db");
        let base = rusqlite::Connection::open(&file).unwrap();
        base.execute_batch(
            "CREATE TABLE quest(name TEXT, done INT); INSERT INTO quest VALUES('a',1),('b',0);",
        )
        .unwrap();
        drop(base);
        let facts = read(&file, &[]).unwrap();
        assert_eq!(get(&facts, "quest/0/done"), Some(Fact::Number(1.)));
    }

    fn old_tag(name: &str, kind: &str, value: &[u8], header: &[u8]) -> Vec<u8> {
        let mut out = text(name);
        out.extend(text(kind));
        out.extend((value.len() as i32).to_le_bytes());
        out.extend(0i32.to_le_bytes());
        out.extend(header);
        out.push(0);
        out.extend(value);
        out
    }

    pub fn unreal_save(body: &[u8], fifth: Option<i32>) -> Vec<u8> {
        let mut out = b"GVAS".to_vec();
        out.extend(if fifth.is_some() { 3i32 } else { 2 }.to_le_bytes());
        out.extend(522i32.to_le_bytes());
        if let Some(fifth) = fifth {
            out.extend(fifth.to_le_bytes());
        }
        out.extend([4, 0, 27, 0, 2, 0, 0, 0, 0, 0]);
        out.extend(text("++UE4"));
        out.extend(3i32.to_le_bytes());
        out.extend(1i32.to_le_bytes());
        out.extend([7; 20]);
        out.extend(text("/Script/Game.Save"));
        if fifth.is_some_and(|f| f >= 1012) {
            out.push(0);
        }
        out.extend(body);
        out.extend(text("None"));
        out.extend(0i32.to_le_bytes());
        out
    }

    #[test]
    fn unreal_four() {
        let mut body = old_tag("Level", "IntProperty", &9i32.to_le_bytes(), &[]);
        body.extend(old_tag("Won", "BoolProperty", &[], &[1]));
        // an array of structs carries a tag of its own
        let mut one = old_tag("Done", "BoolProperty", &[], &[1]);
        one.extend(text("None"));
        let mut two = old_tag("Done", "BoolProperty", &[], &[0]);
        two.extend(text("None"));
        let inside: Vec<u8> = [one, two].concat();
        let mut head = text("Quest");
        head.extend([0; 16]);
        let mut list = 2i32.to_le_bytes().to_vec();
        list.extend(old_tag("Quests", "StructProperty", &inside, &head));
        body.extend(old_tag(
            "Quests",
            "ArrayProperty",
            &list,
            &text("StructProperty"),
        ));
        // a map
        let mut map = 0i32.to_le_bytes().to_vec();
        map.extend(1i32.to_le_bytes());
        map.extend(text("Dragon"));
        map.extend(3i32.to_le_bytes());
        let kinds = [text("NameProperty"), text("IntProperty")].concat();
        body.extend(old_tag("Kills", "MapProperty", &map, &kinds));
        // one nobody knows is passed over
        body.extend(old_tag("Odd", "FieldPathProperty", &[1, 2, 3], &[]));
        body.extend(old_tag("After", "StrProperty", &text("yes"), &[]));
        let facts = of(&unreal_save(&body, None)).unwrap();
        assert_eq!(get(&facts, "Level"), Some(Fact::Number(9.)));
        assert_eq!(get(&facts, "Won"), Some(Fact::Yes(true)));
        assert_eq!(get(&facts, "Quests/0/Done"), Some(Fact::Yes(true)));
        assert_eq!(get(&facts, "Quests/1/Done"), Some(Fact::Yes(false)));
        assert_eq!(get(&facts, "Kills/Dragon"), Some(Fact::Number(3.)));
        assert_eq!(get(&facts, "After"), Some(Fact::Text("yes".into())));
    }

    #[test]
    fn unreal_five_four() {
        let tag = |name: &str, kind: Vec<u8>, value: &[u8], flags: u8| {
            let mut out = text(name);
            out.extend(kind);
            out.extend((value.len() as i32).to_le_bytes());
            out.push(flags);
            out.extend(value);
            out
        };
        let simple = |name: &str| [text(name), 0i32.to_le_bytes().to_vec()].concat();
        let mut body = tag("Gold", simple("IntProperty"), &70i32.to_le_bytes(), 0);
        body.extend(tag("Won", simple("BoolProperty"), &[], 16));
        let list = [
            text("ArrayProperty"),
            1i32.to_le_bytes().to_vec(),
            simple("NameProperty"),
        ]
        .concat();
        let value = [1i32.to_le_bytes().to_vec(), text("Sword")].concat();
        body.extend(tag("Items", list, &value, 0));
        let facts = of(&unreal_save(&body, Some(1012))).unwrap();
        assert_eq!(get(&facts, "Gold"), Some(Fact::Number(70.)));
        assert_eq!(get(&facts, "Won"), Some(Fact::Yes(true)));
        assert_eq!(get(&facts, "Items/0"), Some(Fact::Text("Sword".into())));
    }
}
