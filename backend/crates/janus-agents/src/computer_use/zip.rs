//! As much of the zip format as taking one folder out of a zip needs, when only the folder's stretch
//! of the file is at hand: where the directory is, what it lists, and unpacking entries.

use anyhow::{Context, Result, bail};
use std::io::Read;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

/// The end of a zip that is sure to hold the record of where its directory is: the record, the longest
/// comment after it and, before it, the larger record a package of Windows has as well (`BIG`).
pub const END_AT_MOST: u64 = 22 + 0xffff + BIG + 20;

/// How long the record is that says where the directory of a large zip is (zip64).
const BIG: u64 = 56;

/// The most one entry may unpack to: a zip that says more is not the program Janus knows.
const LARGEST: u64 = 300 << 20;

/// A file, folder or link in a zip.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    /// Where its own header starts in the zip.
    pub at: u64,
    method: u16,
    crc: u32,
    packed: u64,
    size: u64,
    /// Its Unix mode: what it is, and who may read, write and run it.
    mode: u32,
}

impl Entry {
    /// The same entry under another name, to unpack it as.
    pub fn called(&self, name: String) -> Entry {
        Entry { name, ..self.clone() }
    }
}

fn u16_at(b: &[u8], at: usize) -> Result<u16> {
    let v = b.get(at..at + 2).context("压缩包不完整")?;
    Ok(u16::from_le_bytes([v[0], v[1]]))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    let v = b.get(at..at + 4).context("压缩包不完整")?;
    Ok(u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
}

fn u64_at(b: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from(u32_at(b, at)?) | u64::from(u32_at(b, at + 4)?) << 32)
}

/// Where the directory is in the zip whose end is `tail`.
pub fn directory(tail: &[u8]) -> Result<Range<u64>> {
    let end = tail.windows(4).rposition(|w| w == b"PK\x05\x06").context("下载的文件不是压缩包")?;
    let (size, at) = (u32_at(tail, end + 12)?, u32_at(tail, end + 16)?);
    let (size, at) = if at == u32::MAX || size == u32::MAX {
        // Said by the larger record instead, which Windows' packages have whatever their size.
        let big = tail[..end].windows(4).rposition(|w| w == b"PK\x06\x06").context("压缩包的格式不认识")?;
        (u64_at(tail, big + 40)?, u64_at(tail, big + 48)?)
    } else {
        (size.into(), at.into())
    };
    Ok(at..at.checked_add(size).context("压缩包的格式不认识")?)
}

/// What the directory lists.
pub fn entries(directory: &[u8]) -> Result<Vec<Entry>> {
    let mut out = vec![];
    let mut at = 0;
    while at < directory.len() {
        let e = &directory[at..];
        if !e.starts_with(b"PK\x01\x02") {
            bail!("压缩包的目录看不懂");
        }
        let (name, extra, comment) = (u16_at(e, 28)?, u16_at(e, 30)?, u16_at(e, 32)?);
        let name = e.get(46..46 + usize::from(name)).context("压缩包不完整")?;
        out.push(Entry {
            name: String::from_utf8(name.to_vec()).context("压缩包里有看不懂的文件名")?,
            at: u32_at(e, 42)?.into(),
            method: u16_at(e, 10)?,
            crc: u32_at(e, 16)?,
            packed: u32_at(e, 20)?.into(),
            size: u32_at(e, 24)?.into(),
            mode: u32_at(e, 38)? >> 16,
        });
        at += 46 + name.len() + usize::from(extra) + usize::from(comment);
    }
    Ok(out)
}

/// Unpack `entries` into the folder `into`, out of `data`, the zip's bytes from `start` on. Links
/// are made last, so nothing is written through one.
pub fn unpack(entries: &[Entry], data: &[u8], start: u64, into: &Path) -> Result<()> {
    let mut links = vec![];
    for e in entries {
        let path = into.join(inside(&e.name)?);
        if e.name.ends_with('/') {
            std::fs::create_dir_all(&path)?;
            continue;
        }
        std::fs::create_dir_all(path.parent().context("压缩包里有看不懂的文件名")?)?;
        let body = body(e, data, start)?;
        if e.mode & 0o170000 == 0o120000 {
            let to = String::from_utf8(body).context("压缩包里有看不懂的链接")?;
            links.push((inside(&to)?, path));
            continue;
        }
        std::fs::write(&path, body)?;
        janus_base::sys::keep_mode(&path, e.mode & 0o755 | 0o600)?;
    }
    for (to, path) in links {
        janus_base::sys::link(to, path)?;
    }
    Ok(())
}

/// `name` as a path that stays inside the folder it is in.
fn inside(name: &str) -> Result<PathBuf> {
    let path = Path::new(name);
    let plain =
        !name.is_empty() && !name.contains('\0') && path.components().all(|c| matches!(c, Component::Normal(_)));
    if !plain {
        bail!("压缩包里有不该有的路径");
    }
    Ok(path.to_path_buf())
}

