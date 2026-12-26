//! `README.md` at the top of Janus home: what each folder is for, whether it may go and what to back
//! up, for a person who opens the folder. Its text is built into Janus (`Assets::home_readme`).

use crate::Kernel;
use anyhow::Result;
use janus_base::lang::Lang;
use std::path::Path;

/// The last line of every README Janus wrote. A `README.md` without it is somebody else's.
const MARK: &str = "<!-- janus:home-readme -->";

impl Kernel {
    /// Have the README say what this version's does, in the app's language: at each start, and when
    /// the language changes. Janus works without it, so a failure is only logged.
    // @project-doc docs/decisions/20261223-data_and_state.md#home
    pub fn write_home_readme(&self) {
        let texts = &self.assets.home_readme;
        let text = match self.language() {
            Lang::Zh => texts.zh,
            Lang::En => texts.en,
        };
        janus_base::config::logged(write(&self.cfg.layout.readme(), text), "README.md of Janus home not written");
    }
}

/// Put `text` with the mark in `file`, over one Janus wrote; one somebody else put there stays.
fn write(file: &Path, text: &str) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let text = format!("{}\n\n{MARK}\n", text.trim_end());
    match std::fs::read_to_string(file) {
        Ok(old) if old == text => return Ok(()),
        Ok(old) if !old.trim_end().ends_with(MARK) => anyhow::bail!("{} 不是 Janus 写的，没有改它", file.display()),
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    janus_base::util::write_whole(file, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It is written where there is none and again when its text changes, and left alone when it is
    /// up to date.
    #[test]
    fn it_follows_the_text() {
        let file = janus_base::testkit::scratch::dir("home-readme").join("README.md");
        write(&file, "一").unwrap();
        let first = std::fs::read_to_string(&file).unwrap();
        assert!(first.starts_with("一\n") && first.trim_end().ends_with(MARK), "{first}");
        let written = std::fs::metadata(&file).unwrap().modified().unwrap();
        write(&file, "一").unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), written);
        write(&file, "two").unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().starts_with("two\n"));
    }

    /// A README somebody else put there is not written over, nor is a folder of that name.
    #[test]
    fn somebody_elses_stays() {
        let dir = janus_base::testkit::scratch::dir("home-readme-theirs");
        let file = dir.join("README.md");
        std::fs::write(&file, "my notes").unwrap();
        assert!(write(&file, "一").is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "my notes");
        let folder = dir.join("folder");
        std::fs::create_dir(&folder).unwrap();
        assert!(write(&folder, "一").is_err() && folder.is_dir());
    }
}
