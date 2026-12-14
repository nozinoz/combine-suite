//! Zero-dependency MessagePack encoder and decoder tailored for IPC control & bulk frames.
//!
//! Supports all standard MessagePack types (nil, bool, signed/unsigned ints, f32/f64, str, bin,
//! array, map, ext) without requiring `rmp` / `rmp-serde` in `Cargo.lock`.

use std::fmt;

const MAX_DECODE_DEPTH: usize = 64;

/// Dynamically typed MessagePack value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    UInt(u64),
    F32(f32),
    F64(f64),
    Str(String),
    Bin(Vec<u8>),
    Array(Vec<Value>),
    Map(Vec<(Value, Value)>),
    Ext(i8, Vec<u8>),
}

/// Error returned when decoding malformed MessagePack payloads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    pub offset: usize,
    pub message: String,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "msgpack decode error at byte {}: {}", self.offset, self.message)
    }
}

impl std::error::Error for DecodeError {}

impl Value {
    /// Construct a `[tag, payload]` variant tuple, matching Photon's wire convention.
    pub fn variant(tag: &str, payload: Value) -> Self {
        Self::Array(vec![Self::Str(tag.to_string()), payload])
    }

    /// Construct a string-keyed map.
    pub fn map(entries: Vec<(&str, Value)>) -> Self {
        Self::Map(
            entries
                .into_iter()
                .map(|(k, v)| (Self::Str(k.to_string()), v))
                .collect(),
        )
    }

    /// Extract a `[tag, payload]` variant tuple if this value has that shape.
    pub fn as_variant(&self) -> Option<(&str, &Value)> {
        if let Self::Array(items) = self
            && items.len() == 2
            && let Some(tag) = items[0].as_str()
        {
            return Some((tag, &items[1]));
        }
        None
    }