/// An entry's content, unpacked and checked against its checksum.
fn body(e: &Entry, data: &[u8], start: u64) -> Result<Vec<u8>> {
    let head = usize::try_from(e.at.checked_sub(start).context("压缩包不完整")?)?;
    let own = data.get(head..).context("压缩包不完整")?;
    if !own.starts_with(b"PK\x03\x04") || e.size > LARGEST {
        bail!("压缩包看不懂");
    }
    let from = 30 + usize::from(u16_at(own, 26)?) + usize::from(u16_at(own, 28)?);
    let packed = own.get(from..from + usize::try_from(e.packed)?).context("压缩包不完整")?;
    let out = match e.method {
        0 => packed.to_vec(),
        8 => {
            let mut out = vec![];
            flate2::read::DeflateDecoder::new(packed).take(e.size + 1).read_to_end(&mut out)?;
            out
        }
        _ => bail!("压缩包的格式不认识"),
    };
    let mut crc = flate2::Crc::new();
    crc.update(&out);
    if out.len() as u64 != e.size || crc.sum() != e.crc {
        bail!("下载的内容和压缩包里记的不一致");
    }
    Ok(out)
}

/// Writing a small zip, for tests.
#[cfg(test)]
pub mod testkit {
    use std::io::Write;

    /// A zip of `files`: name, mode and content, one deflated and the next stored in turn.
    pub fn zip(files: &[(&str, u32, &[u8])]) -> Vec<u8> {
        let (mut out, mut directory) = (vec![], vec![]);
        for (n, (name, mode, body)) in files.iter().enumerate() {
            let mut crc = flate2::Crc::new();
            crc.update(body);
            let mut packer = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
            packer.write_all(body).unwrap();
            let (method, packed) = if n % 2 == 0 { (8u16, packer.finish().unwrap()) } else { (0u16, body.to_vec()) };
            let at = out.len() as u32;
            // What both headers say of it, from the version it needs to its name's length.
            let mut said = vec![20, 0, 0, 0];
            said.extend(method.to_le_bytes());
            said.extend([0; 4]);
            said.extend(crc.sum().to_le_bytes());
            said.extend((packed.len() as u32).to_le_bytes());
            said.extend((body.len() as u32).to_le_bytes());
            said.extend((name.len() as u16).to_le_bytes());
            out.extend(b"PK\x03\x04");
            out.extend(&said);
            // Extra data only the entry's own header has, as Finder's zips do.
            out.extend(4u16.to_le_bytes());
            out.extend(name.as_bytes());
            out.extend([0; 4]);
            out.extend(packed);
            directory.extend(b"PK\x01\x02\x14\x03");
            directory.extend(&said);
            directory.extend([0; 8]);
            directory.extend((mode << 16).to_le_bytes());
            directory.extend(at.to_le_bytes());
            directory.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        let size = directory.len() as u32;
        out.extend(directory);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend([(files.len() as u16).to_le_bytes(), (files.len() as u16).to_le_bytes()].concat());
        out.extend(size.to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0; 2]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::sys::Os;

    fn read(zip: &[u8], into: &Path) -> Result<()> {
        let at = directory(zip)?;
        unpack(&entries(&zip[at.start as usize..at.end as usize])?, zip, 0, into)
    }

    /// Where a large zip's directory is, is read from the record before the usual one, which then says
    /// nothing; one that has neither is refused.
    #[test]
    fn a_large_zips_directory_is_found() {
        let numbers = |n: &[u64]| n.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
        let usual = [&b"PK\x05\x06\0\0\0\0"[..], &[0xff; 12], &[0; 2]].concat();
        let big =
            [&b"PK\x06\x06"[..], &numbers(&[44]), &[45, 0, 45, 0], &[0; 8], &numbers(&[2, 2, 300, 5 << 32])].concat();
        assert_eq!(big.len() as u64, BIG);
        let tail = [&b"what is packed"[..], &big, b"PK\x06\x07", &[0; 16], &usual].concat();
        assert_eq!(directory(&tail).unwrap(), (5 << 32)..(5 << 32) + 300);
        assert!(directory(&usual).is_err());
    }

    /// Files come out as they went in, with who may run them, folders and links too.
    #[test]
    fn what_was_packed_comes_out() {
        let dir = janus_base::testkit::scratch::dir("zip-unpack");
        let long = "again ".repeat(500);
        let zip = testkit::zip(&[
            ("a/run", 0o100755, long.as_bytes()),
            ("a/plain", 0o100644, b"kept as it is"),
            ("a/empty/", 0o040755, b""),
            ("a/link", 0o120755, b"plain"),
        ]);
        read(&zip, &dir).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a/run")).unwrap(), long);
        let runs = |name: &str| janus_base::sys::is_executable(&std::fs::metadata(dir.join(name)).unwrap());
        // On Windows nothing in a file says that it is a program.
        assert_eq!((runs("a/run"), runs("a/plain")), (Os::HERE == Os::Macos, false));
        assert_eq!(std::fs::read_to_string(dir.join("a/link")).unwrap(), "kept as it is");
        assert!(dir.join("a/empty").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Nothing is written outside the folder, and a damaged file is noticed.
    #[test]
    fn what_reaches_outside_or_is_damaged_is_refused() {
        let dir = janus_base::testkit::scratch::dir("zip-refused");
        let into = dir.join("into");
        for name in ["../out", "/out", "a/../../out"] {
            assert!(read(&testkit::zip(&[(name, 0o100644, b"x")]), &into).is_err(), "{name}");
        }
        assert!(read(&testkit::zip(&[("a", 0o120755, b"../../out")]), &into).is_err(), "a link out of the folder");
        assert!(!dir.join("out").exists());
        let mut damaged = testkit::zip(&[("x", 0o100644, b""), ("a", 0o100644, b"what it says")]);
        let at = damaged.windows(4).position(|w| w == b"what").unwrap();
        damaged[at] = b'W';
        assert!(read(&damaged, &into).unwrap_err().to_string().contains("不一致"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
