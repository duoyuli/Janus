//! The one release of OpenAI's program for Windows that Janus takes and runs: written here and
//! changed with Janus, since how the relay talks to it (`relay`) is nowhere documented. To move to a newer
//! one: read its numbers off OpenAI's package, try it in a Codex session, and only then write them here.

use anyhow::{Context, Result, bail};
use janus_base::sys;
use janus_base::zh;
use sha2::{Digest, Sha256};
use std::path::Path;

/// OpenAI as Microsoft's signing service numbers them, in every certificate it issues to them: what the
/// Developer ID's team is on macOS. The certificates themselves change every few days.
const OPENAI: &str = "1.3.6.1.4.1.311.97.34411380.685553541.718322805.135574919";

/// The program for one kind of processor, and OpenAI's package it is in.
#[derive(Debug, PartialEq, Eq)]
pub struct Pinned {
    /// The version of the package.
    pub version: &'static str,
    /// The package's file name and length.
    pub package: &'static str,
    pub length: u64,
    /// The program's place in it, as the package writes it.
    pub entry: &'static str,
    /// The program's file name.
    pub name: &'static str,
    pub sha256: &'static str,
}

impl Pinned {
    /// Whether `content` is the program's, to the byte.
    pub fn is(&self, content: &[u8]) -> bool {
        janus_base::util::hex(&Sha256::digest(content)) == self.sha256
    }
}

const X64: Pinned = Pinned {
    version: "26.1218.6710.0",
    package: "ChatGPT-x64.msix",
    length: 855_231_348,
    entry: "app/resources/cua_node/bin/node_modules/%40oai/sky/bin/windows/codex-computer-use.exe",
    name: "codex-computer-use.exe",
    sha256: "19f9f171cba88d11c524d4852e2f75d6fa8233089cf3e4883be136e8417cb057",
};

const ARM64: Pinned = Pinned {
    version: "26.1218.6710.0",
    package: "ChatGPT-arm64.msix",
    length: 877_867_266,
    entry: "app/resources/cua_node/bin/node_modules/%40oai/sky/bin/windows/codex-computer-use-arm64.exe",
    name: "codex-computer-use-arm64.exe",
    sha256: "48484a04bcb600656171b61305fabcbc00cdbe6050caed0fb405a59eea370d7c",
};

/// The one for the processor this Janus was built for.
pub const HERE: Pinned = if cfg!(target_arch = "aarch64") { ARM64 } else { X64 };

/// Whether `program` is `HERE`, to the byte, and signed by OpenAI.
// @project-doc docs/operations/20261213-security_sources.md#computer_use_windows
pub fn verified(program: &Path) -> Result<()> {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    let content = std::fs::read(program).with_context(|| format!("没有这个程序：{}", program.display()))?;
    is_pinned(&HERE, &name, &content)?;
    signed_by_openai(sys::signature(program))
}

/// Whether a program called `name` with this `content` is `of`: its file name and its version, which the
/// content tells.
fn is_pinned(of: &Pinned, name: &str, content: &[u8]) -> Result<()> {
    if name != of.name {
        bail!(zh!("操作电脑的程序没有通过核对：文件名是 {name}，应该是 {}", of.name));
    }
    if !of.is(content) {
        bail!("操作电脑的程序没有通过核对：不是 Janus 核对过的版本 {}", of.version);
    }
    Ok(())
}

/// Whether what Windows says of a program's signature is that it holds and is OpenAI's.
fn signed_by_openai(signature: std::io::Result<sys::Signature>) -> Result<()> {
    match signature {
        Err(err) => bail!("操作电脑的程序没有通过核对：签名无效（{err}）"),
        Ok(by) if !by.purposes.iter().any(|p| p == OPENAI) => {
            bail!("操作电脑的程序没有通过核对：签名的是 {}，不是 OpenAI", by.organization)
        }
        Ok(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another version and another name are refused, whoever signed them.
    #[test]
    fn only_the_version_written_here_passes() {
        let sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let of = Pinned { sha256, ..HERE };
        is_pinned(&of, of.name, b"abc").unwrap();
        let said = |r: Result<()>| r.unwrap_err().to_string();
        assert!(said(is_pinned(&of, of.name, b"abd")).contains("不是 Janus 核对过的版本"));
        assert!(said(is_pinned(&of, "node.exe", b"abc")).contains("文件名"));
        for p in [X64, ARM64] {
            assert!(p.entry.ends_with(&format!("/{}", p.name)) && p.sha256.len() == 64);
        }
    }

    /// A signature that does not hold is refused, and so is one of somebody else's, also when they go by the
    /// same name or have a number of their own from the same service.
    #[test]
    fn only_openais_signature_passes() {
        let by = |organization: &str, purposes: &[&str]| {
            let purposes = purposes.iter().map(|p| p.to_string()).collect();
            signed_by_openai(Ok(sys::Signature { organization: organization.into(), purposes }))
        };
        by("OpenAI OpCo, LLC", &["1.3.6.1.5.5.7.3.3", OPENAI]).unwrap();
        let others = by("OpenAI OpCo, LLC", &["1.3.6.1.5.5.7.3.3", "1.3.6.1.4.1.311.97.1.2.3.4"]).unwrap_err();
        assert!(others.to_string().contains("不是 OpenAI"));
        assert!(by("Someone", &[]).is_err());
        let broken = signed_by_openai(Err(std::io::Error::other("the digest does not match"))).unwrap_err();
        assert!(broken.to_string().contains("签名无效"));
    }

    /// A program that is not it is refused before anything else is asked of it.
    #[test]
    fn a_program_that_is_not_openais_is_refused() {
        let dir = janus_base::testkit::scratch::dir("cu-pinned");
        let program = dir.join(HERE.name);
        assert!(verified(&program).is_err(), "nothing there");
        std::fs::write(&program, "MZ").unwrap();
        assert!(verified(&program).unwrap_err().to_string().contains("没有通过核对"));
    }
}