    /// Look up `key` inside a MessagePack map.
    pub fn get(&self, key: &str) -> Option<&Value> {
        if let Self::Map(entries) = self {
            for (k, v) in entries {
                if k.as_str() == Some(key) {
                    return Some(v);
                }
            }
        }
        None
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Bin(b) => Some(b.as_slice()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::Int(i) => Some(i),
            Self::UInt(u) => i64::try_from(u).ok(),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match *self {
            Self::UInt(u) => Some(u),
            Self::Int(i) if i >= 0 => Some(i as u64),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Self::F64(f) => Some(f),
            Self::F32(f) => Some(f as f64),
            Self::Int(i) => Some(i as f64),
            Self::UInt(u) => Some(u as f64),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Self::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    /// Encode this value into a freshly allocated MessagePack byte buffer.
    pub fn to_vec(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(64);
        encode_value(self, &mut buf);
        buf
    }

    /// Encode this value into `buf`.
    pub fn write_to(&self, buf: &mut Vec<u8>) {
        encode_value(self, buf);
    }

    /// Decode a complete single MessagePack value from `bytes`.
    pub fn from_slice(bytes: &[u8]) -> Result<Self, DecodeError> {
        let mut reader = Reader { bytes, pos: 0 };
        let val = reader.read_value(0)?;
        if reader.pos != bytes.len() {
            return Err(DecodeError {
                offset: reader.pos,
                message: format!("trailing bytes ({} remaining)", bytes.len() - reader.pos),
            });
        }
        Ok(val)
    }

    /// Decode one MessagePack value from the prefix of `bytes`, returning `(value, bytes_consumed)`.
    pub fn from_prefix(bytes: &[u8]) -> Result<(Self, usize), DecodeError> {
        let mut reader = Reader { bytes, pos: 0 };
        let val = reader.read_value(0)?;
        Ok((val, reader.pos))
    }
}

pub fn encode_value(value: &Value, buf: &mut Vec<u8>) {
    match value {
        Value::Nil => buf.push(0xc0),
        Value::Bool(false) => buf.push(0xc2),
        Value::Bool(true) => buf.push(0xc3),
        Value::UInt(u) => encode_u64(*u, buf),
        Value::Int(i) => {
            if *i >= 0 {
                encode_u64(*i as u64, buf);
            } else if *i >= -32 {
                buf.push(*i as i8 as u8);
            } else if *i >= i8::MIN as i64 {
                buf.push(0xd0);
                buf.push(*i as i8 as u8);
            } else if *i >= i16::MIN as i64 {
                buf.push(0xd1);
                buf.extend_from_slice(&(*i as i16).to_be_bytes());
            } else if *i >= i32::MIN as i64 {
                buf.push(0xd2);
                buf.extend_from_slice(&(*i as i32).to_be_bytes());
            } else {
                buf.push(0xd3);
                buf.extend_from_slice(&i.to_be_bytes());
            }
        }
        Value::F32(f) => {
            buf.push(0xca);
            buf.extend_from_slice(&f.to_be_bytes());
        }
        Value::F64(f) => {
            buf.push(0xcb);
            buf.extend_from_slice(&f.to_be_bytes());
        }
        Value::Str(s) => {
            let b = s.as_bytes();
            let len = b.len();
            if len <= 31 {
                buf.push(0xa0 | (len as u8));
            } else if len <= u8::MAX as usize {
                buf.push(0xd9);
                buf.push(len as u8);
            } else if len <= u16::MAX as usize {
                buf.push(0xda);
                buf.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                buf.push(0xdb);
                buf.extend_from_slice(&(len as u32).to_be_bytes());
            }
            buf.extend_from_slice(b);
        }
        Value::Bin(b) => {
            let len = b.len();
            if len <= u8::MAX as usize {
                buf.push(0xc4);
                buf.push(len as u8);
            } else if len <= u16::MAX as usize {
                buf.push(0xc5);
                buf.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                buf.push(0xc6);
                buf.extend_from_slice(&(len as u32).to_be_bytes());
            }
            buf.extend_from_slice(b);
        }
        Value::Array(items) => {
            let len = items.len();
            if len <= 15 {
                buf.push(0x90 | (len as u8));
            } else if len <= u16::MAX as usize {
                buf.push(0xdc);
                buf.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                buf.push(0xdd);
                buf.extend_from_slice(&(len as u32).to_be_bytes());
            }
            for item in items {
                encode_value(item, buf);
            }
        }
        Value::Map(entries) => {
            let len = entries.len();
            if len <= 15 {
                buf.push(0x80 | (len as u8));
            } else if len <= u16::MAX as usize {
                buf.push(0xde);
                buf.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                buf.push(0xdf);
                buf.extend_from_slice(&(len as u32).to_be_bytes());
            }
            for (k, v) in entries {
                encode_value(k, buf);
                encode_value(v, buf);
            }
        }
        Value::Ext(kind, data) => {
            let len = data.len();
            match len {
                1 => {
                    buf.push(0xd4);
                    buf.push(*kind as u8);
                }
                2 => {
                    buf.push(0xd5);
                    buf.push(*kind as u8);
                }
                4 => {
                    buf.push(0xd6);
                    buf.push(*kind as u8);
                }
                8 => {
                    buf.push(0xd7);
                    buf.push(*kind as u8);
                }
                16 => {
                    buf.push(0xd8);
                    buf.push(*kind as u8);
                }
                _ if len <= u8::MAX as usize => {
                    buf.push(0xc7);
                    buf.push(len as u8);
                    buf.push(*kind as u8);
                }
                _ if len <= u16::MAX as usize => {
                    buf.push(0xc8);
                    buf.extend_from_slice(&(len as u16).to_be_bytes());
                    buf.push(*kind as u8);
                }
                _ => {
                    buf.push(0xc9);
                    buf.extend_from_slice(&(len as u32).to_be_bytes());
                    buf.push(*kind as u8);
                }
            }
            buf.extend_from_slice(data);
        }
    }
}

fn encode_u64(u: u64, buf: &mut Vec<u8>) {
    if u <= 0x7f {
        buf.push(u as u8);
    } else if u <= u8::MAX as u64 {
        buf.push(0xcc);
        buf.push(u as u8);
    } else if u <= u16::MAX as u64 {
        buf.push(0xcd);
        buf.extend_from_slice(&(u as u16).to_be_bytes());
    } else if u <= u32::MAX as u64 {
        buf.push(0xce);
        buf.extend_from_slice(&(u as u32).to_be_bytes());
    } else {
        buf.push(0xcf);
        buf.extend_from_slice(&u.to_be_bytes());
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn err(&self, message: impl Into<String>) -> DecodeError {
        DecodeError {
            offset: self.pos,
            message: message.into(),
        }
    }

    fn read_u8(&mut self) -> Result<u8, DecodeError> {
        let b = *self
            .bytes
            .get(self.pos)
            .ok_or_else(|| self.err("unexpected EOF"))?;
        self.pos += 1;
        Ok(b)
    }

    fn read_exact(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| self.err("length overflow"))?;
        if end > self.bytes.len() {
            return Err(self.err(format!("insufficient bytes: wanted {n}")));
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u16(&mut self) -> Result<u16, DecodeError> {
        let b = self.read_exact(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, DecodeError> {
        let b = self.read_exact(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_u64(&mut self) -> Result<u64, DecodeError> {
        let b = self.read_exact(8)?;
        Ok(u64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_str(&mut self, len: usize) -> Result<Value, DecodeError> {
        let b = self.read_exact(len)?;
        let s = std::str::from_utf8(b)
            .map_err(|_| self.err("invalid UTF-8 string"))?
            .to_string();
        Ok(Value::Str(s))
    }

    fn read_bin(&mut self, len: usize) -> Result<Value, DecodeError> {
        Ok(Value::Bin(self.read_exact(len)?.to_vec()))
    }

    fn read_ext(&mut self, len: usize) -> Result<Value, DecodeError> {
        let kind = self.read_u8()? as i8;
        let data = self.read_exact(len)?.to_vec();
        Ok(Value::Ext(kind, data))
    }

    fn read_array(&mut self, len: usize, depth: usize) -> Result<Value, DecodeError> {
        let next_depth = depth + 1;
        if next_depth > MAX_DECODE_DEPTH {
            return Err(self.err("depth size overflow"));
        }
        let cap = len.min(1024);
        let mut out = Vec::with_capacity(cap);
        for _ in 0..len {
            out.push(self.read_value(next_depth)?);
        }
        Ok(Value::Array(out))
    }

    fn read_map(&mut self, len: usize, depth: usize) -> Result<Value, DecodeError> {
        let next_depth = depth + 1;
        if next_depth > MAX_DECODE_DEPTH {
            return Err(self.err("depth size overflow"));
        }
        let cap = len.min(1024);
        let mut out = Vec::with_capacity(cap);
        for _ in 0..len {
            let k = self.read_value(next_depth)?;
            let v = self.read_value(next_depth)?;
            out.push((k, v));
        }
        Ok(Value::Map(out))
    }

    fn read_value(&mut self, depth: usize) -> Result<Value, DecodeError> {
        let tag = self.read_u8()?;
        match tag {
            0x00..=0x7f => Ok(Value::UInt(tag as u64)),
            0x80..=0x8f => self.read_map((tag & 0x0f) as usize, depth),
            0x90..=0x9f => self.read_array((tag & 0x0f) as usize, depth),
            0xa0..=0xbf => self.read_str((tag & 0x1f) as usize),
            0xc0 => Ok(Value::Nil),
            0xc1 => Err(self.err("reserved tag 0xc1")),
            0xc2 => Ok(Value::Bool(false)),
            0xc3 => Ok(Value::Bool(true)),
            0xc4 => {
                let len = self.read_u8()? as usize;
                self.read_bin(len)
            }
            0xc5 => {
                let len = self.read_u16()? as usize;
                self.read_bin(len)
            }
            0xc6 => {
                let len = self.read_u32()? as usize;
                self.read_bin(len)
            }
            0xc7 => {
                let len = self.read_u8()? as usize;
                self.read_ext(len)
            }
            0xc8 => {
                let len = self.read_u16()? as usize;
                self.read_ext(len)
            }
            0xc9 => {
                let len = self.read_u32()? as usize;
                self.read_ext(len)
            }
            0xca => {
                let b = self.read_exact(4)?;
                Ok(Value::F32(f32::from_be_bytes([b[0], b[1], b[2], b[3]])))
            }
            0xcb => {
                let b = self.read_exact(8)?;
                Ok(Value::F64(f64::from_be_bytes([
                    b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
                ])))
            }
            0xcc => Ok(Value::UInt(self.read_u8()? as u64)),
            0xcd => Ok(Value::UInt(self.read_u16()? as u64)),
            0xce => Ok(Value::UInt(self.read_u32()? as u64)),
            0xcf => Ok(Value::UInt(self.read_u64()?)),
            0xd0 => Ok(Value::Int(self.read_u8()? as i8 as i64)),
            0xd1 => Ok(Value::Int(self.read_u16()? as i16 as i64)),
            0xd2 => Ok(Value::Int(self.read_u32()? as i32 as i64)),
            0xd3 => Ok(Value::Int(self.read_u64()? as i64)),
            0xd4 => self.read_ext(1),
            0xd5 => self.read_ext(2),
            0xd6 => self.read_ext(4),
            0xd7 => self.read_ext(8),
            0xd8 => self.read_ext(16),
            0xd9 => {
                let len = self.read_u8()? as usize;
                self.read_str(len)
            }
            0xda => {
                let len = self.read_u16()? as usize;
                self.read_str(len)
            }
            0xdb => {
                let len = self.read_u32()? as usize;
                self.read_str(len)
            }
            0xdc => {
                let len = self.read_u16()? as usize;
                self.read_array(len, depth)
            }
            0xdd => {
                let len = self.read_u32()? as usize;
                self.read_array(len, depth)
            }
            0xde => {
                let len = self.read_u16()? as usize;
                self.read_map(len, depth)
            }
            0xdf => {
                let len = self.read_u32()? as usize;
                self.read_map(len, depth)
            }
            0xe0..=0xff => Ok(Value::Int((tag as i8) as i64)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_envelope_and_variant() {
        let msg = Value::Array(vec![
            Value::UInt(2),
            Value::map(vec![
                ("generation", Value::UInt(1)),
                ("operation", Value::UInt(42)),
                (
                    "message",
                    Value::variant(
                        "Progress",
                        Value::map(vec![
                            ("stage", Value::Str("Processing".to_string())),
                            ("fraction", Value::F64(0.625)),
                        ]),
                    ),
                ),
            ]),
        ]);
        let encoded = msg.to_vec();
        let decoded = Value::from_slice(&encoded).unwrap();
        assert_eq!(msg, decoded);
        let outer = decoded.as_array().unwrap();
        assert_eq!(outer[0].as_u64(), Some(2));
        let inner = outer[1].get("message").unwrap().as_variant().unwrap();
        assert_eq!(inner.0, "Progress");
        assert_eq!(inner.1.get("fraction").unwrap().as_f64(), Some(0.625));
    }

    #[test]
    fn roundtrip_scalars_and_bin() {
        let items = vec![
            Value::Nil,
            Value::Bool(true),
            Value::Bool(false),
            Value::Int(-1),
            Value::Int(-32),
            Value::Int(-33),
            Value::Int(-50000),
            Value::Int(i64::MIN),
            Value::UInt(0),
            Value::UInt(127),
            Value::UInt(128),
            Value::UInt(70000),
            Value::UInt(u64::MAX),
            Value::F32(1.5),
            Value::F64(-99.25),
            Value::Str("photon_inference".repeat(30)),
            Value::Bin(vec![0xaa; 300]),
            Value::Ext(-1, vec![1, 2, 3, 4]),
        ];
        let val = Value::Array(items.clone());
        let decoded = Value::from_slice(&val.to_vec()).unwrap();
        assert_eq!(decoded, Value::Array(items));
    }

    #[test]
    fn rejects_excessive_nesting() {
        let mut nested = Vec::new();
        for _ in 0..80 {
            nested.push(0x91);
        }
        nested.push(0xc0);
        let err = Value::from_slice(&nested).unwrap_err();
        assert!(err.message.contains("depth"));
    }
}
