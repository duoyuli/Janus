//! An approval as the person reads it away from the computer: who asks and for which subtask, what the agent says
//! of it, then the command and what it changes. Only what the request holds: what it does not say is not
//! made up. The project and the run are in the line above it (`messages`).

use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_model::pending::{Approval, PendingFact};
use serde_json::Value;

/// The longest it gets: a message in a chat app, with room for the choices under it.
const READ_MAX: usize = 2400;

/// Request `o`, which the agent put as `d` (`approval.requested`'s data).
pub(super) fn words(o: &PendingFact, d: &Value, l: Lang) -> String {
    let approval = Approval::of(d);
    let whole = approval.as_read(d, l);
    let mut lines = vec![o.title.clone(), o.sub.clone(), clip(&whole, READ_MAX)];
    // What is decided on is not all there: said so, and what would be said after it is not lost.
    if whole.chars().count() > READ_MAX {
        lines.extend(approval.hidden_note(l));
        lines.push(tr!(
            l,
            "内容太长，这里没有写全。拿不准就先别批准，到电脑上的 Janus 里看完整的。",
            "Too long to show in full here. If unsure, do not approve it yet: read all of it in Janus on the computer."
        ));
    }
    lines.retain(|line| !line.is_empty());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_model::pending::PendingKind;
    use serde_json::json;

    fn asked() -> PendingFact {
        let mut o = PendingFact::new("k".into(), PendingKind::Approval, Some(1), true);
        o.title = "「Codex」等你拍板".into();
        o.sub = "T2 · 清理".into();
        o
    }

    #[test]
    fn it_says_who_asks_what_runs_and_what_changes() {
        let air = json!({ "jetbrains": { "air": { "permission": { "title": "删除构建目录", "description": "会删掉 build/ 下的所有文件" } } } });
        let d = json!({ "title": "rm -rf build", "rawInput": { "command": ["rm", "-rf", "build"] }, "meta": air });
        let want = "「Codex」等你拍板\nT2 · 清理\n删除构建目录\n会删掉 build/ 下的所有文件\nrm -rf build";
        assert_eq!(words(&asked(), &d, Lang::Zh), want);

        let d = json!({ "title": "Edit NOTES.md", "content": [{ "type": "diff", "path": "NOTES.md", "oldText": "a", "newText": "b" }] });
        let said = words(&asked(), &d, Lang::Zh);
        assert!(said.ends_with("Edit NOTES.md\n把 NOTES.md 里的\na\n改成\nb"), "{said}");
        // Nothing but a title: nothing is added to it.
        let mut bare = asked();
        bare.sub = String::new();
        assert_eq!(words(&bare, &json!({ "title": "Fetch" }), Lang::Zh), "「Codex」等你拍板\nFetch");
    }

    #[test]
    fn one_too_long_says_it_is_cut_and_keeps_the_warning() {
        let d = json!({ "title": "x", "rawInput": { "command": format!("echo \u{202e}{}", "a".repeat(5000)) } });
        let said = words(&asked(), &d, Lang::Zh);
        assert!(said.chars().count() < READ_MAX + 300, "{}", said.chars().count());
        assert!(said.contains("没有写全") && said.contains("看不见的字符"), "{said}");
    }
}
