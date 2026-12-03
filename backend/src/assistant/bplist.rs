//! A reader of binary property lists (`bplist00`), the format macOS keeps each notification in.
//! Only what a notification uses is read: dictionaries, arrays, strings, numbers, booleans and
//! dates; data and UIDs come back as null. Malformed input is an error, never a panic.

use anyhow::{Result, bail};
use serde_json::{Map, Value};

struct Reader<'a> {
    buf: &'a [u8],
    offsets: Vec<usize>,
    ref_size: usize,
}

fn uint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0u64, |n, b| (n << 8) | u64::from(*b))
}

impl Reader<'_> {
    fn slice(&self, at: usize, len: usize) -> Result<&[u8]> {
        match self.buf.get(at..at.saturating_add(len)) {
            Some(s) => Ok(s),
            None => bail!("属性列表被截断"),
        }
    }

    /// An object's length: the low nibble, or an integer object after it when that is 0xF.
    fn length(&self, at: usize, low: u8) -> Result<(usize, usize)> {
        if low != 0x0F {
            return Ok((low as usize, at + 1));
        }
        let marker = *self.slice(at + 1, 1)?.first().unwrap_or(&0);
        if marker >> 4 != 0x1 {
            bail!("属性列表的长度不是整数");
        }
        let size = 1usize << (marker & 0x0F);
        Ok((uint(self.slice(at + 2, size)?) as usize, at + 2 + size))
    }

    fn object(&self, index: usize, depth: u8) -> Result<Value> {
        if depth > 32 {
            bail!("属性列表嵌套太深");
        }
        let Some(&at) = self.offsets.get(index) else { bail!("属性列表引用了不存在的对象") };
        let marker = *self.slice(at, 1)?.first().unwrap_or(&0);
        let (high, low) = (marker >> 4, marker & 0x0F);
        Ok(match high {
            0x0 => match low {
                0x8 => Value::Bool(false),
                0x9 => Value::Bool(true),
                _ => Value::Null,
            },
            0x1 => {
                let size = 1usize << low;
                Value::from(uint(self.slice(at + 1, size)?) as i64)
            }
            0x2 => {
                let size = 1usize << low;
                let b = self.slice(at + 1, size)?;
                let f = match size {
                    4 => f64::from(f32::from_be_bytes(b.try_into()?)),
                    8 => f64::from_be_bytes(b.try_into()?),
                    _ => bail!("属性列表里有读不懂的数"),
                };
                serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
            }
            // A date: seconds since 2001-01-01, kept as that number.
            0x3 => {
                let f = f64::from_be_bytes(self.slice(at + 1, 8)?.try_into()?);
                serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
            }
            0x4 | 0x8 => Value::Null,
            0x5 => {
                let (len, start) = self.length(at, low)?;
                Value::String(String::from_utf8_lossy(self.slice(start, len)?).into_owned())
            }
            0x6 => {
                let (len, start) = self.length(at, low)?;
                let b = self.slice(start, len.saturating_mul(2))?;
                let units: Vec<u16> = b.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                Value::String(String::from_utf16_lossy(&units))
            }
            0xA | 0xC => {
                let (len, start) = self.length(at, low)?;
                let refs = self.slice(start, len.saturating_mul(self.ref_size))?;
                let items = refs
                    .chunks(self.ref_size)
                    .map(|r| self.object(uint(r) as usize, depth + 1))
                    .collect::<Result<Vec<_>>>()?;
                Value::Array(items)
            }
            0xD => {
                let (len, start) = self.length(at, low)?;
                let refs = self.slice(start, len.saturating_mul(2 * self.ref_size))?;
                let (keys, values) = refs.split_at(len * self.ref_size);
                let mut map = Map::new();
                for (k, v) in keys.chunks(self.ref_size).zip(values.chunks(self.ref_size)) {
                    let key = match self.object(uint(k) as usize, depth + 1)? {
                        Value::String(s) => s,
                        other => other.to_string(),
                    };
                    map.insert(key, self.object(uint(v) as usize, depth + 1)?);
                }
                Value::Object(map)
            }
            _ => bail!("属性列表里有读不懂的对象"),
        })
    }
}

