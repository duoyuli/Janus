//! How a routine comes to hold: the steward proposes it, or a change of one, for what the person
//! just said; it says back what it understood; the person agrees, and Janus says what holds from
//! then on, from what is kept, not from the model's words.

use super::*;
use crate::agent::tools::{Tool, log, tool};
use crate::agent::work::Wake;
use crate::store::activity::{ActivityData, RoutineChangedLog};
use crate::store::projects::StewardProjectsDb;
use crate::store::{Message, MessageKind, StewardDb};
use janus_base::util::new_id;

/// Whether `text`, one of the person's messages, may be words to the proposals, which Janus
/// answers, not the model.
pub(crate) fn to_routines(said: &Message) -> bool {
    said.images.is_empty() && routine_words(&said.text).is_some()
}

/// `text` without what ends a sentence, in small letters.
fn plain(text: &str) -> String {
    text.trim().trim_end_matches(|c: char| "。！!.~～ ".contains(c)).to_lowercase()
}

/// Whether the words are a yes and nothing else: to whatever was just asked for.
pub(crate) fn bare_yes(text: &str) -> bool {
    matches!(plain(text).as_str(), "好" | "好的" | "可以" | "确认" | "行" | "ok" | "yes" | "同意" | "agree")
}

/// What the person's words say to the proposals: agree or not, and the number, or the only one.
fn routine_words(text: &str) -> Option<(bool, Option<i64>)> {
    if bare_yes(text) {
        return Some((true, None));
    }
    let t = plain(text);
    let (yes, rest) = if let Some(r) = t.strip_prefix("不同意").or_else(|| t.strip_prefix("disagree")) {
        (false, r)
    } else {
        (true, t.strip_prefix("同意").or_else(|| t.strip_prefix("agree"))?)
    };
    match rest.trim().trim_start_matches('#').trim() {
        "" => Some((yes, None)),
        n => n.parse().ok().map(|n| (yes, Some(n))),
    }
}

/// The routines' tools, as the model reads them.
pub(crate) fn definitions(l: Lang) -> Vec<Value> {
    let texts = json!({ "type": "array", "items": { "type": "string" } });
    vec![
        tool(
            Tool::ProposeRoutine,
            tr!(
                l,
                "提议以后定期写一份东西：用户要你一直照做的。用户同意才生效，你不能替他同意。什么时候做二选一：按时间写 cron；按新收进的内容写 sources（信息源的名字或 id，空着是任何信息源）和 words（内容里有任何一个就算，中英文和常见的不同写法都列上）。look 写到时候看哪些东西，deliver 写交出什么样的草稿。改一条已有的，或改还没同意的提议，把它的编号写进 change，其余各项照改完的样子写全。",
                "Propose something to write regularly: what the person wants from you from now on. It holds only once they agree, and you cannot agree for them. When it is done is one of two: by the clock, `cron`; or as items come in, `sources` (names or ids; empty for any) and `words` (an item holding any of them counts: list both languages and the usual spellings). `look` says what to look at then, `deliver` what draft to write. To change one there is, or a proposal not agreed to yet, give its number in `change`, and everything else as it is to be."
            ),
            json!({
                "name": { "type": "string", "description": tr!(l, "短名字，如「周报」", "A short name, as in \"Weekly report\"") },
                "cron": { "type": "string", "description": tr!(l, "5 段：分 时 日 月 星期，按用户的时区，如 0 17 * * 5", "Five fields, minute hour day month weekday, in the person's time zone, as in 0 17 * * 5") },
                "sources": texts,
                "words": texts,
                "look": { "type": "string" },
                "deliver": { "type": "string" },
                "change": { "type": "integer" },
            }),
            &["name", "look", "deliver"],
        ),
        tool(
            Tool::SetRoutine,
            tr!(
                l,
                "按用户这一轮说的，暂停（pause）、恢复（resume）、删除（delete）你在定期写的一份，或现在写一份（run）。n 是它的编号。",
                "As the person says this turn: pause something you write regularly, resume it, delete it, or write one now (run). `n` is its number."
            ),
            json!({
                "n": { "type": "integer" },
                "to": { "type": "string", "enum": ["pause", "resume", "delete", "run"] },
            }),
            &["n", "to"],
        ),
        tool(
            Tool::WriteDraft,
            tr!(
                l,
                "交出这一份的全文，用 Markdown，开头不写标题和日期，界面上已经有了。它放在简报页和你们的对话里，不会发给别人。一次只交一份，再交就替换。",
                "Hand in this one, whole, in Markdown, with no title or date at its top: the page has them. It goes on the briefs page and in the conversation with the person, and to nobody else. One a time: another replaces it."
            ),
            json!({ "text": { "type": "string" } }),
            &["text"],
        ),
        tool(
            Tool::NothingToDraft,
            tr!(
                l,
                "这次没有值得写的：why 用一句话说明。用户不会被打扰，只在简报页的这一份上看得到。",
                "Nothing is worth writing this time: `why` in one sentence. The person is not disturbed; only its place on the briefs page says so."
            ),
            json!({ "why": { "type": "string" } }),
            &["why"],
        ),
    ]
}

