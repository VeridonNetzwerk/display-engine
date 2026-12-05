// SPDX-License-Identifier: GPL-3.0-or-later
//! Eigener, sicherer Leser für MS-NRBF (.NET `BinaryFormatter`).
//!
//! Der Leser erzeugt **keine** Objekte aus Typnamen der Datei. Er liest nur die Datensätze
//! in einen einfachen Baum aus Werten. Jede Länge, jede Anzahl und die Tiefe sind begrenzt.
//! Unbekannte Datensatzarten führen zum Abbruch. Hinter dem Ende-Datensatz (`0b`) wird nichts
//! mehr gelesen (TURZX füllt die Datei dort mit Nullen auf).

use std::collections::HashMap;

/// Höchstens so viele Bytes werden überhaupt angesehen.
pub const MAX_INPUT: usize = 64 * 1024 * 1024;
const MAX_OBJECTS: usize = 200_000;
const MAX_MEMBERS: usize = 1024;
const MAX_DEPTH: usize = 48;
const MAX_STRING: usize = 1024 * 1024;
/// Feldeinträge (ohne Byte-Felder) in der ganzen Datei.
const MAX_ELEMENTS: usize = 2_000_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    Str(String),
    /// Verweis auf ein Objekt mit dieser Nummer.
    Ref(i32),
    /// Byte-Feld (z. B. PNG-Daten eines Bitmaps).
    Bytes(Vec<u8>),
    Array(Vec<Value>),
    Object(Object),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub class: String,
    pub members: Vec<(String, Value)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NrbfError {
    /// Datei endet mitten in einem Datensatz.
    Truncated,
    /// Kein NRBF-Kopf.
    NoHeader,
    /// Unbekannte oder nicht erlaubte Datensatzart.
    Record(u8),
    /// Eine Grenze wurde überschritten.
    Limit(&'static str),
    /// Inhalt passt nicht zusammen (z. B. Verweis auf fehlende Klassenbeschreibung).
    Bad(&'static str),
}

/// Das gelesene Objektnetz.
#[derive(Debug, Default)]
pub struct Graph {
    pub root: i32,
    objects: HashMap<i32, Value>,
}

impl Graph {
    /// Verweise auflösen (höchstens ein paar Stufen, damit Ringe nicht hängen).
    pub fn resolve<'a>(&'a self, mut v: &'a Value) -> &'a Value {
        for _ in 0..8 {
            match v {
                Value::Ref(id) => match self.objects.get(id) {
                    Some(o) => v = o,
                    None => return &Value::Null,
                },
                _ => return v,
            }
        }
        &Value::Null
    }

    pub fn root(&self) -> Option<&Object> {
        match self.objects.get(&self.root) {
            Some(v) => self.object(v),
            None => None,
        }
    }

    pub fn object<'a>(&'a self, v: &'a Value) -> Option<&'a Object> {
        match self.resolve(v) {
            Value::Object(o) => Some(o),
            _ => None,
        }
    }

    /// Alle Klassennamen im Netz (für die Positivliste).
    pub fn classes(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self
            .objects
            .values()
            .filter_map(|v| match v {
                Value::Object(o) => Some(o.class.as_str()),
                _ => None,
            })
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Mitglied eines Objekts, aufgelöst.
    pub fn get<'a>(&'a self, o: &'a Object, name: &str) -> &'a Value {
        match o.member(name) {
            Some(v) => self.resolve(v),
            None => &Value::Null,
        }
    }

    pub fn str<'a>(&'a self, o: &'a Object, name: &str) -> Option<&'a str> {
        match self.get(o, name) {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn int(&self, o: &Object, name: &str) -> Option<i64> {
        match self.get(o, name) {
            Value::Int(i) => Some(*i),
            Value::UInt(u) => i64::try_from(*u).ok(),
            Value::Float(f) if f.is_finite() => Some(*f as i64),
            _ => None,
        }
    }

    pub fn float(&self, o: &Object, name: &str) -> Option<f64> {
        match self.get(o, name) {
            Value::Int(i) => Some(*i as f64),
            Value::UInt(u) => Some(*u as f64),
            Value::Float(f) if f.is_finite() => Some(*f),
            _ => None,
        }
    }

    pub fn bool(&self, o: &Object, name: &str) -> Option<bool> {
        match self.get(o, name) {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn obj<'a>(&'a self, o: &'a Object, name: &str) -> Option<&'a Object> {
        match self.get(o, name) {
            Value::Object(x) => Some(x),
            _ => None,
        }
    }

    /// Elemente einer `List<T>` bzw. `ObservableCollection<T>` (nur die ersten `_size`).
    pub fn list<'a>(&'a self, o: &'a Object) -> Vec<&'a Object> {
        let o = match self.obj(o, "Collection`1+items") {
            Some(inner) => inner,
            None => o,
        };
        let size = self.int(o, "_size").unwrap_or(0).max(0) as usize;
        let Value::Array(items) = self.get(o, "_items") else {
            return Vec::new();
        };
        items
            .iter()
            .take(size)
            .filter_map(|v| self.object(v))
            .collect()
    }

    /// PNG- (oder andere) Daten eines `System.Drawing.Bitmap`.
    pub fn bitmap<'a>(&'a self, o: &'a Object, name: &str) -> Option<&'a [u8]> {
        let b = self.obj(o, name)?;
        match self.get(b, "Data") {
            Value::Bytes(d) if !d.is_empty() => Some(d),
            _ => None,
        }
    }
}

impl Object {
    /// Mitglied über den Namen, auch als `<name>k__BackingField` oder mit Basisklasse `X+name`.
    pub fn member(&self, name: &str) -> Option<&Value> {
        let backing = format!("<{name}>k__BackingField");
        let hit = |m: &str| {
            let tail = m.rsplit_once('+').map(|(_, t)| t).unwrap_or(m);
            tail == name || tail == backing
        };
        // Eigene Mitglieder vor geerbten (die stehen mit `Basis+` dahinter).
        self.members
            .iter()
            .find(|(m, _)| m == name || *m == backing)
            .or_else(|| self.members.iter().find(|(m, _)| hit(m)))
            .map(|(_, v)| v)
    }
}

// ---------------------------------------------------------------------------- Lesen

#[derive(Clone, Copy, Debug, PartialEq)]
enum Prim {
    Bool,
    Byte,
    Char,
    Decimal,
    Double,
    I16,
    I32,
    I64,
    I8,
    Single,
    TimeSpan,
    DateTime,
    U16,
    U32,
    U64,
    Null,
    Str,
}

fn prim(b: u8) -> Result<Prim, NrbfError> {
    Ok(match b {
        1 => Prim::Bool,
        2 => Prim::Byte,
        3 => Prim::Char,
        5 => Prim::Decimal,
        6 => Prim::Double,
        7 => Prim::I16,
        8 => Prim::I32,
        9 => Prim::I64,
        10 => Prim::I8,
        11 => Prim::Single,
        12 => Prim::TimeSpan,
        13 => Prim::DateTime,
        14 => Prim::U16,
        15 => Prim::U32,
        16 => Prim::U64,
        17 => Prim::Null,
        18 => Prim::Str,
        _ => return Err(NrbfError::Bad("primitive type")),
    })
}

#[derive(Clone, Debug)]
enum MemberType {
    Prim(Prim),
    /// Alles andere steht als eigener Datensatz da.
    Record,
}

#[derive(Clone, Debug)]
struct ClassMeta {
    name: String,
    members: Vec<String>,
    /// `None`: ohne Typangaben (ClassWithMembers) – dann sind alle Werte Datensätze.
    types: Option<Vec<MemberType>>,
}

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
    meta: HashMap<i32, ClassMeta>,
    graph: Graph,
    depth: usize,
    elements_total: usize,
}

/// Liest ein NRBF-Objektnetz. Alles nach dem Ende-Datensatz wird ignoriert.
pub fn parse(bytes: &[u8]) -> Result<Graph, NrbfError> {
    if bytes.len() > MAX_INPUT {
        return Err(NrbfError::Limit("input"));
    }
    let mut r = Reader {
        b: bytes,
        pos: 0,
        meta: HashMap::new(),
        graph: Graph::default(),
        depth: 0,
        elements_total: 0,
    };
    if r.u8()? != 0 {
        return Err(NrbfError::NoHeader);
    }
    r.graph.root = r.i32()?;
    let _header_id = r.i32()?;
    let (major, minor) = (r.i32()?, r.i32()?);
    if major != 1 || minor != 0 {
        return Err(NrbfError::NoHeader);
    }
    loop {
        let t = r.u8()?;
        if t == 0x0b {
            break;
        }
        r.record(t)?;
    }
    if !r.graph.objects.contains_key(&r.graph.root) {
        return Err(NrbfError::Bad("root missing"));
    }
    Ok(r.graph)
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], NrbfError> {
        let end = self.pos.checked_add(n).ok_or(NrbfError::Truncated)?;
        let s = self.b.get(self.pos..end).ok_or(NrbfError::Truncated)?;
        self.pos = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, NrbfError> {
        Ok(self.take(1)?[0])
    }
    fn i32(&mut self) -> Result<i32, NrbfError> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn count(&mut self) -> Result<usize, NrbfError> {
        let n = self.i32()?;
        usize::try_from(n).map_err(|_| NrbfError::Bad("negative count"))
    }
    fn string(&mut self) -> Result<String, NrbfError> {
        // 7-Bit-Längenangabe, höchstens 5 Bytes.
        let mut len: usize = 0;
        for i in 0..5 {
            let b = self.u8()?;
            len |= ((b & 0x7f) as usize) << (7 * i);
            if b & 0x80 == 0 {
                if len > MAX_STRING {
                    return Err(NrbfError::Limit("string"));
                }
                let s = self.take(len)?;
                return Ok(String::from_utf8_lossy(s).into_owned());
            }
        }
        Err(NrbfError::Bad("string length"))
    }

    fn store(&mut self, id: i32, v: Value) -> Result<Value, NrbfError> {
        if self.graph.objects.len() >= MAX_OBJECTS {
            return Err(NrbfError::Limit("objects"));
        }
        self.graph.objects.insert(id, v);
        Ok(Value::Ref(id))
    }

    fn prim_value(&mut self, p: Prim) -> Result<Value, NrbfError> {
        let le8 = |s: &[u8]| -> [u8; 8] { s.try_into().unwrap() };
        Ok(match p {
            Prim::Bool => Value::Bool(self.u8()? != 0),
            Prim::Byte => Value::UInt(self.u8()? as u64),
            Prim::I8 => Value::Int(self.u8()? as i8 as i64),
            Prim::Char => {
                // Ein UTF-8-Zeichen: Länge aus dem ersten Byte.
                let first = self.u8()?;
                let extra = match first {
                    0x00..=0x7f => 0,
                    0xc0..=0xdf => 1,
                    0xe0..=0xef => 2,
                    0xf0..=0xf7 => 3,
                    _ => return Err(NrbfError::Bad("char")),
                };
                let rest = self.take(extra)?;
                let mut v = vec![first];
                v.extend_from_slice(rest);
                Value::Str(String::from_utf8_lossy(&v).into_owned())
            }
            Prim::Decimal => {
                let s = self.string()?;
                s.parse::<f64>().map(Value::Float).unwrap_or(Value::Str(s))
            }
            Prim::Double => Value::Float(f64::from_le_bytes(le8(self.take(8)?))),
            Prim::Single => {
                Value::Float(f32::from_le_bytes(self.take(4)?.try_into().unwrap()) as f64)
            }
            Prim::I16 => Value::Int(i16::from_le_bytes(self.take(2)?.try_into().unwrap()) as i64),
            Prim::U16 => Value::UInt(u16::from_le_bytes(self.take(2)?.try_into().unwrap()) as u64),
            Prim::I32 => Value::Int(self.i32()? as i64),
            Prim::U32 => Value::UInt(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as u64),
            Prim::I64 | Prim::TimeSpan | Prim::DateTime => {
                Value::Int(i64::from_le_bytes(le8(self.take(8)?)))
            }
            Prim::U64 => Value::UInt(u64::from_le_bytes(le8(self.take(8)?))),
            Prim::Null => Value::Null,
            Prim::Str => Value::Str(self.string()?),
        })
    }

    fn prim_size(p: Prim) -> usize {
        match p {
            Prim::Bool | Prim::Byte | Prim::I8 | Prim::Char => 1,
            Prim::I16 | Prim::U16 => 2,
            Prim::I32 | Prim::U32 | Prim::Single => 4,
            Prim::Double | Prim::I64 | Prim::U64 | Prim::TimeSpan | Prim::DateTime => 8,
            Prim::Decimal | Prim::Str => 1,
            Prim::Null => 0,
        }
    }

    fn class_info(&mut self) -> Result<(i32, String, Vec<String>), NrbfError> {
        let id = self.i32()?;
        let name = self.string()?;
        let n = self.count()?;
        if n > MAX_MEMBERS {
            return Err(NrbfError::Limit("members"));
        }
        let mut members = Vec::with_capacity(n);
        for _ in 0..n {
            members.push(self.string()?);
        }
        Ok((id, name, members))
    }

    fn member_types(&mut self, n: usize) -> Result<Vec<MemberType>, NrbfError> {
        let kinds = self.take(n)?.to_vec();
        let mut out = Vec::with_capacity(n);
        for k in kinds {
            out.push(match k {
                0 => MemberType::Prim(prim(self.u8()?)?),
                1 | 2 | 5 | 6 => MemberType::Record,
                3 => {
                    self.string()?;
                    MemberType::Record
                }
                4 => {
                    self.string()?;
                    self.i32()?;
                    MemberType::Record
                }
                7 => {
                    prim(self.u8()?)?;
                    MemberType::Record
                }
                _ => return Err(NrbfError::Bad("member type")),
            });
        }
        Ok(out)
    }

    /// Ein Wert an einer Stelle, an der ein ganzer Datensatz stehen muss.
    /// Gibt zusätzlich zurück, wie viele Felder ein Null-Lauf überspringt.
    fn value_record(&mut self) -> Result<(Value, usize), NrbfError> {
        let t = self.u8()?;
        match t {
            0x0a => Ok((Value::Null, 1)),
            0x0d => Ok((Value::Null, self.u8()? as usize)),
            0x0e => Ok((Value::Null, self.count()?)),
            0x09 => Ok((Value::Ref(self.i32()?), 1)),
            0x0c => {
                // BinaryLibrary vor dem eigentlichen Wert: überspringen.
                self.i32()?;
                self.string()?;
                self.depth += 1;
                if self.depth > MAX_DEPTH {
                    return Err(NrbfError::Limit("depth"));
                }
                let r = self.value_record();
                self.depth -= 1;
                r
            }
            0x08 => {
                let p = prim(self.u8()?)?;
                Ok((self.prim_value(p)?, 1))
            }
            _ => Ok((self.record(t)?, 1)),
        }
    }

    fn members(&mut self, meta: &ClassMeta) -> Result<Vec<(String, Value)>, NrbfError> {
        let mut out = Vec::with_capacity(meta.members.len());
        let mut skip = 0usize;
        for (i, name) in meta.members.iter().enumerate() {
            if skip > 0 {
                skip -= 1;
                out.push((name.clone(), Value::Null));
                continue;
            }
            let ty = meta.types.as_ref().map(|t| t[i].clone());
            let v = match ty {
                Some(MemberType::Prim(p)) => self.prim_value(p)?,
                _ => {
                    let (v, n) = self.value_record()?;
                    skip = n.saturating_sub(1);
                    v
                }
            };
            out.push((name.clone(), v));
        }
        Ok(out)
    }

    fn object_with(&mut self, id: i32, meta: ClassMeta) -> Result<Value, NrbfError> {
        let members = self.members(&meta)?;
        self.store(
            id,
            Value::Object(Object {
                class: meta.name,
                members,
            }),
        )
    }

    fn elements(&mut self, n: usize, ty: Option<Prim>) -> Result<Vec<Value>, NrbfError> {
        if let Some(p) = ty
            && n.saturating_mul(Self::prim_size(p).max(1)) > self.b.len() - self.pos
        {
            return Err(NrbfError::Truncated);
        }
        // Null-Läufe können mit wenigen Bytes sehr viele Felder füllen: Gesamtzahl begrenzen.
        self.elements_total = self.elements_total.saturating_add(n);
        if self.elements_total > MAX_ELEMENTS {
            return Err(NrbfError::Limit("array"));
        }
        let mut out = Vec::with_capacity(n.min(65536));
        while out.len() < n {
            match ty {
                Some(p) => out.push(self.prim_value(p)?),
                None => {
                    let (v, k) = self.value_record()?;
                    if k == 0 || out.len() + k > n {
                        return Err(NrbfError::Bad("null run"));
                    }
                    out.push(v);
                    for _ in 1..k {
                        out.push(Value::Null);
                    }
                }
            }
        }
        Ok(out)
    }

    fn record(&mut self, t: u8) -> Result<Value, NrbfError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(NrbfError::Limit("depth"));
        }
        let r = self.record_inner(t);
        self.depth -= 1;
        r
    }

    fn record_inner(&mut self, t: u8) -> Result<Value, NrbfError> {
        match t {
            // ClassWithId: Beschreibung einer früheren Klasse wiederverwenden.
            0x01 => {
                let id = self.i32()?;
                let meta_id = self.i32()?;
                let meta = self
                    .meta
                    .get(&meta_id)
                    .cloned()
                    .ok_or(NrbfError::Bad("class metadata"))?;
                self.object_with(id, meta)
            }
            // SystemClassWithMembers / ClassWithMembers (ohne Typen)
            0x02 | 0x03 => {
                let (id, name, members) = self.class_info()?;
                if t == 0x03 {
                    self.i32()?;
                }
                let meta = ClassMeta {
                    name,
                    members,
                    types: None,
                };
                self.meta.insert(id, meta.clone());
                self.object_with(id, meta)
            }
            // SystemClassWithMembersAndTypes / ClassWithMembersAndTypes
            0x04 | 0x05 => {
                let (id, name, members) = self.class_info()?;
                let types = self.member_types(members.len())?;
                if t == 0x05 {
                    self.i32()?;
                }
                let meta = ClassMeta {
                    name,
                    members,
                    types: Some(types),
                };
                self.meta.insert(id, meta.clone());
                self.object_with(id, meta)
            }
            0x06 => {
                let id = self.i32()?;
                let s = self.string()?;
                self.store(id, Value::Str(s))
            }
            0x07 => {
                let id = self.i32()?;
                let kind = self.u8()?;
                let rank = self.count()?;
                if !(1..=4).contains(&rank) {
                    return Err(NrbfError::Limit("rank"));
                }
                let mut total: usize = 1;
                for _ in 0..rank {
                    total = total
                        .checked_mul(self.count()?)
                        .ok_or(NrbfError::Limit("array"))?;
                }
                if matches!(kind, 3..=5) {
                    for _ in 0..rank {
                        self.i32()?;
                    }
                }
                if kind > 5 {
                    return Err(NrbfError::Bad("array kind"));
                }
                let ty = match self.member_types(1)?.remove(0) {
                    MemberType::Prim(p) => Some(p),
                    MemberType::Record => None,
                };
                let v = self.elements(total, ty)?;
                self.store(id, Value::Array(v))
            }
            0x0c => {
                // BinaryLibrary auf oberster Ebene: Name ist für uns ohne Bedeutung.
                self.i32()?;
                self.string()?;
                Ok(Value::Null)
            }
            0x0f => {
                let id = self.i32()?;
                let n = self.count()?;
                let p = prim(self.u8()?)?;
                if p == Prim::Byte {
                    let d = self.take(n)?.to_vec();
                    self.store(id, Value::Bytes(d))
                } else {
                    let v = self.elements(n, Some(p))?;
                    self.store(id, Value::Array(v))
                }
            }
            0x10 | 0x11 => {
                let id = self.i32()?;
                let n = self.count()?;
                let v = self.elements(n, None)?;
                self.store(id, Value::Array(v))
            }
            other => Err(NrbfError::Record(other)),
        }
    }
}

// ---------------------------------------------------------------------------- Schreiben (nur Tests)

/// Kleiner NRBF-Schreiber, um in Tests synthetische Dateien zu bauen.
#[doc(hidden)]
pub mod build {
    pub struct W(pub Vec<u8>);

    impl Default for W {
        fn default() -> Self {
            Self::new(1)
        }
    }

    impl W {
        pub fn new(root: i32) -> Self {
            let mut v = vec![0u8];
            for n in [root, -1, 1, 0] {
                v.extend_from_slice(&n.to_le_bytes());
            }
            W(v)
        }
        pub fn u8(&mut self, b: u8) -> &mut Self {
            self.0.push(b);
            self
        }
        pub fn i32(&mut self, n: i32) -> &mut Self {
            self.0.extend_from_slice(&n.to_le_bytes());
            self
        }
        pub fn i64(&mut self, n: i64) -> &mut Self {
            self.0.extend_from_slice(&n.to_le_bytes());
            self
        }
        pub fn i16(&mut self, n: i16) -> &mut Self {
            self.0.extend_from_slice(&n.to_le_bytes());
            self
        }
        pub fn f32(&mut self, n: f32) -> &mut Self {
            self.0.extend_from_slice(&n.to_le_bytes());
            self
        }
        pub fn f64(&mut self, n: f64) -> &mut Self {
            self.0.extend_from_slice(&n.to_le_bytes());
            self
        }
        pub fn s(&mut self, s: &str) -> &mut Self {
            let mut n = s.len();
            loop {
                let b = (n & 0x7f) as u8;
                n >>= 7;
                if n == 0 {
                    self.0.push(b);
                    break;
                }
                self.0.push(b | 0x80);
            }
            self.0.extend_from_slice(s.as_bytes());
            self
        }
        pub fn library(&mut self, id: i32, name: &str) -> &mut Self {
            self.u8(0x0c).i32(id).s(name)
        }
        /// ClassWithMembersAndTypes. `members`: (Name, BinaryTypeEnum, Zusatz-Byte für Primitive).
        pub fn class(
            &mut self,
            id: i32,
            name: &str,
            members: &[(&str, u8, u8)],
            lib: i32,
        ) -> &mut Self {
            self.u8(0x05).i32(id).s(name).i32(members.len() as i32);
            for (m, _, _) in members {
                self.s(m);
            }
            for (_, t, _) in members {
                self.u8(*t);
            }
            for (_, t, extra) in members {
                match t {
                    0 | 7 => {
                        self.u8(*extra);
                    }
                    3 => {
                        self.s("System.Object");
                    }
                    4 => {
                        self.s("X").i32(lib);
                    }
                    _ => {}
                }
            }
            self.i32(lib)
        }
        pub fn string(&mut self, id: i32, s: &str) -> &mut Self {
            self.u8(0x06).i32(id).s(s)
        }
        pub fn reference(&mut self, id: i32) -> &mut Self {
            self.u8(0x09).i32(id)
        }
        pub fn null(&mut self) -> &mut Self {
            self.u8(0x0a)
        }
        pub fn bytes(&mut self, id: i32, d: &[u8]) -> &mut Self {
            self.u8(0x0f).i32(id).i32(d.len() as i32).u8(2);
            self.0.extend_from_slice(d);
            self
        }
        pub fn end(&mut self) -> Vec<u8> {
            self.0.push(0x0b);
            std::mem::take(&mut self.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::build::W;
    use super::*;

    #[test]
    fn reads_class_strings_refs_and_bytes() {
        let mut w = W::new(1);
        w.library(2, "Lib");
        w.class(
            1,
            "A.Root",
            &[
                ("<name>k__BackingField", 1, 0),
                ("n", 0, 8),
                ("pic", 4, 0),
                ("Base+flag", 0, 1),
            ],
            2,
        );
        w.string(3, "Hallo").i32(7).reference(4).u8(1);
        w.class(4, "System.Drawing.Bitmap", &[("Data", 7, 2)], 2);
        w.reference(5);
        w.bytes(5, &[1, 2, 3]);
        let b = w.end();
        let mut padded = b.clone();
        padded.extend_from_slice(&[0; 100]);
        for bytes in [b, padded] {
            let g = parse(&bytes).unwrap();
            let r = g.root().unwrap();
            assert_eq!(r.class, "A.Root");
            assert_eq!(g.str(r, "name"), Some("Hallo"));
            assert_eq!(g.bool(r, "flag"), Some(true));
            assert_eq!(g.int(r, "n"), Some(7));
            assert_eq!(g.bitmap(r, "pic"), Some(&[1u8, 2, 3][..]));
        }
    }

    #[test]
    fn rejects_garbage_and_limits() {
        assert_eq!(parse(b"PK\x03\x04").unwrap_err(), NrbfError::NoHeader);
        let mut w = W::new(1);
        w.u8(0x15);
        assert_eq!(parse(&w.end()).unwrap_err(), NrbfError::Record(0x15));
        // Abgeschnitten
        let mut w = W::new(1);
        w.string(1, "x");
        let b = w.end();
        assert_eq!(parse(&b[..b.len() - 3]).unwrap_err(), NrbfError::Truncated);
        // Riesige Feldlänge ohne Daten
        let mut w = W::new(1);
        w.u8(0x0f).i32(1).i32(i32::MAX).u8(2);
        assert_eq!(parse(&w.end()).unwrap_err(), NrbfError::Truncated);
        // Zu tief verschachtelt: Objekt in Objekt …
        let mut w = W::new(1);
        for i in 0..100 {
            w.class(i + 1, "A", &[("x", 2, 0)], 2);
        }
        assert_eq!(parse(&w.end()).unwrap_err(), NrbfError::Limit("depth"));
        // Null-Lauf über viele Millionen Felder
        let mut w = W::new(1);
        w.u8(0x10).i32(1).i32(50_000_000).u8(0x0e).i32(50_000_000);
        assert_eq!(parse(&w.end()).unwrap_err(), NrbfError::Limit("array"));
        // Wurzel fehlt
        let mut w = W::new(7);
        w.string(1, "x");
        assert!(parse(&w.end()).is_err());
    }

    #[test]
    fn never_panics_on_random_bytes() {
        // Einfacher Zufall ohne Abhängigkeit.
        let mut x: u64 = 0x1234_5678;
        for len in 0..400 {
            let mut v = W::new(1).0;
            for _ in 0..len {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                v.push((x % 20) as u8);
            }
            let _ = parse(&v);
        }
    }
}
