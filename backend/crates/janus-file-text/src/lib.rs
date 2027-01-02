//! The text of a file somebody sent: Word, Excel, PowerPoint and PDF, plain text in the encodings in
//! use, and for an archive the list of what is in it. Nothing in a file is run, and nothing of an
//! archive is unpacked to disk.
//!
//! Whoever sent it chose every byte, and these formats are read by large parsers, so each file is read
//! in a process of its own: the program `janus-file-text` this package builds (`helper`), which is
//! given the open file as its stdin and nothing else, not even where it is, and has a limit to its
//! memory (`main.rs`) and its time. One that crashes, hangs or unpacks without end costs that one file
//! its text (`read`).

mod archive;
mod office;
mod out;
mod pdf;
mod plain;
mod sheet;
pub mod testkit;

use anyhow::{Context, Result};
use janus_base::process::StartAsync;
use out::Out;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

/// The helper's program: installed beside the service, built beside the tests (`testkit`).
pub const EXE: &str = "janus-file-text";

/// The helper's file: on Windows a program's name ends with `.exe`.
pub fn file_name() -> String {
    format!("{EXE}{}", std::env::consts::EXE_SUFFIX)
}

/// How much text of one file is kept, in bytes: some 700,000 Chinese characters, a few books.
pub const MAX_TEXT: usize = 2 << 20;
/// How long the helper goes on before it gives what it has.
const WAIT: Duration = Duration::from_secs(15);
/// How much longer it gets before it is ended: a page or a sheet that takes long is not interrupted.
const GRACE: Duration = Duration::from_secs(5);

/// What reading a file came to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    /// Its text; `cut` when that is not all of it: there is more than is kept, or some could not be read.
    Text {
        text: String,
        cut: bool,
    },
    /// What an archive lists, a line each.
    Listing {
        text: String,
        cut: bool,
    },
    Nothing(Why),
}

/// Why there is no text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// It wants a password.
    Locked,
    /// A PDF of pictures: a scan.
    Pictures,
    /// Word or PowerPoint as before 2007, which nothing here reads.
    OldOffice,
    /// No format known here: a picture, a program, a recording.
    Unknown,
    /// Nothing of it was read by the time there is for it: there may be text.
    Slow,
    /// It says it is one of these, and can't be read as one: damaged, or past the limits.
    Broken,
}

/// Read `file` in the helper (`exe`, the program `EXE`). An error only when the helper could not be
/// started, which says nothing about the file.
pub async fn read(exe: &Path, file: std::fs::File) -> Result<Reading> {
    let mut child = tokio::process::Command::new(exe)
        .env_clear()
        .stdin(std::process::Stdio::from(file))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .start()
        .with_context(|| format!("启动不了 {EXE}"))?;
    let stdout = child.stdout.take().context("没有输出")?;
    let said = async move {
        let mut said = vec![];
        // As JSON a character can take six times its bytes.
        stdout.take(6 * MAX_TEXT as u64 + 1024).read_to_end(&mut said).await.ok()?;
        serde_json::from_slice(&said).ok()
    };
    let said = tokio::time::timeout(WAIT + GRACE, said).await;
    let _ = child.kill().await;
    let why = if said.is_err() { Why::Slow } else { Why::Broken };
    Ok(said.ok().flatten().unwrap_or(Reading::Nothing(why)))
}

/// The helper (`janus-file-text`): reads the file on its stdin and writes what it came to.
pub fn helper() -> i32 {
    let mut bytes = vec![];
    if std::io::stdin().lock().read_to_end(&mut bytes).is_err() {
        return 1;
    }
    let reading = reading(bytes, Instant::now() + WAIT);
    i32::from(serde_json::to_writer(std::io::stdout().lock(), &reading).is_err())
}

/// What the file of `bytes` says, told from its content and never its name.
fn reading(bytes: Vec<u8>, until: Instant) -> Reading {
    let mut out = Out::new(MAX_TEXT, until);
    let head = &bytes[..bytes.len().min(1024)];
    let came = if head.windows(5).any(|w| w == b"%PDF-") {
        pdf::text(bytes, &mut out)
    } else if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        match archive::kind(&bytes) {
            Ok(archive::Kind::Word) => office::word(&bytes, &mut out),
            Ok(archive::Kind::Slides) => office::slides(&bytes, &mut out),
            Ok(archive::Kind::Sheet) => sheet::text(&bytes, &mut out),
            Ok(archive::Kind::BinarySheet) => sheet::binary(&bytes, &mut out),
            Ok(archive::Kind::OpenSheet) => sheet::open_document(&bytes, &mut out),
            Ok(archive::Kind::Archive) => {
                return match archive::list(&bytes, &mut out) {
                    Ok(()) => {
                        let (text, cut) = out.done();
                        Reading::Listing { text, cut }
                    }
                    Err(why) => Reading::Nothing(why),
                };
            }
            Err(why) => Err(why),
        }
    } else if head.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") {
        sheet::old(&bytes, &mut out)
    } else {
        plain::text(&bytes, &mut out)
    };
    match came {
        // Damaged somewhere: what was read before that is text all the same.
        Err(Why::Broken) if out.said() => out.miss(),
        Err(why) => return Reading::Nothing(why),
        Ok(()) if out.said() => {}
        Ok(()) if out.missed() => return Reading::Nothing(Why::Broken),
        Ok(()) if out.full() => return Reading::Nothing(Why::Slow),
        Ok(()) => {}
    }
    let (text, cut) = out.done();
    Reading::Text { text, cut }
}

#[cfg(test)]
mod tests;
