use super::*;
use crate::record::{RecordKind, SoloKind};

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
    let home = janus_base::testkit::scratch::dir("attachments");
    let layout = Layout::new(&home);
    let (r1, r2) = (RecordKind::Goal.dirs(&layout, "r1"), RecordKind::Solo(SoloKind::Chat).dirs(&layout, "r2"));
    let data = STANDARD.encode(PNG);
    let saved = save(
        &r1,
        &[json!({ "data": format!("data:image/png;base64,{data}"), "name": "截图.png", "mimeType": "image/jpeg" })],
    )
    .unwrap();
    assert_eq!(saved[0]["mimeType"], "image/png", "the type comes from the bytes");
    assert_eq!(saved[0]["name"], "截图.png");
    let path = saved[0]["path"].as_str().unwrap();
    assert!(janus_base::paths::slashed(path).contains("/data/goals/r1/attachments/"), "{path}");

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
