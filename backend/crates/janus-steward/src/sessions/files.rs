//! Reading a session's file: whole lines from where the last read stopped, a part at a time, and
//! whether it is still the file that was read.

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// How much of a file one read takes.
const PART: u64 = 1024 * 1024;
/// The longest line read. A request to a model is no longer than this, so nothing the person sent is
/// left out; a longer one is a tool's output.
const LINE: usize = 32 * 1024 * 1024;
/// How much of each end of what was read tells whether it is still the same.
const END: u64 = 4096;

/// Some lines of a file, each with where it begins.
pub(crate) struct Lines {
    pub lines: Vec<(i64, Vec<u8>)>,
    /// Where the next read goes on.
    pub to: i64,
    /// Nothing more is there now.
    pub ended: bool,
}

/// The lines of `path` from byte `from` on, `PART` of them. A last line still being written waits for the
/// next read; one longer than `LINE` is passed over.
pub(crate) fn lines(path: &Path, from: i64) -> Result<Lines> {
    let mut file = File::open(path).context("打不开")?;
    file.seek(SeekFrom::Start(from as u64))?;
    let mut file = BufReader::with_capacity(256 * 1024, file);
    let mut out = Lines { lines: vec![], to: from, ended: false };
    while ((out.to - from) as u64) < PART {
        let Some((line, taken, whole)) = line(&mut file)? else {
            out.ended = true;
            break;
        };
        // A line with no end yet is whole when it reads: some records end without one.
        if !whole && serde_json::from_slice::<serde_json::Value>(&line).is_err() {
            out.ended = true;
            break;
        }
        if !line.is_empty() {
            out.lines.push((out.to, line));
        }
        out.to += taken as i64;
    }
    Ok(out)
}

/// The next line without its end, how many bytes it took, and whether its end was there; none at the
/// end of the file. A line longer than `LINE` comes back empty.
fn line(file: &mut impl BufRead) -> Result<Option<(Vec<u8>, usize, bool)>> {
    let (mut line, mut taken, mut long) = (vec![], 0, false);
    loop {
        let got = file.fill_buf()?;
        if got.is_empty() {
            return Ok((taken > 0).then_some((line, taken, false)));
        }
        let end = got.iter().position(|b| *b == b'\n');
        let part = &got[..end.unwrap_or(got.len())];
        long |= line.len() + part.len() > LINE;
        if long {
            line = vec![];
        } else {
            line.extend_from_slice(part);
        }
        let n = end.map_or(got.len(), |e| e + 1);
        taken += n;
        file.consume(n);
        if end.is_some() {
            return Ok(Some((line, taken, true)));
        }
    }
}

/// The line of `path` that begins at `from`.
pub(super) fn line_at(path: &Path, from: i64) -> Result<Vec<u8>> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(from as u64))?;
    Ok(line(&mut BufReader::new(file))?.context("没有这一行")?.0)
}

/// What `path` holds up to byte `to`, in short: a file written anew or cut has another. Of both ends
/// only, so a long file costs no more than a short one.
pub(super) fn mark(path: &Path, to: i64) -> Result<String> {
    let mut file = File::open(path).context("打不开")?;
    let to = to as u64;
    let end = END.min(to);
    let mut hash = Sha256::new();
    for from in [0, to - end] {
        let mut part = vec![0; end as usize];
        file.seek(SeekFrom::Start(from))?;
        file.read_exact(&mut part)?;
        hash.update(&part);
    }
    Ok(janus_base::util::hex(&hash.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn read(path: &Path, from: i64) -> (Vec<(i64, String)>, i64, bool) {
        let l = lines(path, from).unwrap();
        (l.lines.into_iter().map(|(at, l)| (at, String::from_utf8(l).unwrap())).collect(), l.to, l.ended)
    }

    /// A line half written waits until it is whole, then is read once.
    #[test]
    fn a_line_being_written_is_read_once_it_is_whole() {
        let d = janus_base::testkit::scratch::dir("session-lines");
        let path = d.join("s.jsonl");
        std::fs::write(&path, "{\"a\":1}\n\n{\"b\":").unwrap();
        assert_eq!(read(&path, 0), (vec![(0, "{\"a\":1}".into())], 9, true));
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"2}\n").unwrap();
        assert_eq!(read(&path, 9), (vec![(9, "{\"b\":2}".into())], 17, true));
        assert_eq!(read(&path, 17), (vec![], 17, true));
        // The last one without its end, but whole.
        std::fs::write(&path, "{\"a\":1}").unwrap();
        assert_eq!(read(&path, 0), (vec![(0, "{\"a\":1}".into())], 7, true));
    }

    /// One line longer than any request is passed over; those around it are read.
    #[test]
    fn a_line_too_long_is_passed_over() {
        let d = janus_base::testkit::scratch::dir("session-long-line");
        let path = d.join("s.jsonl");
        let long = "x".repeat(LINE + 1);
        std::fs::write(&path, format!("{{\"a\":1}}\n\"{long}\"\n{{\"b\":2}}\n")).unwrap();
        let (first, to, ended) = read(&path, 0);
        assert_eq!((first, ended), (vec![(0, "{\"a\":1}".into())], false));
        let (then, _, ended) = read(&path, to);
        assert_eq!(then.into_iter().map(|l| l.1).collect::<Vec<_>>(), ["{\"b\":2}"]);
        assert!(ended);
    }

    #[test]
    fn a_file_written_anew_has_another_mark() {
        let d = janus_base::testkit::scratch::dir("session-mark");
        let path = d.join("s.jsonl");
        std::fs::write(&path, "one\ntwo\n").unwrap();
        let was = mark(&path, 8).unwrap();
        std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
        assert_eq!(mark(&path, 8).unwrap(), was, "only added to");
        std::fs::write(&path, "One\ntwo\nthree\n").unwrap();
        assert_ne!(mark(&path, 8).unwrap(), was);
        std::fs::write(&path, "one\n").unwrap();
        assert!(mark(&path, 8).is_err(), "cut");
    }
}
