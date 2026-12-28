//! A git command that failed, read from its stderr: the sign-in it lacks, the name it wants, the
//! remote that moved on, the conflict in the way. Most are fixed in a terminal in the repository.

use super::{Problem, net, says};
use crate::here;
use crate::lang::Lang;

/// What git says when the remote wants a sign-in it has none for, or not one it takes.
const SIGNED_OUT: &[&str] = &[
    "permission denied (publickey)",
    "host key verification failed",
    "authentication failed",
    "could not read username",
    "could not read password",
    "terminal prompts disabled",
    "invalid username or password",
    "the requested url returned error: 403",
];

/// Whether git's words `raw` say that it lacks a sign-in.
pub fn signed_out(raw: &str) -> bool {
    says(raw, SIGNED_OUT)
}

/// What `raw`, git's own words, comes down to; none when it is none of the known ones.
pub fn failed(raw: &str, l: Lang) -> Option<Problem> {
    let p = if says(raw, &["please tell me who you are", "empty ident", "unable to auto-detect email"]) {
        Problem::user(
            l.pick("git 还不知道提交该署谁的名字", "git doesn't know whose name to put on commits"),
            l.pick(
                "在终端运行 git config --global user.name \"你的名字\" 和 git config --global user.email \"你的邮箱\"，再重试。",
                "In a terminal, run git config --global user.name \"Your Name\" and git config --global user.email \"you@example.com\", then try again.",
            ),
        )
    } else if signed_out(raw) {
        Problem::user(
            l.pick("git 没能用你的身份连上远端仓库", "git could not sign in to the remote repository"),
            l.pick(
                "在终端进入这个仓库运行一次 git fetch，按提示登录或配好 SSH 密钥；能在终端拉取后，回来重试。",
                "In a terminal, run git fetch in this repository and sign in or set up an SSH key as asked; once that works, try again here.",
            ),
        )
    } else if says(
        raw,
        &["repository not found", "does not appear to be a git repository", "the requested url returned error: 404"],
    ) {
        Problem::user(
            l.pick("找不到远端仓库", "The remote repository was not found"),
            l.pick(
                "核对仓库地址，并确认你的账号有权访问它。",
                "Check the repository's address and that your account can access it.",
            ),
        )
    } else if says(raw, &["non-fast-forward", "fetch first", "updates were rejected", "[rejected]"]) {
        Problem::user(
            l.pick("远端仓库有你本地没有的新提交", "The remote has commits you don't have locally"),
            l.pick(
                "先在仓库里拉取并合并远端的改动（git pull），再重试推送。",
                "Pull and merge the remote's changes in the repository (git pull) first, then push again.",
            ),
        )
    } else if says(
        raw,
        &["conflict (", "automatic merge failed", "merge conflict", "unmerged files", "you have unmerged paths"],
    ) {
        Problem::user(
            l.pick("合并时有冲突", "The merge has conflicts"),
            l.pick(
                "打开仓库解决冲突的文件并提交，再回来重试。",
                "Open the repository, resolve the conflicting files and commit, then try again.",
            ),
        )
    } else if says(raw, &["would be overwritten", "your local changes", "please commit your changes or stash them"]) {
        Problem::user(
            l.pick("仓库里有没提交的改动挡住了这一步", "Uncommitted changes in the repository are in the way"),
            l.pick(
                "先在仓库里提交或暂存（git stash）这些改动，再重试。",
                "Commit or stash (git stash) those changes in the repository first, then try again.",
            ),
        )
    } else if says(raw, &["index.lock", "another git process"]) {
        Problem::wait(
            l.pick("另一个 git 操作正在使用这个仓库", "Another git operation is using this repository"),
            l.pick(
                "等它结束后重试；确定没有 git 在运行的话，删掉仓库里的 .git/index.lock。",
                "Try again when it finishes; if nothing is running git, delete .git/index.lock in the repository.",
            ),
        )
    } else if says(raw, &["no space left on device", "disk quota exceeded"]) {
        Problem::user(
            l.pick("磁盘空间不够了", "The disk is full"),
            here!(
                l,
                "腾出这台 Mac 的磁盘空间后重试。Git 仓库上的每个任务都有一份仓库的副本，删除不再需要的任务，就会移除它们的副本。",
                "Free up space on this Mac, then try again. Each task on a Git repository has its own copy of the repository; deleting the tasks you no longer need removes theirs.",
            ),
        )
    } else if says(raw, &["not a git repository"]) {
        Problem::user(
            l.pick("这个文件夹不是 git 仓库", "This folder is not a git repository"),
            l.pick(
                "换一个 git 仓库的文件夹，或在终端里对它运行 git init。",
                "Pick a folder that is a git repository, or run git init in it from a terminal.",
            ),
        )
    } else {
        net::reach(raw, Some(l.pick("远端仓库", "the remote repository")), l)?
    };
    Some(p.detail(raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_s_own_words_become_what_to_run() {
        let who = "git commit：Author identity unknown\n\n*** Please tell me who you are.";
        assert!(failed(who, Lang::Zh).unwrap().fix.contains("user.email"));
        let key =
            "git push：git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository.";
        assert!(failed(key, Lang::Zh).unwrap().title.contains("没能用你的身份"));
        let behind = "git push： ! [rejected]        main -> main (fetch first)\nerror: failed to push some refs";
        assert!(failed(behind, Lang::En).unwrap().fix.contains("git pull"));
        assert!(failed("CONFLICT (content): Merge conflict in a.txt", Lang::Zh).unwrap().title == "合并时有冲突");
        assert!(failed("fatal: Unable to create '/r/.git/index.lock': File exists.", Lang::Zh).is_some());
        assert!(failed("fatal: not a git repository (or any of the parent directories): .git", Lang::Zh).is_some());
        let full = "创建任务的独立副本失败: git worktree add --quiet --detach /w 4baa826：error: unable to create file a.pdf: No space left on device\nfatal: cannot create directory at 'b': No space left on device";
        let p = failed(full, Lang::Zh).unwrap();
        assert!(
            p.title == "磁盘空间不够了" && p.fix.contains("删除") && p.detail.ends_with("No space left on device"),
            "{p:?}"
        );
        assert!(failed("fatal: bad object HEAD", Lang::Zh).is_none());
    }
}
