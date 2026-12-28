//! A runtime that is the agent's own program from its maker's release server rather than npm
//! (Antigravity's `agy`). The maker publishes a manifest per platform naming its newest release:
//! the version, where to download it, and the download's SHA-512. Janus downloads that file with
//! `curl` in its own environment (its proxies apply), checks the SHA-512 before anything of it
//! runs, and unpacks the program into the staged version directory. It never runs the maker's
//! install script, so nothing outside Janus home is touched
//! (docs/decisions/20261223-agent_runtimes.md#own_programs). The SHA-512 comes from the same
//! maker as the file: it finds a broken download, not a bad release.

use super::{logged, run_text};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha512};
use std::io::Read;
use std::path::Path;
use std::process::Command;

/// Where a release comes from, and what of it a session runs.
pub struct Release {
    /// The manifest of the maker's newest release for this machine; `None` on a platform the
    /// maker does not build for.
    pub manifest: fn() -> Option<String>,
    /// The program's name in a `.tar.gz` download; a download that is not an archive is the
    /// program itself.
    pub member: &'static str,
    /// The name it is written under in the version directory, less what Windows adds (`.exe`).
    pub program: &'static str,
    /// The arguments that start its ACP server.
    pub args: &'static [&'static str],
}

/// A manifest's entry for the newest release.
#[derive(Deserialize)]
pub struct Newest {
    pub version: String,
    url: String,
    sha512: String,
}

/// The maker's newest release, as its manifest says.
pub fn newest(r: &Release) -> Result<Newest> {
    let Some(url) = (r.manifest)() else { bail!("这台电脑的系统或芯片不在它支持的范围内") };
    let text =
        run_text(Command::new("curl").args(["-fsSL", "--max-time", "30", &url])).context("没能连上下载服务器")?;
    let newest: Newest = serde_json::from_str(&text).context("下载服务器返回的版本信息看不懂")?;
    if newest.version.is_empty()
        || newest.version.contains(['/', '\\'])
        || newest.version.starts_with('.')
        || !newest.url.starts_with("https://")
        || newest.sha512.len() != 128
    {
        bail!("下载服务器返回的版本信息不完整");
    }
    Ok(newest)
}

/// Download version `version` (the newest when `None`; a release server offers only its newest)
/// into the staged version directory `staging`, checked against the manifest's SHA-512, and
/// unpack the program there. Returns the version.
pub fn install(r: &Release, version: Option<&str>, staging: &Path, log: &Path) -> Result<String> {
    let newest = newest(r)?;
    if let Some(v) = version.filter(|v| *v != newest.version) {
        bail!("只能安装最新的 {}，没有 {v} 可下载", newest.version);
    }
    let download = staging.join(".download");
    logged(Command::new("curl").args(["-fsSL", "--max-time", "900", "-o"]).arg(&download).arg(&newest.url), log)?;
    if !sha512_of(&download)?.eq_ignore_ascii_case(&newest.sha512) {
        bail!("下载的文件和发布方给出的校验值不一致，没有安装");
    }
    let program = staging.join(janus_base::sys::program(r.program));
    if newest.url.split('?').next().unwrap_or_default().ends_with(".tar.gz") {
        logged(Command::new("tar").arg("-xzf").arg(&download).arg("-C").arg(staging).arg(r.member), log)?;
        janus_base::sys::rename(staging.join(r.member), &program)?;
        janus_base::sys::remove_file(&download)?;
    } else {
        janus_base::sys::rename(&download, &program)?;
    }
    janus_base::sys::make_executable(&program)?;
    Ok(newest.version)
}

/// The SHA-512 of a file, in hex.
fn sha512_of(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha512::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(janus_base::util::hex(&hash.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is checked is the file as downloaded, whole.
    #[test]
    fn the_checksum_is_of_the_whole_file() {
        let dir = janus_base::testkit::scratch::dir("release-sha");
        let f = dir.join("f");
        std::fs::write(&f, b"abc").unwrap();
        assert_eq!(
            sha512_of(&f).unwrap(),
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
