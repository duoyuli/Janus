//! Workbooks: each sheet under its name, a row a line, its cells apart by tabs.

use crate::Why;
use crate::out::Out;
use calamine::{Data, DataRef, DataType, Ods, OdsError, Reader, SheetType, Xls, XlsError, Xlsb, Xlsx, XlsxError};
use std::io::Cursor;

/// Cells far to the right of the last one are not kept in their column past this many.
const GAP: u32 = 50;

/// A workbook as Excel writes it since 2007.
pub fn text(bytes: &[u8], out: &mut Out) -> Result<(), Why> {
    let mut book = Xlsx::new(Cursor::new(bytes)).map_err(|e| match e {
        XlsxError::Password => Why::Locked,
        _ => Why::Broken,
    })?;
    for name in names(&book) {
        if out.full() {
            break;
        }
        out.over(&name);
        // Cell by cell: one stray cell in the last row would make the whole sheet as large as it can be.
        let Ok(mut cells) = book.worksheet_cells_reader(&name) else {
            out.miss();
            continue;
        };
        let mut at = At::default();
        while !out.full() {
            let c = match cells.next_cell() {
                Ok(Some(c)) => c,
                Ok(None) => break,
                // Where it goes on is not known: the other sheets are read.
                Err(_) => {
                    out.miss();
                    break;
                }
            };
            let (row, col) = c.get_position();
            at.cell(row, col, c.get_value(), out);
        }
    }
    Ok(())
}

pub fn binary(bytes: &[u8], out: &mut Out) -> Result<(), Why> {
    sheets(Xlsb::new(Cursor::new(bytes)).map_err(|_| Why::Broken)?, out)
}

pub fn open_document(bytes: &[u8], out: &mut Out) -> Result<(), Why> {
    let book = Ods::new(Cursor::new(bytes)).map_err(|e| match e {
        OdsError::Password => Why::Locked,
        _ => Why::Broken,
    })?;
    sheets(book, out)
}

/// A file in the container of Office before 2007: a workbook, or what is not read here.
pub fn old(bytes: &[u8], out: &mut Out) -> Result<(), Why> {
    // Its directory names its parts in UTF-16. A new document with a password is one of these too.
    let has = |name: &str| {
        let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes.windows(wide.len()).any(|w| w == wide)
    };
    if has("EncryptedPackage") {
        return Err(Why::Locked);
    }
    if has("WordDocument") || has("PowerPoint Document") {
        return Err(Why::OldOffice);
    }
    if !has("Workbook") && !has("Book") {
        return Err(Why::Unknown);
    }
    let book = Xls::new(Cursor::new(bytes)).map_err(|e| match e {
        XlsError::Password => Why::Locked,
        _ => Why::Broken,
    })?;
    sheets(book, out)
}

/// The sheets with cells in them: a chart can be one of its own.
fn names<'a>(book: &impl Reader<Cursor<&'a [u8]>>) -> Vec<String> {
    let sheets = book.sheets_metadata().iter();
    sheets.filter(|s| !matches!(s.typ, SheetType::ChartSheet | SheetType::Vba)).map(|s| s.name.clone()).collect()
}

fn sheets<'a>(mut book: impl Reader<Cursor<&'a [u8]>>, out: &mut Out) -> Result<(), Why> {
    for name in names(&book) {
        if out.full() {
            break;
        }
        out.over(&name);
        match book.worksheet_range(&name) {
            Ok(range) => rows(&range, out),
            Err(_) => out.miss(),
        }
    }
    Ok(())
}

fn rows(range: &calamine::Range<Data>, out: &mut Out) {
    let mut at = At::default();
    // Counted from the first cell with something in it.
    let (top, left) = range.start().unwrap_or_default();
    for (row, col, value) in range.used_cells() {
        if out.full() {
            return;
        }
        at.cell(top + row as u32, left + col as u32, value, out);
    }
}

/// The cell written last.
#[derive(Default)]
struct At(Option<(u32, u32)>);

impl At {
    fn cell(&mut self, row: u32, col: u32, value: &impl Shown, out: &mut Out) {
        let text = value.shown();
        if text.is_empty() {
            return;
        }
        let gap = match self.0 {
            Some((r, c)) if r == row => col.saturating_sub(c),
            _ => {
                out.line();
                col
            }
        };
        out.push(&"\t".repeat(gap.min(GAP) as usize));
        // A row stays a line.
        out.push(&text.replace(['\n', '\r', '\t'], " "));
        self.0 = Some((row, col));
    }
}

trait Shown {
    fn shown(&self) -> String;
}

fn shown(v: &(impl DataType + std::fmt::Display)) -> String {
    let when = v.get_datetime();
    match when {
        Some(d) if d.is_datetime() => {
            let (y, mo, day, h, mi, s, _) = d.to_ymd_hms_milli();
            let date = format!("{y:04}-{mo:02}-{day:02}");
            match (d.as_f64() < 1.0, h, mi, s) {
                // A time of no day.
                (true, ..) => format!("{h:02}:{mi:02}:{s:02}"),
                (_, 0, 0, 0) => date,
                _ => format!("{date} {h:02}:{mi:02}:{s:02}"),
            }
        }
        _ => v.to_string(),
    }
}

impl Shown for Data {
    fn shown(&self) -> String {
        shown(self)
    }
}

impl Shown for DataRef<'_> {
    fn shown(&self) -> String {
        shown(&Data::from(self.clone()))
    }
}