/// The value a binary property list holds.
pub fn parse(buf: &[u8]) -> Result<Value> {
    if buf.len() < 40 || &buf[..8] != b"bplist00" {
        bail!("不是二进制属性列表");
    }
    let trailer = &buf[buf.len() - 32..];
    let offset_size = trailer[6] as usize;
    let ref_size = trailer[7] as usize;
    let count = uint(&trailer[8..16]) as usize;
    let top = uint(&trailer[16..24]) as usize;
    let table = uint(&trailer[24..32]) as usize;
    if !(1..=8).contains(&offset_size) || !(1..=8).contains(&ref_size) || count > buf.len() {
        bail!("属性列表的尾部读不懂");
    }
    let Some(raw) = buf.get(table..table.saturating_add(count.saturating_mul(offset_size))) else {
        bail!("属性列表的偏移表被截断");
    };
    let offsets = raw.chunks(offset_size).map(|c| uint(c) as usize).collect();
    Reader { buf, offsets, ref_size }.object(top, 0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A binary property list of a dictionary of strings and one nested dictionary, written by
    /// hand the way macOS writes them, for tests.
    pub(crate) fn notification(app: &str, title: &str, body: &str, thread: Option<&str>) -> Vec<u8> {
        // Objects: 0 root dict {app, req}, 1 "app", 2 app, 3 "req", 4 req dict {titl, body[, thre]},
        // 5 "titl", 6 title, 7 "body", 8 body[, 9 "thre", 10 thread].
        fn string(s: &str) -> Vec<u8> {
            if s.is_ascii() {
                let mut out = vec![];
                if s.len() < 15 {
                    out.push(0x50 | s.len() as u8);
                } else {
                    out.extend([0x5F, 0x11]);
                    out.extend((s.len() as u16).to_be_bytes());
                }
                out.extend(s.as_bytes());
                out
            } else {
                let units: Vec<u16> = s.encode_utf16().collect();
                let mut out = vec![];
                if units.len() < 15 {
                    out.push(0x60 | units.len() as u8);
                } else {
                    out.extend([0x6F, 0x11]);
                    out.extend((units.len() as u16).to_be_bytes());
                }
                for u in units {
                    out.extend(u.to_be_bytes());
                }
                out
            }
        }
        let req = match thread {
            Some(_) => vec![0xD3, 5, 7, 9, 6, 8, 10],
            None => vec![0xD2, 5, 7, 6, 8],
        };
        let mut objects: Vec<Vec<u8>> = vec![
            vec![0xD2, 1, 3, 2, 4],
            string("app"),
            string(app),
            string("req"),
            req,
            string("titl"),
            string(title),
            string("body"),
            string(body),
        ];
        if let Some(t) = thread {
            objects.extend([string("thre"), string(t)]);
        }
        let mut buf = b"bplist00".to_vec();
        let mut offsets = vec![];
        for o in &objects {
            offsets.push(buf.len() as u16);
            buf.extend(o);
        }
        let table = buf.len() as u64;
        for o in &offsets {
            buf.extend(o.to_be_bytes());
        }
        buf.extend([0, 0, 0, 0, 0, 0, 2, 1]);
        buf.extend((objects.len() as u64).to_be_bytes());
        buf.extend(0u64.to_be_bytes());
        buf.extend(table.to_be_bytes());
        buf
    }

    #[test]
    fn reads_a_notification() {
        let v = parse(&notification(
            "com.tinyspeck.slackmacgap",
            "王总",
            "明天上午十点开会，记得带上季度报表的打印版",
            Some("t-9"),
        ))
        .unwrap();
        assert_eq!(v["app"], "com.tinyspeck.slackmacgap");
        assert_eq!(v["req"]["titl"], "王总");
        assert_eq!(v["req"]["body"], "明天上午十点开会，记得带上季度报表的打印版");
        assert_eq!(v["req"]["thre"], "t-9");
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        assert!(parse(b"not a plist").is_err());
        let mut cut = notification("a", "b", "c", None);
        cut.truncate(30);
        assert!(parse(&cut).is_err());
        let mut bad = notification("a", "b", "c", None);
        let n = bad.len();
        bad[n - 1] = 0xFF;
        assert!(parse(&bad).is_err());
    }
}
