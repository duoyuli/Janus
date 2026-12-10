//! Images the person pastes into a goal or a message. The checks (`check`, `decode`) are also
//! the steward's, for the pictures of its conversation.
//!
//! The app sends them base64 with the goal or the message. They are stored in the run's or the
//! chat's `attachments/` (`RunDirs::attachments`), and the text the agent receives names each one on a line of
//! its own (`[Image N] <path>`). That text is what every delivery path already carries (steering,
//! queued turns, notes for the next session, restored messages after a restart), so the images
//! travel with it. When a prompt goes out, each named attachment is added as an ACP image block if
//! the agent declares `promptCapabilities.image`; the path stays in the text either way, so an
//! agent without image input can still open the file.

// @project-doc docs/domains/20261031-run_lifecycle.md#attachments
use crate::base::layout::{Layout, RunDirs};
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
pub fn save(run: &RunDirs, images: &[Value]) -> Result<Vec<Value>> {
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
        if !seen.insert(path.clone()) || !layout.is_attachment(&path) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Some((mime, _)) = sniff(&bytes) else { continue };
        out.push(json!({ "type": "image", "mimeType": mime, "data": STANDARD.encode(&bytes) }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    /// An image's type is read from its first bytes, whatever its name or declared type says.
    #[test]
    fn an_image_is_known_by_its_first_bytes() {
        assert_eq!(sniff(PNG), Some(("image/png", "png")));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(("image/jpeg", "jpg")));
        assert_eq!(sniff(b"GIF87a..."), Some(("image/gif", "gif")));
        assert_eq!(sniff(b"GIF89a..."), Some(("image/gif", "gif")));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some(("image/webp", "webp")));
        assert_eq!(sniff(b"RIFF\0\0\0\0WAVEfmt "), None, "a RIFF that is not WebP");
        assert_eq!(sniff(b"RIFF\0\0\0\0WEB"), None, "too short to say");
        assert_eq!(sniff(b"%PDF-1.7"), None);
        assert_eq!(sniff(b""), None);
    }

    #[test]
    fn images_are_stored_named_and_sent_only_from_attachments() {
        let home = crate::base::scratch::dir("attachments");
        let layout = Layout::new(&home);
        let (r1, r2) = (
            layout.run(crate::agent::run::model::status::RunKind::Goal, "r1"),
            layout.run(crate::agent::run::model::status::RunKind::Chat, "r2"),
        );
        let data = STANDARD.encode(PNG);
        let saved = save(
            &r1,
            &[json!({ "data": format!("data:image/png;base64,{data}"), "name": "截图.png", "mimeType": "image/jpeg" })],
        )
        .unwrap();
        assert_eq!(saved[0]["mimeType"], "image/png", "the type comes from the bytes");
        assert_eq!(saved[0]["name"], "截图.png");
        let path = saved[0]["path"].as_str().unwrap();
        assert!(path.contains("/data/goals/r1/attachments/"), "{path}");

        let text = with_lines("看看这个报错", &saved);
        assert_eq!(text, format!("看看这个报错\n\nAttached images:\n[Image 1] {path}"));
        assert!(with_lines("", &saved).starts_with("Review the user's attached images:"));

        let blocks = prompt_blocks(&layout, &text, true);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["text"], text);
        assert_eq!(blocks[1]["type"], "image");
        assert_eq!(blocks[1]["mimeType"], "image/png");
        assert_eq!(blocks[1]["data"], data);
        assert_eq!(prompt_blocks(&layout, &text, false).len(), 1, "an agent without image input gets the path only");
        let twice = format!("{text}\n{text}");
        assert_eq!(prompt_blocks(&layout, &twice, true).len(), 2, "one block per file");

        // A marker naming a file outside the attachments folders is ignored.
        let other = home.join("secret.png");
        std::fs::write(&other, PNG).unwrap();
        assert_eq!(prompt_blocks(&layout, &format!("[Image 1] {}", other.display()), true).len(), 1);
        let sneaky = format!("[Image 1] {}/data/goals/r1/attachments/../../../../secret.png", home.display());
        assert_eq!(prompt_blocks(&layout, &sneaky, true).len(), 1);

        // Refused: not an image, too many. Nothing is stored for a refused message.
        assert!(save(&r2, &[json!({ "data": STANDARD.encode(b"hello") })]).is_err());
        assert!(save(&r2, &[json!({ "data": "%%%" })]).is_err());
        let many: Vec<Value> = (0..=MAX_IMAGES).map(|_| json!({ "data": data })).collect();
        assert!(save(&r2, &many).is_err());
        assert!(!r2.attachments().exists());
        let _ = std::fs::remove_dir_all(&home);
    }
}
