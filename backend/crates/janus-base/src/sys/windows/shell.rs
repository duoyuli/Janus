//! Commands in Windows PowerShell 5.1, which every Windows 11 has.

use super::done;
use crate::lang::Lang;
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;
use windows_sys::Win32::Security::{TOKEN_DUPLICATE, TOKEN_IMPERSONATE, TOKEN_QUERY};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub fn terminal_shell() -> String {
    "Windows PowerShell 5.1（powershell.exe）".into()
}

pub fn terminal_note(l: Lang) -> &'static str {
    l.pick(
        "它是 PowerShell，不是 bash：没有 && 和 ||，几条命令用 ; 或换行分开，前一条成功才做下一条写 if ($?) { … }；curl 和 wget 是它自己命令的别名，要用原来的程序写 curl.exe；stderr 本来就单独交回，不要写 2>&1，写了会把成功当成失败。",
        " It is PowerShell, not bash: there is no && or ||, separate commands with ; or new lines, and write if ($?) { … } for what should run only when the one before went well; curl and wget are aliases of its own commands, so write curl.exe for the program; stderr comes back by itself, so do not write 2>&1, which turns a success into a failure.",
    )
}

pub fn in_terminal(command: &str, home: &Path) -> io::Result<Command> {
    let mut cmd = powershell(command, &[]);
    cmd.env_clear().envs(persons_env()?).envs(super::home_vars(home)).env("TERM", "dumb");
    Ok(cmd)
}

pub fn in_shell(command: &str, home: &Path, env: Option<&[(String, String)]>) -> Command {
    let mut cmd = powershell(command, &["-NoProfile"]);
    if let Some(env) = env {
        cmd.env_clear().envs(env.iter().map(|(k, v)| (k, v)));
    }
    cmd.envs(super::home_vars(home));
    cmd
}

/// Where PowerShell looks for modules, its own first. Even `cat` and `dir` are in one, and it goes through each
/// folder in turn until it finds them, reading every module on the way: with a hundred of Azure's before its own,
/// 10 seconds and more for each command. The person's terminal keeps what it read in their home folder; an
/// agent's home has none of that, and its commands end before it is written there.
pub fn shell_env() -> Vec<(String, String)> {
    const PATHS: &str = "PSModulePath";
    let Ok(vars) = persons_env() else { return vec![] };
    let paths = vars.into_iter().find(|(k, _)| k.eq_ignore_ascii_case(PATHS)).and_then(|(_, v)| v.into_string().ok());
    let own = system_powershell().join("Modules");
    paths.zip(own.to_str()).map(|(paths, own)| (PATHS.into(), first(own, &paths))).into_iter().collect()
}

/// `paths` with folder `own` at the front, and the others in the order they were.
fn first(own: &str, paths: &str) -> String {
    let is_own = |p: &&str| p.trim_end_matches('\\').eq_ignore_ascii_case(own);
    let others = paths.split(';').filter(|p| !p.is_empty() && !is_own(p));
    std::iter::once(own).chain(others).collect::<Vec<_>>().join(";")
}

/// The folder Windows PowerShell is in.
fn system_powershell() -> PathBuf {
    let system = std::env::var_os("SYSTEMROOT").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    system.join(r"System32\WindowsPowerShell\v1.0")
}

/// `command` in PowerShell, which answers with the exit code of the last thing in it, and with what it prints in
/// UTF-8: left to itself it answers 1 for any failure, and prints in the system's code page.
fn powershell(command: &str, args: &[&str]) -> Command {
    let mut cmd = Command::new(system_powershell().join("powershell.exe"));
    cmd.args(["-NoLogo", "-NonInteractive"]).args(args).arg("-Command").arg(format!(
        "try {{ [Console]::OutputEncoding = $OutputEncoding = New-Object Text.UTF8Encoding $false }} catch {{}}; \
         $ProgressPreference = 'SilentlyContinue'\n\
         {command}\n\
         if ($?) {{ exit 0 }} elseif ($LASTEXITCODE) {{ exit $LASTEXITCODE }} else {{ exit 1 }}"
    ));
    cmd
}

