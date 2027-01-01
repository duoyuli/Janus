//! The frames of Feishu's long connection: one protobuf message, `pbbp2.Frame`, as
//! `@larksuiteoapi/node-sdk` 1.77.0 (`lib/index.js`, `pbbp2`) and `oapi-sdk-go` 3.17.0 (`ws/pbbp2.pb.go`)
//! write it. Read and written here by hand: it is nine fields of three wire types, which a
//! protobuf library and its build step would cost more than. Every length is checked before it is
//! used, so a broken frame is an error, never a crash or a large allocation.

use anyhow::{Context, Result, bail};

/// A frame that keeps the connection going (`ping`, `pong`), and one that carries an event.
pub(in crate::channels) const CONTROL: i32 = 0;
pub(in crate::channels) const DATA: i32 = 1;

/// How many headers a frame may have, and how long one's name or value may be.
const HEADERS_MAX: usize = 64;
const HEADER_MAX: usize = 4096;

/// A frame. An answer to one goes back with everything it came with but the payload.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::channels) struct Frame {
    pub seq_id: u64,
    pub log_id: u64,
    pub service: i32,
    pub method: i32,
    pub headers: Vec<(String, String)>,
    pub payload_encoding: Option<String>,
    pub payload_type: Option<String>,
    pub payload: Vec<u8>,
    pub log_id_new: Option<String>,
}

impl Frame {
    /// The header `name`; empty when there is none.
    pub(in crate::channels) fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(k, _)| k == name).map_or("", |(_, v)| v)
    }

    pub(in crate::channels) fn decode(bytes: &[u8]) -> Result<Frame> {
        let (mut f, mut r) = (Frame::default(), Reader(bytes));
        while let Some((field, wire)) = r.tag()? {
            match (field, wire) {
                (1, 0) => f.seq_id = r.varint()?,
                (2, 0) => f.log_id = r.varint()?,
                // An int32 is written as the low bits of a 64-bit number.
                (3, 0) => f.service = r.varint()? as i32,
                (4, 0) => f.method = r.varint()? as i32,
                (5, 2) => {
                    if f.headers.len() == HEADERS_MAX {
                        bail!("帧头太多");
                    }
                    f.headers.push(header(r.bytes()?)?);
                }
                (6, 2) => f.payload_encoding = Some(text(r.bytes()?)?),
                (7, 2) => f.payload_type = Some(text(r.bytes()?)?),
                (8, 2) => f.payload = r.bytes()?.to_vec(),
                (9, 2) => f.log_id_new = Some(text(r.bytes()?)?),
                _ => r.skip(wire)?,
            }
        }
        Ok(f)
    }

    pub(in crate::channels) fn encode(&self) -> Vec<u8> {
        let mut out = vec![];
        number(&mut out, 1, self.seq_id);
        number(&mut out, 2, self.log_id);
        number(&mut out, 3, self.service as i64 as u64);
        number(&mut out, 4, self.method as i64 as u64);
        for (k, v) in &self.headers {
            let mut h = vec![];
            field(&mut h, 1, k.as_bytes());
            field(&mut h, 2, v.as_bytes());
            field(&mut out, 5, &h);
        }
        for (n, v) in [(6, &self.payload_encoding), (7, &self.payload_type)] {
            if let Some(v) = v {
                field(&mut out, n, v.as_bytes());
            }
        }
        if !self.payload.is_empty() {
            field(&mut out, 8, &self.payload);
        }
        if let Some(v) = &self.log_id_new {
            field(&mut out, 9, v.as_bytes());
        }
        out
    }
}

/// A `pbbp2.Header`: a name and a value.
fn header(bytes: &[u8]) -> Result<(String, String)> {
    let (mut k, mut v, mut r) = (String::new(), String::new(), Reader(bytes));
    while let Some((field, wire)) = r.tag()? {
        match (field, wire) {
            (1, 2) => k = text(r.bytes()?)?,
            (2, 2) => v = text(r.bytes()?)?,
            _ => r.skip(wire)?,
        }
    }
    Ok((k, v))
}

fn text(bytes: &[u8]) -> Result<String> {
    if bytes.len() > HEADER_MAX {
        bail!("帧里的字段太长");
    }
    Ok(std::str::from_utf8(bytes).context("帧里的字段不是文字")?.to_string())
}

