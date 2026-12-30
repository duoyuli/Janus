//! What sessions are told of dispatched work, in their system layer: the chat that hands it out, how
//! what comes back is checked and merged; whoever does it in a copy, what to leave there.

use crate::Solos;
use crate::solo::Solo;
use crate::solo::copy::ChatCopy;
use janus_base::lang::Lang;
use janus_base::text::short_sha;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::worktrees::Checkout;
use janus_session::RecordSnapshot;

impl Solos {
    /// What the chat `solo`, which dispatches work, is told of it.
    pub(crate) fn dispatch_guide(&self, solo: &Solo) -> String {
        let l = solo.hub.lang;
        let top = Checkout::of(&solo.hub.workdir).ok().flatten().map(|c| c.top);
        let mut said = l
            .pick(
                "你可以用 dispatch 把事情派出去。结果会作为消息送来：开头写着是哪件事交回来的，那不是用户说的话。消息在你这一轮结束之后才送得到，在这一轮里等或反复查都等不来：派完没有别的事可做，就告诉用户派了什么，结束这一轮。",
                "You can hand work out with dispatch. What comes of it is sent to you as a message that begins by naming the work; it is not the user speaking. It reaches you only after your turn ends, so waiting or checking again and again in this turn brings nothing: once you have handed the work out and have nothing else to do, tell the user what you handed out and end the turn.",
            )
            .to_string();
        said.push_str("\n\n");
        said.push_str(&match top {
            None => l
                .pick(
                    "这个文件夹不是 Git 仓库：派出的人直接改里面的文件，所以一次只能派一件。",
                    "This folder is not a Git repository: whoever you hand work to changes its files directly, so only one piece goes out at a time.",
                )
                .to_string(),
            Some(top) => {
                let top = top.display();
                tr!(
                    l,
                    "一个 Agent 做的事在自己的副本里改（用户仓库的 Git worktree），由你核对和合并，不用再问用户；团队的任务自己核对、自己合并。
合并：它的提交要在用户分支的最新提交之上，不是就发回去，让它跟上、解决冲突、重跑测试。看过没问题，在用户的文件夹 {top} 里运行 `git merge --ff-only <它的提交>`。dispatched 写着有别的活正在直接改这个文件夹（folderBusy）时，等它结束再合并。
git 拒绝合并时：分支又往前走了，就发回去再跟上一次。用户没提交的文件挡住了，先和副本里 carried 那个提交里的同名文件比：一模一样，内容已经在提交里，换成提交里的版本再合；不一样就不要动，告诉用户是哪几个文件。
合并带着 carried 的改动时，告诉用户其中包含他原来没提交的几个文件。
不推送、不发布，除非用户开口。",
                    "One Agent's work is changed in a copy of its own (a Git worktree of the user's repository), and you check it and merge it without asking the user again; a team's run checks and merges its own.
To merge: its commit has to be on top of the latest commit of the user's branch. If it is not, send it back to catch up, resolve conflicts and run the tests again. Once you have looked and it is right, run `git merge --ff-only <its commit>` in the user's folder {top}. While dispatched says other work is changing that folder directly (folderBusy), wait for that to end first.
When git refuses: if the branch moved on, send it back to catch up once more. If files the user has not committed are in the way, compare each with the one in the copy's carried commit: exactly the same means its content is committed already, so replace it with the committed version and merge; otherwise leave it alone and tell the user which files it is.
When what you merge includes carried, tell the user it contains the files they had not committed.
Do not push or publish unless the user asks."
                )
            }
        });
        let to = l.pick(
            "默认派给一个 Agent，互不相干的几件分别派。一个 Agent 做不下来的大活（几部分互相依赖、要几个人分工对齐、要有人专门挑错）整件派给团队，由团队去拆，不要自己拆开逐件派。用户点名团队或某个 Agent 时照办，管家转来的也算。\n可以派给：",
            "By default work goes to one Agent, and pieces that have nothing to do with each other go out separately. Big work one Agent cannot manage (parts that depend on each other, several people who have to agree, someone whose job is to find faults) goes to a team as a whole: the team splits it, you do not hand it out part by part. When the user names a team or an Agent, themselves or through their steward, it goes there.\nWho there is:",
        );
        said.push_str(&format!("\n\n{to}\n{}", self.roster(l)));
        said
    }