impl Steward {
    /// The conversation's tools on routines, on what the person said this turn; under `acting`.
    pub(crate) fn routine_tool(&self, wake: &mut Wake, tool: Tool, args: &Value, l: Lang) -> Result<String> {
        match tool {
            Tool::ProposeRoutine => self.propose_routine(wake, args, l),
            Tool::SetRoutine => self.set_routine_tool(wake, args, l),
            other => bail!("没有这个工具：{other}"),
        }
    }

    fn propose_routine(&self, wake: &Wake, args: &Value, l: Lang) -> Result<String> {
        let said = wake.said.as_ref().context("只有用户在对话里要你做时才能提议")?;
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        let list = |k: &str| -> Vec<String> {
            args[k].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(str::to_string).collect()
        };
        let (sources, words) = (list("sources"), list("words"));
        let trigger = match s("cron") {
            cron if cron.is_empty() => Trigger::Items { sources, words },
            cron if sources.is_empty() && words.is_empty() => Trigger::Schedule { cron },
            _ => bail!("cron 和 sources、words 只能写一种：按时间做，或按新收进的内容做"),
        };
        let terms =
            self.checked_terms(RoutineTerms { name: s("name"), trigger, look: s("look"), deliver: s("deliver") })?;
        // A proposal not agreed to yet gives way to the new one, and what it was to change stays.
        let (replaces, instead) = match args["change"].as_i64().filter(|n| *n > 0) {
            None => (None, self.same_proposal(&said.id, &terms.name)?),
            Some(n) => match self.k.db.routine(n)? {
                Some(r) if r.state.kept() => (Some(n), None),
                Some(r) if r.state == RoutineState::Proposed => (r.replaces, Some(n)),
                _ => bail!(gone(n)),
            },
        };
        let n = self.k.db.propose_routine(&terms, replaces, instead, (&said.id, said.via), now_ms())?;
        self.steward_changed();
        let when = self.routine_when(&terms.trigger, l)?;
        let next = self.routine_next_words(&terms.trigger, l);
        let next = next.map(|n| tr!(l, "（{n}）", " ({n})")).unwrap_or_default();
        // Said word for word, so one value: 「同意3」.
        let agree = match l {
            Lang::Zh => format!("同意{n}"),
            Lang::En => format!("agree {n}"),
        };
        Ok(tr!(
            l,
            "已提议（编号 {n}），用户同意才生效。在回答里把这几样照实念给用户核对：\n- 什么时候：{when}{next}\n- 看什么：{}\n- 写成：{}\n再说：到时候只写草稿，不会发出去；在应用里点「同意」，或回复「{agree}」；要改就直接说。不要说已经生效。这条回答里不要提问，也不要写问号：有问号时，用户只回「好」不算同意。",
            "Proposed (number {n}); it holds only once the person agrees. In your answer, read these back to them as they are:\n- When: {when}{next}\n- Looks at: {}\n- Writes: {}\nThen say: it only drafts, nothing is sent; press Agree in the app or reply \"{agree}\"; to change it, just say so. Do not say it holds already. Ask nothing in this answer and use no question mark: with one, a bare \"ok\" does not agree to it.",
            terms.look,
            terms.deliver
        ))
    }

