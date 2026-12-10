//! Installing an Agent's runtime (npm, Node) that failed: Node missing or too old, no network to
//! the npm registry, no room on the disk, no right to write. What the person reads names no npm,
//! package or command (`docs/architecture/20261031-runtimes.md`): the tool's output is read to
//! know which, and left to the log.

use super::{Problem, Target, net, says};
use crate::base::lang::{Lang, tr};

const NODE_URL: &str = "https://nodejs.org/";

/// What `raw`, the install's error, comes down to for `what` (the Agent being installed); none
/// when it is none of the known ones.
pub fn failed(raw: &str, what: &str, l: Lang) -> Option<Problem> {
    let p = if says(raw, &["找不到 node", "node: command not found", "node: not found", "env: node"]) {
        Problem::user(
            tr!(
                l,
                "安装 {what} 需要 Node，但这台 Mac 上没有找到",
                "Installing {what} needs Node, which this Mac doesn't have"
            ),
            l.pick(
                "从 nodejs.org 装 Node 22.19 或更新的版本，装好后回来重试。",
                "Install Node 22.19 or later from nodejs.org, then come back and try again.",
            ),
        )
        .action(l.pick("打开 nodejs.org", "Open nodejs.org"), Target::Link { url: NODE_URL.into() })
    } else if says(raw, &["太旧", "too old", "unsupported engine", "ebadengine"]) {
        Problem::user(
            l.pick("Node 版本太旧了", "Node is too old"),
            l.pick(
                "从 nodejs.org 装 Node 22.19 或更新的版本，装好后回来重试。",
                "Install Node 22.19 or later from nodejs.org, then come back and try again.",
            ),
        )
        .action(l.pick("打开 nodejs.org", "Open nodejs.org"), Target::Link { url: NODE_URL.into() })
    } else if says(raw, &["enospc", "no space left"]) {
        Problem::user(
            l.pick("磁盘空间不够了", "The disk is full"),
            l.pick("清出一些空间后重试。", "Free up some space, then try again."),
        )
    } else if says(raw, &["eacces", "eperm", "permission denied", "operation not permitted"]) {
        Problem::user(
            tr!(l, "没有权限写入 {what} 的安装目录", "No permission to write {what}'s install folder"),
            l.pick(
                "Janus 把运行组件装在 ~/.janus 下。确认这个文件夹属于你自己（不是用 sudo 建的），再重试。",
                "Janus installs runtimes under ~/.janus. Make sure that folder belongs to you (not created with sudo), then try again.",
            ),
        )
    } else if says(raw, &["e404", "404 not found", "no matching version", "etarget"]) {
        Problem::janus(
            tr!(l, "下载源上没有 {what} 的这个版本", "The download source doesn't have this version of {what}"),
            raw,
            l,
        )
    } else if says(
        raw,
        &[
            "etimedout",
            "econnreset",
            "enotfound",
            "eai_again",
            "network",
            "registry.npmjs.org",
            "socket hang up",
            "self_signed_cert",
            "unable_to_get_issuer_cert",
        ],
    ) {
        let server = l.pick("下载运行组件的服务器", "the server runtimes download from");
        let p = net::reach(raw, Some(server), l)
            .unwrap_or_else(|| Problem::user(tr!(l, "连不上{server}", "Could not reach {server}"), ""));
        let fix = l.pick(
            "检查网络和代理后重试。设置过下载镜像的话，Janus 也会用那个镜像。",
            "Check the network and any proxy, then try again. If you set a download mirror, Janus uses it too.",
        );
        Problem { fix: fix.into(), ..p }
    } else {
        return None;
    };
    Some(p.detail(raw))
}

/// An install that failed, as the person reads it: `raw` its error in Janus's words, `log` the
/// install log's last lines with the tool's output, read only to know what went wrong. `title`
/// says it when it is none of the known ones.
pub fn read(raw: &str, log: &str, what: &str, title: &str, l: Lang) -> Problem {
    match failed(&format!("{raw}\n{log}"), what, l) {
        Some(p) => p.detail(raw),
        None => Problem::unknown(title, raw, l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_install_s_failure_says_what_the_mac_lacks() {
        let p = failed("找不到 Node（node），安装 Codex 的运行组件需要它", "Codex", Lang::Zh).unwrap();
        assert!(p.title.contains("需要 Node") && p.actions[0].to == Target::Link { url: NODE_URL.into() });
        assert!(failed("Node 版本 v18.2.0 太旧，运行组件需要 Node 22.19 以上", "Codex", Lang::Zh).is_some());
        assert!(failed("npm error code ENOSPC", "Codex", Lang::Zh).unwrap().title.contains("磁盘"));
        assert!(
            failed("npm error code EACCES\nnpm error syscall mkdir", "Codex", Lang::Zh)
                .unwrap()
                .fix
                .contains("~/.janus")
        );
        let net = "npm error code ETIMEDOUT\nnpm error network request to https://registry.npmjs.org/x failed";
        assert!(failed(net, "Codex", Lang::Zh).unwrap().fix.contains("镜像"));
        assert!(failed("安装命令失败（exit 1）", "Codex", Lang::Zh).is_none());
        // The tool's output is read from the log, but neither it nor npm is in what is shown.
        let p = read("安装命令失败（exit 1），详见 claude.log", net, "Codex", "Codex 没装好", Lang::Zh);
        let shown = format!("{} {} {}", p.title, p.fix, p.detail);
        assert!(p.fix.contains("网络") && !shown.to_lowercase().contains("npm"), "{p:?}");
        assert_eq!(read("安装命令失败（exit 1）", "", "Codex", "Codex 没装好", Lang::Zh).title, "Codex 没装好");
    }
}