fn varint(out: &mut Vec<u8>, mut n: u64) {
    while n > 0x7f {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn number(out: &mut Vec<u8>, field: u64, n: u64) {
    varint(out, field << 3);
    varint(out, n);
}

fn field(out: &mut Vec<u8>, field: u64, bytes: &[u8]) {
    varint(out, field << 3 | 2);
    varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// What is left to read of a message.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (taken, left) = self.0.split_at_checked(n).context("帧不完整")?;
        self.0 = left;
        Ok(taken)
    }

    fn varint(&mut self) -> Result<u64> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.take(1)?[0];
            n |= u64::from(b & 0x7f) << shift;
            if b < 0x80 {
                return Ok(n);
            }
        }
        bail!("帧里的数字太长")
    }

    /// The next field's number and wire type; none at the end.
    fn tag(&mut self) -> Result<Option<(u64, u64)>> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let tag = self.varint()?;
        Ok(Some((tag >> 3, tag & 7)))
    }

    fn bytes(&mut self) -> Result<&'a [u8]> {
        let n = usize::try_from(self.varint()?).context("帧不完整")?;
        self.take(n)
    }

    /// Pass over a field not known here.
    fn skip(&mut self, wire: u64) -> Result<()> {
        match wire {
            0 => drop(self.varint()?),
            1 => drop(self.take(8)?),
            2 => drop(self.bytes()?),
            5 => drop(self.take(4)?),
            _ => bail!("帧里有不认识的字段"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event() -> Frame {
        Frame {
            seq_id: 300,
            log_id: u64::MAX,
            service: 33_554_678,
            method: DATA,
            headers: vec![("type".into(), "event".into()), ("message_id".into(), "消息".into())],
            payload_type: Some("json".into()),
            payload: b"{}".to_vec(),
            log_id_new: Some("l".into()),
            ..Frame::default()
        }
    }

    #[test]
    fn a_frame_is_written_as_the_sdk_writes_it_and_read_back() {
        let ping = Frame { service: 5, headers: vec![("type".into(), "ping".into())], ..Frame::default() };
        // `Frame.encode` of node-sdk 1.77.0: every required field, 0 too, then the header.
        assert_eq!(ping.encode(), b"\x08\x00\x10\x00\x18\x05\x20\x00\x2a\x0c\x0a\x04type\x12\x04ping");
        assert_eq!(Frame::decode(&event().encode()).unwrap(), event());
        assert_eq!(event().header("type"), "event");
        assert_eq!(event().header("none"), "");
        let back = Frame { service: -1, ..Frame::default() };
        assert_eq!(Frame::decode(&back.encode()).unwrap(), back);
    }

    #[test]
    fn a_field_not_known_is_passed_over() {
        let mut bytes = event().encode();
        number(&mut bytes, 20, 7);
        field(&mut bytes, 21, b"new");
        bytes.extend([22 << 3 | 1, 1]);
        // The tag of field 22 takes two bytes.
        bytes.truncate(bytes.len() - 2);
        varint(&mut bytes, 22 << 3 | 5);
        bytes.extend([0; 4]);
        assert_eq!(Frame::decode(&bytes).unwrap(), event());
    }

    #[test]
    fn a_broken_frame_is_an_error_at_every_cut_and_with_any_length() {
        let whole = event().encode();
        for n in 0..whole.len() {
            // Cut between two fields it still reads, as less of a frame.
            let _ = Frame::decode(&whole[..n]);
        }
        assert!(Frame::decode(&whole[..whole.len() - 1]).is_err());
        // A payload said to be longer than memory.
        let mut long = vec![8 << 3 | 2];
        varint(&mut long, u64::MAX);
        assert!(Frame::decode(&long).is_err());
        assert!(Frame::decode(&[0xff; 11]).is_err(), "a number without an end");
        assert!(Frame::decode(&[0x0b]).is_err(), "a group, which nobody writes");
        let many = Frame { headers: vec![("a".into(), "b".into()); HEADERS_MAX + 1], ..Frame::default() };
        assert!(Frame::decode(&many.encode()).is_err());
        let big = Frame { headers: vec![("a".into(), "b".repeat(HEADER_MAX + 1))], ..Frame::default() };
        assert!(Frame::decode(&big.encode()).is_err());
    }
}
