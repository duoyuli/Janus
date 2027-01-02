//! Plain text: UTF-8, UTF-16 that says so, and otherwise GB18030, which Windows in Chinese writes.

use crate::Why;
use crate::out::Out;
use encoding_rs::{Encoding, GB18030};
use std::borrow::Cow;

pub fn text(bytes: &[u8], out: &mut Out) -> Result<(), Why> {
    let text = decoded(bytes).ok_or(Why::Unknown)?;
    // Terminal colours and form feeds are in texts; the rest is in programs and recordings.
    if text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\x0c' | '\x1b' | '\x08' | '\u{85}')) {
        return Err(Why::Unknown);
    }
    out.push(&text.replace("\r\n", "\n"));
    Ok(())
}

/// `bytes` as text, when every one of them fits an encoding.
pub fn decoded(bytes: &[u8]) -> Option<Cow<'_, str>> {
    if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        return Some(encoding.decode_with_bom_removal(bytes).0);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Some(text.into());
    }
    GB18030.decode_without_bom_handling_and_without_replacement(bytes)
}
