//! OpenAI's update feed for the ChatGPT desktop app, and the one program Janus takes out of it.
//! The app is a zip of some 750 MB; the server gives any range of it, so Janus reads the zip's
//! directory and the stretch the program is in, some 33 MB, with `curl` in its own environment
//! (its proxies apply).

use super::zip::{self, Entry};
use super::{APP, logged, run_text};
use crate::runtimes::newer;
use anyhow::{Context, Result, bail};
use std::ops::Range;
use std::path::Path;
use std::process::Command;

/// Where OpenAI publishes the ChatGPT desktop app: its update feeds and what they name.
// @project-doc docs/operations/20261213-security_sources.md#computer_use
pub const OFFICIAL: &str = "https://persistent.oaistatic.com/codex-app-prod/";

/// The most Janus downloads in one go: the program's stretch is some 32 MB. A server that
/// answered with the whole app instead is stopped here.
const MOST: u64 = 200 << 20;

/// One release of the app, as the feed lists it.
#[derive(Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    url: String,
    length: u64,
}

/// The newest release for this machine's chip, from the feed under `base`. No redirect is followed,
/// here or for the zip: what is run comes from there and nowhere else.
pub fn newest(base: &str) -> Result<Release> {
    let feed = match std::env::consts::ARCH {
        "aarch64" => "appcast.xml",
        _ => "appcast-x64.xml",
    };
    let url = format!("{base}{feed}");
    let text = run_text(Command::new("curl").args(["-fsS", "--max-time", "60", &url])).context("没能连上下载服务器")?;
    newest_in(&text, base)
}

/// The newest release in the feed `text` whose zip is under `base` too.
fn newest_in(text: &str, base: &str) -> Result<Release> {
    let mut best: Option<Release> = None;
    for item in text.split("<item>").skip(1) {
        let Some(found) = release(item, base) else { continue };
        if best.as_ref().is_none_or(|b| newer(&found.version, &b.version)) {
            best = Some(found);
        }
    }
    best.context("下载服务器返回的版本信息看不懂")
}

/// The release an `<item>` describes: its version and its first enclosure, the whole app (the
/// ones after it are updates from an older version). None for one on a channel of its own.
fn release(item: &str, base: &str) -> Option<Release> {
    let version = between(item, "<sparkle:shortVersionString>", "</sparkle:shortVersionString>")?.trim().to_string();
    let enclosure = between(item, "<enclosure ", ">")?;
    let url = between(enclosure, "url=\"", "\"")?.to_string();
    let length = between(enclosure, "length=\"", "\"")?.parse().ok()?;
    // The version names a folder.
    let plain = version.starts_with(|c: char| c.is_ascii_digit())
        && version.chars().all(|c| c.is_ascii_digit() || c == '.')
        && !version.contains("..");
    let ours = url.strip_prefix(base).is_some_and(|f| f.ends_with(".zip") && !f.contains(['/', '\\', '?', '#']));
    (plain && ours && !item.contains("<sparkle:channel>")).then_some(Release { version, url, length })
}

fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(from)?;
    Some(rest.split_once(to)?.0)
}

/// Download the program out of `release` into the folder `into`, as `into/<APP>`. The feed's own
/// signature is of the whole zip, which is never here to check: the program's signature and
/// notarization are checked instead.
pub fn fetch(release: &Release, into: &Path, log: &Path) -> Result<()> {
    let part = into.join(".download");
    let tail = release.length.saturating_sub(zip::END_AT_MOST)..release.length;
    let end = zip::directory(&range(release, tail, &part, log)?)?;
    let directory = range(release, end.clone(), &part, log)?;
    let entries = zip::entries(&directory)?;
    let (found, stretch) = stretch(&entries, end.start)?;
    let data = range(release, stretch.clone(), &part, log)?;
    zip::unpack(&found, &data, stretch.start, into)?;
    std::fs::remove_file(&part)?;
    Ok(())
}

/// The entries of the program, each named from `APP` on, and the stretch of the zip they lie in: from
/// the first of them to whatever comes after the last (the directory, at `end`, at the latest).
fn stretch(entries: &[Entry], end: u64) -> Result<(Vec<Entry>, Range<u64>)> {
    let folder = format!("/{APP}/");
    let at = |e: &Entry| e.name.find(&folder).map(|i| i + 1);
    let Some(home) = entries.iter().find_map(|e| at(e).map(|i| e.name[..i].to_string())) else {
        bail!("下载的应用里没有这个程序");
    };
    let found: Vec<Entry> = entries
        .iter()
        .filter_map(|e| {
            let name = e.name.strip_prefix(&home).filter(|n| n.starts_with(&folder[1..]))?.to_string();
            let mut e = e.clone();
            e.name = name;
            Some(e)
        })
        .collect();
    let first = found.iter().map(|e| e.at).min().unwrap_or(end);
    let last = found.iter().map(|e| e.at).max().unwrap_or(end);
    let after = entries.iter().map(|e| e.at).filter(|at| *at > last).min().unwrap_or(end);
    if after <= first || after - first > MOST {
        bail!("下载的应用和预想的不一样，没有取出这个程序");
    }
    Ok((found, first..after))
}

/// The bytes `at` of the release's zip.
fn range(release: &Release, at: Range<u64>, part: &Path, log: &Path) -> Result<Vec<u8>> {
    let want = at.end.saturating_sub(at.start);
    if want == 0 || want > MOST {
        bail!("下载服务器返回的文件看不懂");
    }
    let bytes = format!("{}-{}", at.start, at.end - 1);
    let most = want.to_string();
    let mut curl = Command::new("curl");
    curl.args(["-fsS", "--max-time", "900", "--max-filesize", &most, "-r", &bytes, "-o"]).arg(part).arg(&release.url);
    logged(&mut curl, log).context("没能从下载服务器取下来")?;
    let data = std::fs::read(part)?;
    if data.len() as u64 != want {
        bail!("下载的内容不完整");
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://example.test/app/";

    fn item(version: &str, url: &str, more: &str) -> String {
        format!(
            "<item><sparkle:shortVersionString>{version}</sparkle:shortVersionString>{more}\
             <enclosure url=\"{url}\" length=\"12\" type=\"application/octet-stream\" />\
             <sparkle:deltas><enclosure url=\"{BASE}x.delta\" length=\"3\" /></sparkle:deltas></item>"
        )
    }

    /// The newest release counts, wherever it is listed; one on a channel of its own, one whose
    /// file is anywhere but beside the feed and one whose version is no version do not.
    #[test]
    fn the_newest_release_beside_the_feed_is_taken() {
        let text = [
            item("26.9.1", &format!("{BASE}a-26.9.1.zip"), ""),
            item("26.10.2", &format!("{BASE}a-26.10.2.zip"), ""),
            item("27.1", &format!("{BASE}beta.zip"), "<sparkle:channel>beta</sparkle:channel>"),
            item("28.1", "https://elsewhere.test/app/a.zip", ""),
            item("28.2", &format!("{BASE}../a.zip"), ""),
            item("../29", &format!("{BASE}a.zip"), ""),
        ]
        .join("\n");
        let found = newest_in(&text, BASE).unwrap();
        assert_eq!((found.version.as_str(), found.length), ("26.10.2", 12));
        assert_eq!(found.url, format!("{BASE}a-26.10.2.zip"), "the whole app, not an update from an older version");
        assert!(newest_in("<html>sign in to the network</html>", BASE).is_err());
    }
}
