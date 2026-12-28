//! What programs print on Windows: most print UTF-8, while those of the system, and older ones, print in the
//! encoding of the system's language (code page 936, GBK, in a Chinese one).

use windows_sys::Win32::Globalization::{GetOEMCP, MultiByteToWideChar};

/// `bytes` as text. Each line by itself: a program and one it runs may print in either to one stream. No
/// such encoding has a line break within a character.
pub fn decoded(bytes: &[u8]) -> String {
    // SAFETY: it takes nothing and always answers.
    decoded_from(bytes, unsafe { GetOEMCP() })
}

fn decoded_from(bytes: &[u8], code_page: u32) -> String {
    let line = |l: &[u8]| match std::str::from_utf8(l) {
        Ok(text) => text.to_owned(),
        // Whatever read it stopped within a character: UTF-8 all the same.
        Err(cut) if cut.error_len().is_none() => String::from_utf8_lossy(l).into_owned(),
        Err(_) => in_code_page(l, code_page).unwrap_or_else(|| String::from_utf8_lossy(l).into_owned()),
    };
    bytes.split_inclusive(|b| *b == b'\n').map(line).collect()
}

/// `bytes`, not empty, read in `code_page`; `None` when the system cannot.
fn in_code_page(bytes: &[u8], code_page: u32) -> Option<String> {
    let len = i32::try_from(bytes.len()).ok()?;
    // SAFETY: `bytes` is read for its own length; with no room given the call only answers how much it needs.
    let needed = unsafe { MultiByteToWideChar(code_page, 0, bytes.as_ptr(), len, std::ptr::null_mut(), 0) };
    let mut wide = vec![0u16; usize::try_from(needed).ok().filter(|n| *n > 0)?];
    // SAFETY: as above, and `wide` has room for `needed`.
    let made = unsafe { MultiByteToWideChar(code_page, 0, bytes.as_ptr(), len, wide.as_mut_ptr(), needed) };
    (made == needed).then(|| String::from_utf16_lossy(&wide))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::Start;

    /// What a program prints in a Chinese Windows reads as it was written, beside lines in UTF-8.
    #[test]
    fn a_chinese_systems_output_reads_as_written() {
        let code = "import sys; w = sys.stdout.buffer.write\n\
                    w('系统找不到指定的文件。\\r\\n'.encode('gbk')); w('预算 ok\\n'.encode('utf-8')); w('拒绝访问'.encode('gbk'))";
        let out = std::process::Command::new("python3").args(["-c", code]).start_output().unwrap();
        assert_eq!(decoded_from(&out.stdout, 936), "系统找不到指定的文件。\r\n预算 ok\n拒绝访问");
        assert_eq!(decoded_from(b"", 936), "");
        assert_eq!(decoded_from(&"中文".as_bytes()[..5], 936), "中\u{fffd}", "cut within a character");
        assert_eq!(decoded("预算\n".as_bytes()), "预算\n");
    }
}
