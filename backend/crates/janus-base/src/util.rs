//! Small facts every part of Janus asks for: the time, ids made from it, the person's home,
//! writing a file whole, opening a log to append to, hex digits and the system's random bytes.

use crate::process::Start;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Now, in milliseconds since the Unix epoch: the unit every stored time uses.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64
}

/// When a file was last changed, in milliseconds since the epoch; 0 when the system does not say.
pub fn modified_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64)
}

/// A path the person wrote, with a leading `~` resolved against their home (`Config::host_home`,
/// never the process's `HOME`: tests point it at a stand-in).
pub fn expand_home(p: &str, home: &Path) -> PathBuf {
    match p.strip_prefix("~") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(p),
    }
}

/// A fresh id from the clock: `prefix` and the time in base 36. Two made within the same
/// millisecond (a script, a burst of messages) would otherwise be equal, so the value only ever
/// goes up; every id Janus makes from the time comes from here.
pub fn new_id(prefix: &str) -> String {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = now_ms() as u64;
    let mut last = LAST.load(Ordering::SeqCst);
    loop {
        let next = now.max(last + 1);
        match LAST.compare_exchange(last, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return format!("{prefix}{}", to_base36(next)),
            Err(seen) => last = seen,
        }
    }
}

/// Write `file` whole: into a hidden temporary file beside it, then renamed over it, so whoever
/// reads it meanwhile sees the old content or the new, never half of it, and a failed write leaves
/// the old one. The temporary file is owner-only (0600), and so is the file.
pub fn write_whole(file: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let dir = file.parent().with_context(|| format!("{} 没有所在目录", file.display()))?;
    std::fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.persist(file)?;
    Ok(())
}

/// Write a file of credentials whole (`write_whole`, 0600) in a folder only the owner can enter
/// (0700, made so if it already was there): every secrets file Janus keeps.
// @project-doc docs/operations/20261031-security.md#secrets
pub fn write_private(file: &Path, bytes: &[u8]) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = file.parent().with_context(|| format!("{} 没有所在目录", file.display()))?;
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    write_whole(file, bytes)
}

/// `n` in base 36, lowercase: run ids are `r` plus the time in it.
pub(crate) fn to_base36(mut n: u64) -> String {
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = vec![];
    while n > 0 {
        out.push(digits[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

/// Bytes as lowercase hex digits: every hash and token Janus writes as text comes from here.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `N` bytes from the system's random source; without it there is no secret worth the name, so
/// the caller says what could not be made.
pub fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    use std::io::Read;
    let mut b = [0u8; N];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).context("读取系统随机数失败")?;
    Ok(b)
}

/// The last `lines` lines of a log file, for showing why something failed; empty when it cannot
/// be read.
pub fn file_tail(path: &Path, lines: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// A log file to append to, made with its folder when missing: Janus's own log, a runtime's
/// install log, where a started process writes its stderr (a runtime, a library server, the
/// steward's sidecar).
pub fn open_log(path: &Path) -> Result<std::fs::File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    Ok(std::fs::OpenOptions::new().create(true).append(true).open(path)?)
}

/// Split a launch command like a shell would for the simple cases: whitespace, single and double quotes.
pub fn split_command(cmd: &str) -> Result<Vec<String>> {
    let (mut out, mut cur, mut quote, mut any) = (vec![], String::new(), None, false);
    for c in cmd.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if quote.is_some() {
        anyhow::bail!("启动命令里有未闭合的引号");
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

/// Where `bin` is on the PATH, if it is.
pub fn which(bin: &str) -> Option<String> {
    let out = std::process::Command::new("which").arg(bin).start_output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The ids of agents, employees and projects: they name folders and files under Janus home, so only
/// lowercase letters, digits and `-`, starting with a letter or digit.
pub fn check_id(id: &str) -> Result<()> {
    let ok = !id.is_empty()
        && id.len() <= 40
        && id.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !ok {
        anyhow::bail!("ID「{id}」不合法：只能用小写字母、数字和 -，并以字母或数字开头");
    }
    Ok(())
}

/// The trimmed text at `key`, or empty.
pub fn str_of<'a>(v: &'a serde_json::Value, key: &str) -> &'a str {
    v[key].as_str().map(str::trim).unwrap_or("")
}

/// The text of `v`, or empty when it is not text.
pub fn s(v: &serde_json::Value) -> &str {
    v.as_str().unwrap_or("")
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    /// A file written whole is owner-only, even over one that was not; a private one's folder too.
    #[test]
    fn written_files_are_the_owners_only() {
        let d = crate::testkit::scratch::dir("written_files_are_the_owners_only");
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let f = d.join("open.json");
        std::fs::write(&f, "old").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        super::write_whole(&f, b"new").unwrap();
        assert_eq!((std::fs::read_to_string(&f).unwrap().as_str(), mode(&f)), ("new", 0o600));
        let dir = d.join("secrets");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        super::write_private(&dir.join("k.json"), b"{}").unwrap();
        assert_eq!((mode(&dir), mode(&dir.join("k.json"))), (0o700, 0o600));
    }

    /// Ids made in the same millisecond still differ.
    #[test]
    fn ids_made_together_differ() {
        let ids: std::collections::HashSet<String> = (0..500).map(|_| super::new_id("r")).collect();
        assert_eq!(ids.len(), 500);
    }
}
