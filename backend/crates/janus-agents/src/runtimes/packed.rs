//! A runtime that is the agent's own program on npm, compressed in a package of its own for each
//! platform (Grok's `@xai-official/grok-darwin-arm64` holds `bin/grok.br`). The maker's install
//! script would unpack it into the person's home; Janus never runs install scripts, so it unpacks
//! the program into the staged version directory itself, with its own Node's zlib, and keeps it
//! only once macOS confirms the maker's signature.

use super::{logged, npm_platform};
use anyhow::{Result, anyhow, bail};
use janus_base::problem::install::{Fault, Refused};
use janus_base::sys::{Os, program};
use janus_base::zh;
use std::path::Path;
use std::process::Command;

/// Where a packed program is, and whose signature it must carry.
pub struct Packed {
    /// The npm package whose platform package (`<package>-darwin-arm64`) holds the program.
    pub package: &'static str,
    /// The program inside the platform package, compressed (brotli): its name there without `.br`.
    pub packed: &'static str,
    /// The name it is unpacked under in the version directory.
    pub program: &'static str,
    /// The Apple team that signs the maker's programs (the Developer ID's team identifier).
    pub team: &'static str,
    /// The arguments that start its ACP server.
    pub args: &'static [&'static str],
}

/// Unpack the program of an installed `staging` version directory and check its signature; the
/// compressed copy goes once the program is in place.
pub fn unpack(p: &Packed, node: &str, staging: &Path, log: &Path) -> Result<()> {
    let from = staging.join("node_modules").join(format!("{}-{}", p.package, npm_platform("win32")));
    let from = from.join(format!("{}.br", program(p.packed)));
    if !from.is_file() {
        bail!("这台电脑的系统或芯片不在它支持的范围内");
    }
    let program = staging.join(program(p.program));
    const UNPACK: &str = "const z=require('zlib'),fs=require('fs'),{pipeline}=require('stream');\
        pipeline(fs.createReadStream(process.argv[1]),z.createBrotliDecompress(),\
        fs.createWriteStream(process.argv[2],{mode:0o755}),e=>{if(e){console.error(e.message);process.exit(1)}})";
    logged(Command::new(node).args(["-e", UNPACK]).arg(&from).arg(&program), log)?;
    if let Err(err) =
        signed_by(&program, p.team, "", &[], log).map_err(|_| anyhow!("解出的程序没有发布方的签名，没有安装"))
    {
        let _ = janus_base::sys::remove_file(&program);
        return Err(err);
    }
    janus_base::sys::remove_file(&from)?;
    Ok(())
}

impl Packed {
    /// Whether its maker's programs for `os` carry a signature to check: xAI signs Grok for macOS, not for Windows.
    pub fn signed_on(&self, os: Os) -> bool {
        os == Os::Macos
    }
}

/// Refuse `name` where it has no signature to check, before it is downloaded.
pub fn check_signed_here(p: &Packed, name: &str) -> Result<()> {
    if p.signed_on(Os::HERE) {
        return Ok(());
    }
    let message = zh!("{name} 的 Windows 版没有发布方的签名，没法确认程序的来源，所以没有安装");
    Err(Refused { fault: Fault::NotOnWindows, message }.into())
}

/// Whether macOS confirms that `program` is intact and signed with a Developer ID of `team`, and
/// what `also` adds to the requirement; `how` are more of `codesign`'s options.
pub(crate) fn signed_by(program: &Path, team: &str, also: &str, how: &[&str], log: &Path) -> Result<()> {
    let requirement = format!("=anchor apple generic and certificate leaf[subject.OU] = \"{team}\"{also}");
    let mut cmd = Command::new("codesign");
    cmd.args(["--verify", "--strict", &format!("--test-requirement={requirement}")]).args(how).arg(program);
    logged(&mut cmd, log)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program without the maker's signature is not kept: here, a shell script.
    #[test]
    fn an_unsigned_program_is_refused() {
        let dir = janus_base::testkit::scratch::dir("packed-sign");
        let program = dir.join("p");
        std::fs::write(&program, "#!/bin/sh\n").unwrap();
        assert!(signed_by(&program, "5Y6N3AJ54S", "", &[], &dir.join("log")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
