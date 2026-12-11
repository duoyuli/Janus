//! Images the person pastes into a goal or a message. The checks (`check`, `decode`) are also
//! the steward's, for the pictures of its conversation.
//!
//! The app sends them base64 with the goal or the message. They are stored in the run's or the
//! chat's `attachments/` (`RecordDirs::attachments`), and the text the agent receives names each one on a line of
//! its own (`[Image N] <path>`). That text is what every delivery path already carries (steering,
//! queued turns, notes for the next session, restored messages after a restart), so the images
//! travel with it. When a prompt goes out, each named attachment is added as an ACP image block if
//! the agent declares `promptCapabilities.image`; the path stays in the text either way, so an
//! agent without image input can still open the file.

// @project-doc docs/domains/20261031-run_lifecycle.md#attachments
use crate::base::layout::{Layout, RecordDirs};
use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::PathBuf;

/// At most this many images in one goal or message, each at most this large after decoding.
pub const MAX_IMAGES: usize = 10;
pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
/// How a line naming an attachment starts: `[Image 1] /path/to/file.png`.
const MARKER: &str = "[Image ";

/// The image type, from the file's first bytes. The declared type is not trusted.
pub fn sniff(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("image/png", "png"))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("image/jpeg", "jpg"))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(("image/gif", "gif"))
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else {
        None
    }
}

/// One image checked by its first bytes: its bytes, its type and the file extension for it.
pub struct Checked {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub ext: &'static str,
}

/// Check the bytes of the `n`th image (from 1, for the error): at most `MAX_IMAGE_BYTES`, and a
/// PNG, JPEG, GIF or WebP by its first bytes.
pub fn check(bytes: Vec<u8>, n: usize) -> Result<Checked> {
    if bytes.len() > MAX_IMAGE_BYTES {
        bail!("第 {n} 张图片超过 {} MB", MAX_IMAGE_BYTES / 1024 / 1024);
    }
    let (mime, ext) = sniff(&bytes).with_context(|| format!("第 {n} 张图片不是 PNG、JPEG、GIF 或 WebP"))?;
    Ok(Checked { bytes, mime, ext })
}

/// Decode the images of one goal or message, as the app sends them (`[{data, name}]`, the data
/// base64 or a data URL), each checked with the name it came with; an error when any of them is
/// refused, so nothing of a refused message is stored.
pub fn decode(images: &[Value]) -> Result<Vec<(Checked, String)>> {
    if images.len() > MAX_IMAGES {
        bail!("一次最多附 {MAX_IMAGES} 张图片");
    }
    let mut out = vec![];
    for (i, img) in images.iter().enumerate() {
        let data = img["data"].as_str().unwrap_or("").trim();
        // A data URL is accepted as well as bare base64.
        let data = data.split_once(";base64,").map_or(data, |(_, d)| d);
        let bytes = STANDARD.decode(data).with_context(|| format!("第 {} 张图片的数据不是有效的 base64", i + 1))?;
        let name: String = img["name"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(80).collect();
        out.push((check(bytes, i + 1)?, name));
    }
    Ok(out)
}

/// Decode and store the images of one goal or message. Returns, for each, `{path, mimeType,
/// name, size}`; nothing is stored when any of them is refused.
pub fn save(run: &RecordDirs, images: &[Value]) -> Result<Vec<Value>> {
    let decoded = decode(images)?;
    if decoded.is_empty() {
        return Ok(vec![]);
    }
    let dir = run.attachments();
    std::fs::create_dir_all(&dir)?;
    let mut out = vec![];
    for (c, name) in decoded {
        let path = dir.join(format!("{}.{}", crate::base::util::new_id(""), c.ext));
        std::fs::write(&path, &c.bytes)?;
        out.push(json!({ "path": path, "mimeType": c.mime, "name": name, "size": c.bytes.len() }));
    }
    Ok(out)
}

/// The lines naming stored images, `[Image N] <path>`.
pub fn lines(saved: &[Value]) -> String {
    saved
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{MARKER}{}] {}", i + 1, s["path"].as_str().unwrap_or("")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text an agent receives for a message: the person's words, then a line per image.
pub fn with_lines(text: &str, saved: &[Value]) -> String {
    if saved.is_empty() {
        return text.to_string();
    }
    if text.is_empty() {
        format!("Review the user's attached images:\n{}", lines(saved))
    } else {
        format!("{text}\n\nAttached images:\n{}", lines(saved))
    }
}

/// ACP content for one prompt: the text, then every attachment the text names, as image blocks
/// when the agent takes images. Only files this module stored are read (`Layout::is_attachment`),
/// so text that merely looks like a marker cannot make Janus send an arbitrary file.
pub fn prompt_blocks(layout: &Layout, text: &str, images: bool) -> Vec<Value> {
    let mut out = vec![json!({ "type": "text", "text": text })];
    if !images {
        return out;
    }
    let mut seen = HashSet::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((_, path)) = line.strip_prefix(MARKER).and_then(|r| r.split_once("] ")) else { continue };
        let path = PathBuf::from(path.trim());
        if !seen.insert(path.clone()) || !crate::engine::record::is_attachment(layout, &path) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Some((mime, _)) = sniff(&bytes) else { continue };
        out.push(json!({ "type": "image", "mimeType": mime, "data": STANDARD.encode(&bytes) }));
    }
    out
}

#[cfg(test)]
mod tests;