    /// The proposal still waiting that was made for the same message under the same name: a second
    /// call for it corrects the first.
    fn same_proposal(&self, said: &str, name: &str) -> Result<Option<i64>> {
        Ok(self
            .proposals()?
            .into_iter()
            .find(|r| r.said == said && r.replaces.is_none() && r.terms.name == name)
            .map(|r| r.n))
    }

    /// What the steward proposed that still waits for the person, oldest first.
    pub(crate) fn proposals(&self) -> Result<Vec<Routine>> {
        Ok(self.k.db.routines()?.into_iter().filter(|r| r.state == RoutineState::Proposed).collect())
    }

    fn set_routine_tool(&self, wake: &Wake, args: &Value, l: Lang) -> Result<String> {
        wake.said.as_ref().context("只有回答用户的消息时才能这样做")?;
        let n = args["n"].as_i64().context("n 要写它的编号")?;
        let act = args["to"].as_str().and_then(RoutineAct::parse);
        let to = match act {
            Some(RoutineAct::Pause) => RoutineState::Paused,
            Some(RoutineAct::Resume) => RoutineState::Active,
            Some(RoutineAct::Delete) => RoutineState::Deleted,
            Some(RoutineAct::Run) => {
                self.me.upgrade().context("管家正在退出")?.run_routine_now(n)?;
                return Ok(tr!(
                    l,
                    "已经开始写。写好后 Janus 放进对话和简报页；没有可写的，在简报页的这一份上看得到。",
                    "Begun. Janus puts it in the conversation and on the Briefs page once written; with nothing to write, its place on the Briefs page says so."
                ));
            }
            Some(RoutineAct::Agree | RoutineAct::Decline) | None => {
                bail!("to 只能是 pause、resume、delete 或 run；同意和不同意由用户自己说")
            }
        };
        let was = self.move_routine(n, to)?;
        let change = RoutineChangedLog { routine: n, name: was.terms.name.clone(), from: was.state, to };
        log(self, wake, ActivityData::RoutineChanged(change))?;
        self.steward_changed();
        let next = match to {
            RoutineState::Active => self.routine_next_words(&was.terms.trigger, l),
            _ => None,
        };
        Ok(tr!(
            l,
            "已经改好，用户能撤销。{}",
            "Done; the person can undo it. {}",
            next.map(|n| tr!(l, "{n}。", "{n}.")).unwrap_or_default()
        ))
    }

    /// The person agrees to proposal `n`: the routine that then holds.
    pub(super) fn agree_to_routine(&self, n: i64) -> Result<Routine> {
        let _acting = self.state.acting.lock().unwrap();
        self.steward_set_up()?;
        let p = self.k.db.routine(n)?.filter(|r| r.state == RoutineState::Proposed).context("这个提议已经处理过了")?;
        // A source may have gone, or stopped collecting, since it was proposed.
        self.checked_terms(p.terms)?;
        let holds = self.k.db.agree_routine(n, now_ms())?.context("这个提议已经处理过了")?;
        self.kept_routine(holds)
    }