    /// Who work can go to, one a line with the id: the Agents that can work now, and the teams.
    pub(super) fn roster(&self, l: Lang) -> String {
        let read = |what| format!("reading who work can be dispatched to: {what}");
        let agents = janus_base::config::logged(self.agents.agents(), &read("Agents")).unwrap_or_default();
        let mut lines = vec![];
        for a in agents.iter().filter(|a| a.ready()) {
            // It still takes work, which waits for the person then.
            let out = a.agent.out_of_quota_at.map(|_| l.pick("，额度用完了", ", out of quota")).unwrap_or_default();
            lines.push(tr!(l, "- {}（{}）：Agent{out}", "- {} ({}): an Agent{out}", a.agent.name, a.agent.id));
        }
        if lines.is_empty() {
            let none = l.pick(
                "- 现在没有能用的 Agent：告诉用户到设置的「Agent」里接入一个，或检查已有的",
                "- No Agent can work now: tell the user to add one, or check those there are, under Agents in Settings",
            );
            lines.push(none.into());
        }
        for p in janus_base::config::logged(self.library.presets(), &read("teams")).into_iter().flatten() {
            lines.push(tr!(l, "- {}（{}）：团队", "- {} ({}): a team", p.name, p.id));
        }
        lines.join("\n")
    }

    /// What whoever works in `copy` for the chat that dispatched `solo` is told of it; `None` for a chat no
    /// other one dispatched.
    pub(crate) fn work_guide(&self, solo: &Solo, copy: Option<&ChatCopy>) -> Option<String> {
        let row = janus_base::config::logged(self.k.db.record(&solo.hub.id), "reading a dispatched chat").flatten()?;
        let chat = janus_base::config::logged(self.k.db.record(row.origin.chat_id()?), "reading who dispatched it");
        let snapshot = chat.flatten().and_then(|r| RecordSnapshot::of(&r.snapshot).ok());
        let lead = snapshot.and_then(|s| s.members().iter().find(|m| m.lead).map(|m| m.name.clone()));
        Some(work_words(&lead.unwrap_or_default(), copy, solo.hub.lang))
    }
}

/// `Solos::work_guide`, the chat's digital employee being called `name`.
fn work_words(name: &str, copy: Option<&ChatCopy>, l: Lang) -> String {
    let mut said = tr!(
        l,
        "这件事是接口人「{name}」派给你的，由接口人替用户核对结果。写着来自接口人的消息不是用户本人说的；没有写明的才是用户。你每一轮的回复会送给接口人：写清做完了什么、怎样验证的、还差什么。",
        "“{name}” handed you this work and checks what comes of it for the user. Messages that say they are from them are not the user's; those that do not are. Your reply to each turn is sent to them: say what is done, how you checked it, and what is missing."
    );
    let Some(copy) = copy else { return said };
    let top = copy.snap.repo.display();
    let there =
        copy.snap.branch.clone().unwrap_or_else(|| {
            l.pick("用户文件夹里检出的提交", "the commit checked out in the user's folder").to_string()
        });
    said.push_str("\n\n");
    said.push_str(&tr!(
        l,
        "你在一个副本里工作：它是用户仓库的 Git worktree，处于 detached HEAD。用户的文件夹是 {top}，不要改那里的文件，也不要合并进去，合并由接口人做。不推送。
交回之前：把改动提交在副本里，跟上 {there} 的最新提交，有冲突就在副本里解决，两边的改动都留住，再跑一遍测试。",
        "You work in a copy: a Git worktree of the user's repository, on a detached HEAD. The user's folder is {top}; do not change files there or merge into it, they do that. Do not push.
Before you hand it back: commit your changes in the copy, catch up with the latest commit of {there}, resolve any conflict in the copy keeping both sides' changes, and run the tests again."
    ));
    if let Some(c) = copy.snap.carried_commit().map(short_sha) {
        said.push_str(&tr!(
            l,
            "\n用户没提交的内容已经单独做成提交 {c} 带了进来，从那里接着做。",
            "\nWhat the user had not committed was made into a commit of its own, {c}, and brought in: go on from there."
        ));
    } else {
        said.push_str(l.pick(
            "\n用户的文件夹里可能有没提交的内容，这里没有带进来；做这件事需要它们时，在回复里说明。",
            "\nThe user's folder may have changes not committed, which were not brought in; say so in your reply when the work needs them.",
        ));
    }
    said
}
