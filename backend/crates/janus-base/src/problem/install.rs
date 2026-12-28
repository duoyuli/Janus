//! Installing an Agent's runtime (npm, Node) that failed: Node missing or too old, no network to
//! the npm registry, no room on the disk, no right to write. What the person reads names no npm,
//! package or command (the person knows the agent, not what it runs on): the tool's output is read to
//! know which, and left to the log.

use super::{Problem, Target, net, says};
use crate::here;
use crate::lang::Lang;
use crate::sys::Os;
use crate::tr;

const NODE_URL: &str = "https://nodejs.org/";

crate::wire_enum! {
    /// What an install that failed comes down to, decided once when it failed: from Janus's own
    /// check of Node (`Refused`), else from what the install tool printed.
    pub enum Fault {
        NodeMissing = "nodeMissing",
        NodeTooOld = "nodeTooOld",
        DiskFull = "diskFull",
        NoPermission = "noPermission",
        NoSuchVersion = "noSuchVersion",
        /// Sessions run from the version's files, which are not replaced under them.
        InUse = "inUse",
        /// Its maker's program for Windows has no signature to check, so Janus does not install it there.
        NotOnWindows = "notOnWindows",
        Network = "network",
        Unknown = "unknown",
    }
}

/// Janus turned an install down itself: Node missing, or older than the runtimes need; sessions
/// still running from the version. Its text is what the person reads; `fault` is what it means.
#[derive(Debug)]
pub struct Refused {
    pub fault: Fault,
    pub message: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refused {}

/// What `err`, an install's error, comes down to: Janus's own checks say it outright; anything
/// else is read from the error and `log`, the install tool's last lines.
pub fn fault(err: &anyhow::Error, log: &str) -> Fault {
    match err.chain().find_map(|e| e.downcast_ref::<Refused>()) {
        Some(refused) => refused.fault,
        None => classify(&format!("{err:#}\n{log}")),
    }
}

/// What the install tool's words in `raw` come down to.
fn classify(raw: &str) -> Fault {
    if says(raw, &["找不到 node", "node: command not found", "node: not found", "env: node"]) {
        Fault::NodeMissing
    } else if says(raw, &["太旧", "too old", "unsupported engine", "ebadengine"]) {
        Fault::NodeTooOld
    } else if says(raw, &["enospc", "no space left"]) {
        Fault::DiskFull
    } else if says(raw, &["eacces", "eperm", "permission denied", "operation not permitted"]) {
        Fault::NoPermission
    } else if says(raw, &["e404", "404 not found", "no matching version", "etarget"]) {
        Fault::NoSuchVersion
    } else if says(
        raw,
        &[
            "etimedout",
            "econnreset",
            "enotfound",
            "eai_again",
            "network",
            "registry.npmjs.org",
            "没能连上下载服务器",
            "没能从下载服务器",
            "socket hang up",
            "self_signed_cert",
            "unable_to_get_issuer_cert",
        ],
    ) {
        Fault::Network
    } else {
        Fault::Unknown
    }
}

/// Why the Agent `what` cannot be chosen on Windows, before anything was tried.
pub fn not_on_windows(what: &str, l: Lang) -> String {
    let p = problem(Fault::NotOnWindows, "", "", what, "", l);
    tr!(l, "{}。{}", "{}. {}", p.title, p.fix)
}

/// An install that failed with `fault`, as the person reads it: `raw` its error in Janus's words,
/// `log` the install log's last lines, read only for which network failure it was. `title` says it
/// when the fault is none of the known ones; `what` is the Agent (or the steward) being installed.
pub fn problem(fault: Fault, raw: &str, log: &str, what: &str, title: &str, l: Lang) -> Problem {
    let node = || {
        (
            l.pick(
                "从 nodejs.org 装 Node 22.19 或更新的版本，装好后回来重试。",
                "Install Node 22.19 or later from nodejs.org, then come back and try again.",
            ),
            l.pick("打开 nodejs.org", "Open nodejs.org"),
        )
    };
    let p = match fault {
        Fault::NodeMissing => {
            let (fix, open) = node();
            Problem::user(
                here!(
                    l,
                    "安装 {} 需要 Node，但这台 Mac 上没有找到",
                    "Installing {} needs Node, which this Mac doesn't have",
                    what
                ),
                fix,
            )
            .action(open, Target::Link { url: NODE_URL.into() })
        }
        Fault::NodeTooOld => {
            let (fix, open) = node();
            Problem::user(l.pick("Node 版本太旧了", "Node is too old"), fix)
                .action(open, Target::Link { url: NODE_URL.into() })
        }
        Fault::DiskFull => Problem::user(
            l.pick("磁盘空间不够了", "The disk is full"),
            l.pick("清出一些空间后重试。", "Free up some space, then try again."),
        ),
        Fault::NoPermission => Problem::user(
            tr!(l, "没有权限写入 {what} 的安装目录", "No permission to write {what}'s install folder"),
            match Os::HERE {
                Os::Macos => l.pick(
                    "Janus 把运行组件装在 ~/.janus 下。确认这个文件夹属于你自己（不是用 sudo 建的），再重试。",
                    "Janus installs runtimes under ~/.janus. Make sure that folder belongs to you (not created with sudo), then try again.",
                ),
                Os::Windows => l.pick(
                    "Janus 把运行组件装在你用户文件夹里的 .janus 下。确认你能改动这个文件夹，再重试。",
                    "Janus installs runtimes in the .janus folder in your user folder. Make sure you can change that folder, then try again.",
                ),
            },
        ),
        Fault::InUse => Problem::wait(
            tr!(l, "还有会话在用 {what} 的这个版本，没有替换它", "Sessions are still using this version of {what}, so it was not replaced"),
            l.pick(
                "等用它的任务和对话结束，或者先停止它们，再装一次。",
                "Wait for the tasks and chats using it to end, or stop them, then install it again.",
            ),
        ),
        Fault::NoSuchVersion => Problem::janus(
            tr!(l, "下载源上没有 {what} 的这个版本", "The download source doesn't have this version of {what}"),
            raw,
            l,
        ),
        Fault::NotOnWindows => Problem::user(
            tr!(l, "{what} 在 Windows 上装不了", "{what} can't be installed on Windows"),
            l.pick(
                "发布方没有给 Windows 版签名，Janus 没法确认程序的来源。换一种 Agent 来用。",
                "Its maker doesn't sign the Windows version, so Janus can't confirm where the program comes from. Use another agent.",
            ),
        ),
        Fault::Network => {
            let server = l.pick("下载运行组件的服务器", "the server runtimes download from");
            let p = net::reach(&format!("{raw}\n{log}"), Some(server), l)
                .unwrap_or_else(|| Problem::user(tr!(l, "连不上{server}", "Could not reach {server}"), ""));
            let fix = l.pick(
                "检查网络和代理后重试。设置过下载镜像的话，Janus 也会用那个镜像。",
                "Check the network and any proxy, then try again. If you set a download mirror, Janus uses it too.",
            );
            Problem { fix: fix.into(), ..p }
        }
        Fault::Unknown => return Problem::unknown(title, raw, l),
    };
    p.detail(raw)
}

/// An install that failed, kept only as its text (`raw` its error, `log` the install log's last
/// lines): what it comes down to is read from them.
pub fn read(raw: &str, log: &str, what: &str, title: &str, l: Lang) -> Problem {
    problem(classify(&format!("{raw}\n{log}")), raw, log, what, title, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_install_s_failure_says_what_the_mac_lacks() {
        let p = problem(Fault::NodeMissing, "找不到 Node（node）", "", "Codex", "", Lang::Zh);
        assert!(p.title.contains("需要 Node") && p.actions[0].to == Target::Link { url: NODE_URL.into() });
        assert_eq!(classify("Node 版本 v18.2.0 太旧，运行组件需要 Node 22.19 以上"), Fault::NodeTooOld);
        assert_eq!(classify("npm error code ENOSPC"), Fault::DiskFull);
        assert!(problem(Fault::DiskFull, "", "", "Codex", "", Lang::Zh).title.contains("磁盘"));
        assert_eq!(classify("npm error code EACCES\nnpm error syscall mkdir"), Fault::NoPermission);
        let unsigned = problem(Fault::NotOnWindows, "", "", "Grok", "", Lang::Zh);
        assert!(unsigned.title.contains("Grok 在 Windows 上装不了") && unsigned.fix.contains("签名"));
        let denied = problem(Fault::NoPermission, "", "", "Codex", "", Lang::Zh).fix;
        assert!(denied.contains(".janus") && denied.contains("~/") == (Os::HERE == Os::Macos), "{denied}");
        let net = "npm error code ETIMEDOUT\nnpm error network request to https://registry.npmjs.org/x failed";
        assert_eq!(classify(net), Fault::Network);
        assert_eq!(classify("安装命令失败（exit 1）"), Fault::Unknown);
        // The tool's output is read from the log, but neither it nor npm is in what is shown.
        let p = read("安装命令失败（exit 1），详见 claude.log", net, "Codex", "Codex 没装好", Lang::Zh);
        let shown = format!("{} {} {}", p.title, p.fix, p.detail);
        assert!(p.fix.contains("网络") && !shown.to_lowercase().contains("npm"), "{p:?}");
        assert_eq!(read("安装命令失败（exit 1）", "", "Codex", "Codex 没装好", Lang::Zh).title, "Codex 没装好");
    }

    /// Janus's own Node check says what it found as a fault, not as words to read back.
    #[test]
    fn a_node_check_s_fault_is_taken_as_it_is() {
        let err = anyhow::Error::new(Refused { fault: Fault::NodeTooOld, message: "whatever it says".into() })
            .context("安装失败");
        assert_eq!(fault(&err, "npm error code ENOSPC"), Fault::NodeTooOld);
        assert_eq!(fault(&anyhow::anyhow!("安装命令失败"), "npm error code ENOSPC"), Fault::DiskFull);
        let p = problem(Fault::InUse, "", "", "Codex", "更新没成功", Lang::Zh);
        assert!(p.title.contains("还有会话在用") && p.fix.contains("再装一次"), "{p:?}");
    }
}
