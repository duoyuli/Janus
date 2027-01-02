//! Zip files: which of the formats built on them one is, one of its parts, and what one lists.

use crate::Why;
use crate::out::Out;
use janus_base::text::file_size;
use std::io::{Cursor, Read};
use zip::ZipArchive;
use zip::result::ZipError;

pub type Zip<'a> = ZipArchive<Cursor<&'a [u8]>>;

/// How large one part of a document may be unpacked: the text of a thousand-page book is a tenth of it.
const PART_MAX: u64 = 128 << 20;

pub enum Kind {
    Word,
    Slides,
    Sheet,
    BinarySheet,
    OpenSheet,
    Archive,
}

pub fn open(bytes: &[u8]) -> Result<Zip<'_>, Why> {
    ZipArchive::new(Cursor::new(bytes)).map_err(|_| Why::Broken)
}

pub fn kind(bytes: &[u8]) -> Result<Kind, Why> {
    let mut zip = open(bytes)?;
    let has = |name| zip.index_for_name(name).is_some();
    Ok(if has("word/document.xml") {
        Kind::Word
    } else if has("ppt/presentation.xml") {
        Kind::Slides
    } else if has("xl/workbook.xml") {
        Kind::Sheet
    } else if has("xl/workbook.bin") {
        Kind::BinarySheet
    } else if part(&mut zip, "mimetype").is_ok_and(|m| m.starts_with("application/vnd.oasis.opendocument.spreadsheet"))
    {
        Kind::OpenSheet
    } else {
        Kind::Archive
    })
}

/// The part `name` of a document, as text.
pub fn part(zip: &mut Zip, name: &str) -> Result<String, Why> {
    let file = zip.by_name(name).map_err(|e| match e {
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => Why::Locked,
        _ => Why::Broken,
    })?;
    let mut all = vec![];
    file.take(PART_MAX + 1).read_to_end(&mut all).map_err(|_| Why::Broken)?;
    if all.len() as u64 > PART_MAX {
        return Err(Why::Broken);
    }
    Ok(crate::plain::decoded(&all).ok_or(Why::Broken)?.into_owned())
}

/// The names and sizes of what is in an archive, read from its directory: nothing is unpacked, and a
/// password is not in the way.
pub fn list(bytes: &[u8], out: &mut Out) -> Result<(), Why> {
    let mut zip = open(bytes)?;
    for i in 0..zip.len() {
        if out.full() {
            break;
        }
        let Ok(f) = zip.by_index_raw(i) else { continue };
        // Windows in Chinese writes names as GBK without saying so.
        let name = crate::plain::decoded(f.name_raw()).or_else(|| f.name().ok()).unwrap_or("?".into());
        let name: String = name.chars().filter(|c| !c.is_control()).collect();
        if f.is_dir() {
            out.push(&format!("{name}\n"));
        } else {
            out.push(&format!("{name}\t{}\n", file_size(f.size())));
        }
    }
    Ok(())
}
