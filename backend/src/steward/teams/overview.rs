//! The steward's overview (`overview`): what is at work across every team and chat, what waits on
//! the person and which runs failed or stopped, each with its id; in plain lines, as WeChat shows
//! them. Each part is what the app's own lists and inbox have (`App::listed`, `App::inbox`,
//! `App::loops`), not worked out again here.

use super::*;
use crate::engine::record::SoloKind;
use crate::inbox::InboxEntry;
use crate::inbox::entries::InboxKind;

/// The most runs, chats and entries each part lists.
const PART_MAX: usize = 30;

impl App {
    /// What is at work and what waits on the person, across every team and chat.
    // @project-doc docs/domains/20261206-steward_teams.md#teams
    pub(super) fn overview(&self, s: &Settings, l: Lang) -> Result<String> {
        use RecordStatus::*;
        let at = |kind: RecordKind, statuses: Vec<RecordStatus>| -> Result<_> {
            let page = RecordsPage {
                kind,
                team: None,
                statuses: Some(statuses),
                loop_id: None,
                before: None,
                limit: PART_MAX,
            };
            self.listed(self.db.records_page(&page)?.0, l)
        };
        let seen_only = tr!(l, "（不能派：只能看）", " (Off: seen only)");
        let mut runs: Vec<String> = at(RecordKind::Goal, vec![Queued, Starting, Running])?
            .iter()
            .map(|r| {
                let off = match &r.team {
                    Some(team) if s.team(team).open() => "",
                    _ => seen_only.as_str(),
                };
                let team = team_words(r.team_name.clone().unwrap_or_default(), l);
                format!("- {} · {team}{off} · {} · {}", r.row.id, r.title, r.label.text)
            })
            .collect();
        for v in self.loops(None)? {
            if v["status"]["phase"] == "awake" {
                let team = crate::engine::view::text(&v["team"]);
                let team = team_words(self.team(&team).map(|t| t.name).unwrap_or(team), l);
                runs.push(tr!(
                    l,
                    "- 值班 {} · {team} · {} · 醒着",
                    "- Loop {} · {team} · {} · awake",
                    crate::engine::view::text(&v["id"]),
                    crate::engine::view::text(&v["title"])
                ));
            }
        }
        let chats: Vec<String> = at(RecordKind::Solo(SoloKind::Chat), vec![Starting, Running])?
            .iter()
            .map(|r| -> Result<String> {
                let whose = self.chat_words(self.db.dispatch_of_run(&r.row.id)?.as_ref(), l);
                Ok(format!("- {} · {whose} · {} · {}", r.row.id, r.title, r.label.text))
            })
            .collect::<Result<_>>()?;
        let inbox = self.inbox(l, now_ms())?;
        let (stopped, waiting): (Vec<&InboxEntry>, Vec<&InboxEntry>) = inbox.pending.iter().partition(|e| {
            matches!(e.kind, InboxKind::Failed | InboxKind::Interrupted | InboxKind::ConsolidationFailed)
        });
        let entry = |e: &InboxEntry| -> Result<String> {
            let (place, off) = match self.held(s, &e.run)?.whose {
                Whose::Team { name, access } => {
                    let movable = access.open() && e.run_kind == RecordKind::Goal;
                    (team_words(name, l), if movable { "" } else { seen_only.as_str() })
                }
                Whose::StewardChat(d) => (self.chat_words(Some(&d), l), ""),
                Whose::PersonChat => (self.chat_words(None, l), ""),
            };
            let n = self.entry_number(e, l)?.map(|n| format!(" #{n}")).unwrap_or_default();
            let text = crate::base::text::one_line(&e.text, 200);
            let text = if text.is_empty() { String::new() } else { format!("：{text}") };
            Ok(format!("- {} · {place}{off} · {} · {}{n} · {}{text}", e.run, e.run_title, e.label, e.title))
        };
        let waiting: Vec<String> = waiting.iter().take(PART_MAX).map(|e| entry(e)).collect::<Result<_>>()?;
        let stopped: Vec<String> = stopped.iter().take(PART_MAX).map(|e| entry(e)).collect::<Result<_>>()?;
        let part = |title: String, lines: Vec<String>| match lines.is_empty() {
            true => format!("{title}{}", tr!(l, "：没有", ": none")),
            false => format!("{title}（{}）：\n{}", lines.len(), lines.join("\n")),
        };
        let mut out = vec![
            part(tr!(l, "在做的任务和值班", "Runs and Loops at work"), runs),
            part(tr!(l, "在做的对话", "Chats at work"), chats),
            part(tr!(l, "等用户处理的", "Waiting on the person"), waiting),
            part(tr!(l, "失败或中断的", "Failed or stopped"), stopped),
        ];
        if !inbox.later.is_empty() {
            out.push(tr!(l, "用户推迟了 {} 件。", "The person put {} off for later.", inbox.later.len()));
        }
        Ok(out.join("\n\n"))
    }

    /// A chat as the overview names it: whom the steward started it with (`d`, what it wrote for
    /// it), or one the person started, which it only sees.
    fn chat_words(&self, d: Option<&Dispatch>, l: Lang) -> String {
        match d {
            Some(d) => tr!(l, "你开的{}", "{}, started by you", self.passed(d).words(l)),
            None => tr!(l, "用户自己开的对话（只能看）", "a chat the person started (seen only)"),
        }
    }

    /// The #N the person answers inbox entry `e` by: the team message still in the conversation
    /// about the request it is; none for anything else.
    pub(super) fn entry_number(&self, e: &InboxEntry, l: Lang) -> Result<Option<i64>> {
        let InboxKind::Pending(_) = e.kind else { return Ok(None) };
        let Some(row) = self.db.record(&e.run)? else { return Ok(None) };
        let what = e.key.split_once('/').map_or("", |(_, what)| what);
        let asks = self.run_asks(&row, l)?;
        let Some(fact) = asks.pending.iter().find(|f| f.key == what && !f.decision.is_empty()) else {
            return Ok(None);
        };
        self.db.team_message_about(&e.run, &fact.decision)
    }
}

/// A team as the overview names it, the way the conversation does: 「name」团队, the name team.
fn team_words(name: String, l: Lang) -> String {
    PassedTo::Team { team: name }.words(l)
}