    /// When the person's message `said` agrees to a proposal or turns it down (「同意3」; a bare
    /// yes only for the one proposal `before`, their message before it, was answered with), do it and
    /// say so without the model. None when it says nothing to the proposals: 「同意 #3」 answers what a
    /// run asked as #3 where there is such a request, and so does 「同意3」 with no proposal 3 waiting.
    pub(crate) fn answer_routine_words(
        &self,
        said: &Message,
        before: Option<&str>,
        still: impl Fn() -> bool,
    ) -> Result<Option<Message>> {
        let Some((yes, n)) = routine_words(&said.text).filter(|_| said.images.is_empty()) else { return Ok(None) };
        // Under `doing`'s lock, as clearing the conversation is.
        let _doing = self.state.doing.lock().unwrap();
        if !(self.k.db.has_message(&said.id)? && still()) {
            return Ok(None);
        }
        let l = self.k.language();
        let proposal = match n {
            Some(n) => {
                let of = self.k.db.routine(n)?.filter(|r| r.created_at <= said.at);
                let waits = of.as_ref().is_some_and(|r| r.state == RoutineState::Proposed);
                if (said.text.contains('#') || !waits)
                    && self
                        .k
                        .db
                        .team_message_numbered(n)?
                        .is_some_and(|(asked, at, _)| asked.kind.asks() && at <= said.at)
                {
                    return Ok(None);
                }
                of
            }
            None => {
                let mut waiting = self.proposals()?;
                waiting.retain(|r| Some(r.said.as_str()) == before && r.created_at <= said.at);
                match waiting.len() {
                    1 => waiting.pop(),
                    _ => return Ok(None),
                }
            }
        };
        let text = match proposal {
            None => tr!(l, "没有编号 {} 的提议。", "There is no proposal {}.", n.unwrap_or_default()),
            Some(p) if p.state != RoutineState::Proposed => {
                tr!(l, "提议 {} 已经处理过了，没有改。", "Proposal {} was dealt with already; nothing changed.", p.n)
            }
            Some(p) if yes => match self.agree_to_routine(p.n) {
                Ok(r) => self.routine_holds(&r, p.replaces.is_some(), l)?,
                Err(e) => tr!(l, "提议 {} 没能生效：{e:#}", "Proposal {} does not hold: {e:#}", p.n),
            },
            Some(p) => {
                self.k.db.set_routine(p.n, RoutineState::Proposed, RoutineState::Declined, now_ms())?;
                tr!(l, "好，提议 {} 不要了。", "Fine, proposal {} is dropped.", p.n)
            }
        };
        let m = Message {
            id: new_id("a"),
            kind: MessageKind::Reply,
            text,
            // After the person's message even within its millisecond, so it reads after it.
            at: now_ms().max(said.at + 1),
            via: said.via,
            images: vec![],
            looked: vec![],
            calls: vec![],
            pages: vec![],
        };
        let kept = self.k.db.add_reply(&said.id, &[], &m)?;
        self.steward_changed();
        Ok(kept.then_some(m))
    }

    /// What holds from now on, as Janus says it once the person agreed.
    fn routine_holds(&self, r: &Routine, changed: bool, l: Lang) -> Result<String> {
        let (name, when) = (&r.terms.name, self.routine_when(&r.terms.trigger, l)?);
        let next = match r.state {
            RoutineState::Paused => {
                Some(tr!(l, "它还暂停着，打开后才会写", "It is still paused and is written once turned on"))
            }
            _ => self.routine_next_words(&r.terms.trigger, l),
        };
        let next = next.map(|n| tr!(l, "{n}。", "{n}. ")).unwrap_or_default();
        let head = match changed {
            true => tr!(l, "「{name}」改好了", "“{name}” is changed"),
            false => tr!(l, "好，以后定期写「{name}」", "“{name}” is written from now on"),
        };
        Ok(tr!(
            l,
            "{head}。\n- 什么时候：{when}\n- 看什么：{}\n- 写成：{}\n\n{next}写好放进对话和简报页，不会发出去。在简报页能暂停、修改、删除，也能现在写一份。",
            "{head}.\n- When: {when}\n- Looks at: {}\n- Writes: {}\n\n{next}It goes into the conversation and on the Briefs page, and is sent nowhere. Pause, change or delete it, or write one now, on the Briefs page.",
            r.terms.look,
            r.terms.deliver
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_to_a_proposal_are_read_only_when_plain() {
        assert_eq!(routine_words("同意3"), Some((true, Some(3))));
        assert_eq!(routine_words(" 不同意 #12。"), Some((false, Some(12))));
        assert_eq!(routine_words("Agree 4"), Some((true, Some(4))));
        assert_eq!(routine_words("disagree 4"), Some((false, Some(4))));
        assert_eq!(routine_words("好的！"), Some((true, None)));
        assert_eq!(routine_words("不同意"), Some((false, None)));
        // Anything more is a message for the model.
        for more in ["同意，不过改到周四", "同意3，再加一条", "我同意你的看法", "好，下一件", "派3", "agreed on Monday"]
        {
            assert_eq!(routine_words(more), None, "{more}");
        }
    }
}