/// The environment a new terminal of the person's starts with: what Windows keeps for them and for the machine,
/// as it is now, and nothing of Janus's own.
fn persons_env() -> io::Result<Vec<(OsString, OsString)>> {
    let mut vars = vec![];
    // SAFETY: the token is checked before it is owned; the block is read up to its end, two 0 in a row, and
    // freed once.
    unsafe {
        let mut token = null_mut();
        done(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_IMPERSONATE, &mut token))?;
        let token = OwnedHandle::from_raw_handle(token);
        let mut block = null_mut();
        done(CreateEnvironmentBlock(&mut block, token.as_raw_handle(), 0))?;
        let mut at = block.cast::<u16>().cast_const();
        while *at != 0 {
            let long = (0..).take_while(|i| *at.add(*i) != 0).count();
            let entry = std::slice::from_raw_parts(at, long);
            // `=C:=C:\…`, which cmd.exe keeps, has no name.
            if let Some(eq) = entry.iter().position(|c| *c == u16::from(b'=')).filter(|eq| *eq > 0) {
                vars.push((OsString::from_wide(&entry[..eq]), OsString::from_wide(&entry[eq + 1..])));
            }
            at = at.add(long + 1);
        }
        DestroyEnvironmentBlock(block);
    }
    Ok(vars)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Written;
    use crate::process::Start;
    use crate::sys::decoded;
    use crate::testkit::scratch;

    /// PowerShell's own modules come first, once, and none of the others is lost or changes places.
    #[test]
    fn powershell_looks_in_its_own_modules_first() {
        let own = r"C:\Windows\System32\WindowsPowerShell\v1.0\Modules";
        let had = r"C:\Modules\az;C:\Program Files\WindowsPowerShell\Modules;c:\windows\system32\WindowsPowerShell\v1.0\Modules\;;D:\sql\";
        let others = r"C:\Modules\az;C:\Program Files\WindowsPowerShell\Modules;D:\sql\";
        assert_eq!(first(own, had), format!("{own};{others}"));
        let [(name, given)] = &shell_env()[..] else { panic!("nothing to look in") };
        let own = system_powershell().join("Modules");
        assert!(name == "PSModulePath" && given.split(';').next() == own.to_str(), "{given}");
    }

    /// Whatever quotes and lines a command has arrives as it is, what it prints is UTF-8 whoever prints it, and
    /// its exit code is the last thing's own.
    #[test]
    fn a_command_arrives_whole_and_answers_with_its_own_code() {
        let home = scratch::dir("sys_shell");
        let run = |command: &str| {
            let out = in_shell(command, &home, None).start_output().unwrap();
            (out.status.code().unwrap(), decoded(&out.stdout), decoded(&out.stderr))
        };
        let said = |text: &str| (0, format!("{text}\r\n"), String::new());
        assert_eq!(run(r#"Write-Output 'a "b" \"c\" 中文 \'"#), said(r#"a "b" \"c\" 中文 \"#));
        assert_eq!(run("$x = \"多\"\nWrite-Output \"$x 行\" # 注释"), said("多 行"));
        assert_eq!(run("cmd /c echo 中文"), said("中文"));
        assert_eq!(run("Write-Output $HOME"), said(&home.written()));
        assert_eq!(run("cmd /c exit 3").0, 3);
        assert_eq!(run("cmd /c exit 3; Write-Output on").0, 0);
        assert_eq!(run("exit 4").0, 4);
        let (code, _, why) = run("Get-Item 没有这个");
        assert!(code == 1 && why.contains("没有这个") && !why.contains("CLIXML"), "{why}");
    }

    /// A new terminal has the person's own environment, and nothing a test was started with.
    #[test]
    fn a_terminal_starts_with_the_persons_environment() {
        let home = scratch::dir("sys_terminal");
        let command = "Get-ChildItem env: | ForEach-Object { \"$($_.Name)=$($_.Value)\" }";
        let out = in_terminal(command, &home).unwrap().start_output().unwrap();
        let env = decoded(&out.stdout).to_lowercase();
        for has in ["path=", "localappdata=", "systemroot=", "term=dumb", &format!("userprofile={}", home.display())] {
            assert!(env.contains(&has.to_lowercase()), "{has}: {env}");
        }
        assert!(!env.contains("cargo_manifest_dir"), "{env}");
    }
}
