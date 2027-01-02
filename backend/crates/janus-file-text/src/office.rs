//! Word and PowerPoint (2007 and later): the text of a document's parts, in the order they are read.

use crate::Why;
use crate::archive::{Zip, open, part};
use crate::out::Out;
use quick_xml::Reader;
use quick_xml::events::{BytesRef, BytesStart, Event};

/// The document, then its notes and comments. One of these that is damaged costs what comes after it there.
pub fn word(bytes: &[u8], out: &mut Out) -> Result<(), Why> {
    let mut zip = open(bytes)?;
    let document = part(&mut zip, "word/document.xml")?;
    if paragraphs(&document, out).is_err() {
        out.miss();
    }
    for more in ["footnotes", "endnotes", "comments"] {
        let name = format!("word/{more}.xml");
        if zip.index_for_name(&name).is_none() {
            continue;
        }
        let mut notes = out.aside();
        if part(&mut zip, &name).and_then(|xml| paragraphs(&xml, &mut notes)).is_err() {
            notes.miss();
        }
        out.joined(&notes);
        let (notes, _) = notes.done();
        if !notes.trim().is_empty() {
            out.over(more);
            out.push(&notes);
        }
    }
    Ok(())
}

/// Each slide in the order it is shown, with the speaker's notes under it.
pub fn slides(bytes: &[u8], out: &mut Out) -> Result<(), Why> {
    let mut zip = open(bytes)?;
    let shown = part(&mut zip, "ppt/presentation.xml")?;
    let named = related(&mut zip, "ppt", "presentation.xml");
    let mut order = vec![];
    each(&shown, |e| {
        if let Event::Start(e) | Event::Empty(e) = e
            && e.local_name().as_ref() == "sldId"
            && let Some(id) = attribute(e, "r:id")
        {
            order.extend(named.iter().find(|r| r.id == id).map(|r| r.target.clone()));
        }
    })?;
    for (i, slide) in order.iter().enumerate() {
        if out.full() {
            break;
        }
        out.over(&format!("{}/{}", i + 1, order.len()));
        if part(&mut zip, slide).and_then(|xml| paragraphs(&xml, out)).is_err() {
            out.miss();
        }
        let (folder, file) = slide.rsplit_once('/').unwrap_or(("", slide));
        for r in related(&mut zip, folder, file).iter().filter(|r| r.kind.ends_with("/notesSlide")) {
            let Ok(xml) = part(&mut zip, &r.target) else {
                out.miss();
                continue;
            };
            out.line();
            out.push("(notes)\n");
            if paragraphs(&xml, out).is_err() {
                out.miss();
            }
        }
    }
    Ok(())
}

/// Another part that a part names.
struct Related {
    id: String,
    kind: String,
    target: String,
}

/// What `folder`/`file` names, from the list that stands beside it.
fn related(zip: &mut Zip, folder: &str, file: &str) -> Vec<Related> {
    let mut found = vec![];
    let Ok(xml) = part(zip, &format!("{folder}/_rels/{file}.rels")) else { return found };
    let _ = each(&xml, |e| {
        if let Event::Start(e) | Event::Empty(e) = e
            && e.local_name().as_ref() == "Relationship"
            && let (Some(id), Some(kind), Some(to)) = (attribute(e, "Id"), attribute(e, "Type"), attribute(e, "Target"))
        {
            found.push(Related { id, kind, target: within(folder, &to) });
        }
    });
    found
}

/// The part `to` names, as seen from `folder`.
fn within(folder: &str, to: &str) -> String {
    if let Some(from_top) = to.strip_prefix('/') {
        return from_top.into();
    }
    let mut at: Vec<&str> = folder.split('/').collect();
    for step in to.split('/') {
        match step {
            ".." => drop(at.pop()),
            "." => {}
            _ => at.push(step),
        }
    }
    at.join("/")
}

fn attribute(e: &BytesStart, name: &str) -> Option<String> {
    let a = e.attributes().flatten().find(|a| a.key.as_ref() == name)?;
    Some(a.value.into_owned())
}

fn each(xml: &str, mut take: impl FnMut(&Event)) -> Result<(), Why> {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event().map_err(|_| Why::Broken)? {
            Event::Eof => return Ok(()),
            e => take(&e),
        }
    }
}

/// The text of a part, a line a paragraph. Word's elements and PowerPoint's have the same names but for
/// their prefix. In a table a row is a line, its cells apart by tabs.
fn paragraphs(xml: &str, out: &mut Out) -> Result<(), Why> {
    // `t` holds what is read; a field's formula and what was deleted stand in others.
    let (mut said, mut cells, mut twice) = (false, 0usize, 0usize);
    each(xml, |e| {
        if out.full() {
            return;
        }
        match e {
            // The same again, for programs that don't know the first.
            Event::Start(e) if e.local_name().as_ref() == "Fallback" => twice += 1,
            Event::End(e) if e.local_name().as_ref() == "Fallback" => twice = twice.saturating_sub(1),
            _ if twice > 0 => {}
            Event::Start(e) => match e.local_name().as_ref() {
                "t" => said = true,
                "tc" => cells += 1,
                // PowerPoint's has how the break looks in it.
                "br" | "cr" => out.push(if cells > 0 { " " } else { "\n" }),
                _ => {}
            },
            Event::Empty(e) => match e.local_name().as_ref() {
                "tab" if e.attributes().next().is_none() => out.push("\t"),
                "br" | "cr" => out.push(if cells > 0 { " " } else { "\n" }),
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                "t" => said = false,
                "p" => out.push(if cells > 0 { " " } else { "\n" }),
                "tc" => {
                    cells = cells.saturating_sub(1);
                    out.close_up();
                    out.push("\t");
                }
                "tr" => out.push("\n"),
                _ => {}
            },
            Event::Text(t) if said => out.push(t.as_ref()),
            Event::GeneralRef(r) if said => out.push(&character(r)),
            _ => {}
        }
    })
}

/// What `&…;` stands for.
fn character(r: &BytesRef) -> String {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return c.to_string();
    }
    quick_xml::escape::resolve_xml_entity(r.as_ref()).unwrap_or_default().to_string()
}
