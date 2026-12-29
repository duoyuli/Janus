//! The person asks for the merge: they saw a delivery whose result is on no branch (or want it on
//! another) and said so in the run's conversation, and the lead has Janus do it (`merge`). The
//! lead names the words it goes by, and Janus checks that they are the person's own, said in this
//! run after the last delivery; whether they mean the merge is the lead's to judge. What was left
//! unresolved then counts as let be. It is merged the way a delivery is (`merge`).

use super::actions::handed_back;
use super::merge::{MergedBack, WaitsFor, after, merged_data, on_branch, the_branch};
use super::*;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::log::ev;
use janus_model::run::merge::{Asked, commit_message};
use janus_model::run::status::MergeState;
use janus_model::worktrees::{moved_on, own_branch};
use janus_session::action::By;

/// Something the person said to the lead, or did not say themselves.
struct Word {
    id: String,
    seq: i64,
    text: String,
    /// Who it is from when it is not their own.
    not_theirs: Option<&'static str>,
}

impl Runs {
    /// Whether the person's next words may ask for the merge: `run` is delivered, and its result is
    /// on no branch. The lead then reads which message they are (`goes_by`).
    pub(super) fn unmerged(&self, run: &Run) -> bool {
        run.commits()
            && run.hub.st.lock().unwrap().status == RecordStatus::Delivered
            && janus_base::config::logged(self.k.db.last_delivery(&run.hub.id), "reading the last delivery")
                .flatten()
                .and_then(|e| MergeState::of_delivery(&e.data?))
                .is_some_and(MergeState::off_branch)
    }

    /// The words of the person's a merge that has not come about yet goes by (`run.merge_asked`).
    pub(super) fn asked_unmerged(&self, run_id: &str) -> Option<Asked> {
        let kinds = [EventKind::RunMergeAsked, EventKind::RunMerged];
        let last = janus_base::config::logged(self.k.db.events_of_kinds(run_id, &kinds), "reading an asked merge")?
            .pop()
            .filter(|e| e.kind() == EventKind::RunMergeAsked)?;
        Asked::of(&last.data?)
    }

    /// `janus.merge`: bring the delivered result to its branch because the person asked for it in
    /// `message`, or put it on the new branch `branch`. A result that is as it was delivered goes
    /// at once; one the lead changed since goes with the next delivery, once it is critiqued, and
    /// so does one that stops on something the lead resolves first.
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_merge_asked
    // @project-doc docs/operations/20261031-security.md#merge_on_request
    pub fn board_merge(&self, run: &Run, args: &Value) -> Result<String, String> {
        let lang = run.hub.lang;
        if !run.commits() {
            return Err(lang
                .pick(
                    "这个任务直接在用户的文件夹里做，改动已经在那里了，没有要合并的",
                    "This run works in the user's folder itself: its changes are there already, with nothing to merge",
                )
                .into());
        }
        if run.hub.st.lock().unwrap().status != RecordStatus::Delivered {
            return Err(lang
                .pick(
                    "这一轮还没交付，没有可合并的结果：做完交付时，没有没解决的问题 Janus 就自动合并；还有的，等用户看过交付再说",
                    "This round is not delivered yet, so there is no result to merge: when it is, Janus merges it by itself unless something is unresolved; if something is, the user sees the delivery first",
                )
                .into());
        }
        let asked = self.words_for(run, args["message"].as_str().unwrap_or_default().trim())?;
        let branch = args["branch"].as_str().map(str::trim).filter(|b| !b.is_empty());
        match (&run.worktree, &run.direct) {
            (Some(w), _) => self.merge_as_asked(run, w, asked, branch).map_err(|err| format!("{err:#}")),
            (None, Some(direct)) => self.commit_as_asked(run, direct, asked, branch),
            (None, None) => Ok(String::new()),
        }
    }

    /// `board_merge` for a run that changes the person's folder itself: what is there is committed, what is
    /// unresolved let be.
    fn commit_as_asked(
        &self,
        run: &Run,
        direct: &Direct,
        asked: Asked,
        branch: Option<&str>,
    ) -> Result<String, String> {
        let (lang, on) = (run.hub.lang, &direct.branch);
        if branch.is_some_and(|b| b != on) {
            return Err(tr!(
                lang,
                "这个任务直接改用户的文件夹，只能提交到它开始时的分支 {on}。用户要放到别的分支时，说明可以在提交之后自己建分支。",
                "This run changes the user's folder itself, so it can only be committed to {on}, the branch it started on. If the user wants another branch, say they can make one after the commit."
            ));
        }
        // Left there by a turn a restart cut off, or by the person: theirs to say.
        if self.unmerged(run) && !direct.touched() {
            direct.answers_for_all();
        }
        let quote = clip(&asked.text, 80);
        let basis = self.basis(run, asked);
        if self.changed_since(run) {
            let text = format!("用户要求把改动提交到分支 {on}，依据：「{quote}」。下一次交付时提交");
            self.sessions.emit(run, ev(EventKind::RunMergeAsked, Actor::Lead, text).data(basis));
            return Ok(tr!(
                lang,
                "交付之后你又改过成果，现在不提交：这一轮结束后 Janus 找人挑错，再次交付时按用户的要求提交到 {on}。之后新发现的问题没解决时，仍会先不提交。",
                "You changed the result after the delivery, so it is not committed now: after this turn Janus has it critiqued, and the next delivery commits it to {on} as the user asked. An issue found from here on still holds it back until it is resolved."
            ));
        }
        let done = self.commit_at_delivery(&run.hub.id, &run.goal, &run.base_ref, direct);
        let note = self.direct_note(&run.hub.id, direct, &done);
        let state = done.state(false);
        match done {
            DeliveryMerge::Committed { mut data, .. } => {
                let at = short_sha(data["result"].as_str().unwrap_or_default()).to_string();
                data["asked"] = basis["asked"].clone();
                data["acceptedIssues"] = basis["acceptedIssues"].clone();
                data["note"] = json!(note);
                let text = format!("按用户的要求把改动提交到分支 {on}（提交 {at}），依据：「{quote}」");
                self.sessions.emit(run, ev(EventKind::RunMerged, Actor::Lead, text).data(data));
                Ok(tr!(
                    lang,
                    "{note}用户还要求推送的，现在推：git push origin {on}；没有说就不要推。",
                    "{note} If the user asked for a push too, push now: git push origin {on}. If they did not, do not push."
                ))
            }
            DeliveryMerge::Uncommitted { why, .. } => Err({
                let why = why.words(lang);
                tr!(
                    lang,
                    "没有提交：{why}。改动都在文件夹里。把原因告诉用户，问清怎么办；用户要你处理时，按用户说的用 git 做。",
                    "Not committed: {why}. The changes are all in the folder. Tell the user why and ask what to do; when they want you to deal with it, do as they say with git."
                )
            }),
            DeliveryMerge::Waiting(_) => {
                let mut basis = basis;
                basis["merge"] = json!({ "state": state, "note": note });
                let text = format!("用户要求把改动提交到分支 {on}，依据：「{quote}」。别的活离开文件夹后提交");
                self.sessions.emit(run, ev(EventKind::RunMergeAsked, Actor::Lead, text).data(basis));
                Ok(note)
            }
            _ => Ok(note),
        }
    }

    /// What a merge the person asked for in `asked` records: their words, and the issues let be.
    fn basis(&self, run: &Run, asked: Asked) -> Value {
        let critiques = run.critiques.lock().unwrap();
        let issues: Vec<&str> = critiques.issues.open().filter(|i| i.wrong()).map(|i| i.id.as_str()).collect();
        json!({ "asked": asked, "acceptedIssues": issues })
    }

    /// The person's words `id` names, if a merge can go by them: their own, in this run's
    /// conversation, after the last delivery.
    fn words_for(&self, run: &Run, id: &str) -> Result<Asked, String> {
        let lang = run.hub.lang;
        let words = self.words(&run.hub.id).map_err(|err| format!("{err:#}"))?;
        let delivered = self.last_delivery_seq(&run.hub.id);
        let refused = match words.iter().find(|w| w.id == id) {
            _ if id.is_empty() => lang
                .pick("要写明依据的是用户的哪一句话（message）", "Say which words of the user it goes by (message)")
                .to_string(),
            None => tr!(
                lang,
                "这个任务的对话里没有编号是 {id} 的用户消息",
                "This run's conversation has no message {id} from the user"
            ),
            Some(Word { not_theirs: Some(who), .. }) => {
                tr!(
                    lang,
                    "{id} 不是用户本人在对话里说的（{who}）",
                    "{id} is not what the user said in the conversation themselves ({who})"
                )
            }
            Some(w) if w.seq < delivered => tr!(
                lang,
                "{id} 是用户在最近一次交付之前说的，那时还没看到这个结果",
                "The user said {id} before the last delivery, without having seen this result"
            ),
            Some(w) => return Ok(Asked { message: w.id.clone(), text: w.text.clone() }),
        };
        let since: Vec<String> = words
            .iter()
            .filter(|w| w.not_theirs.is_none() && w.seq > delivered)
            .map(|w| format!("- {}：{}", w.id, clip(&w.text, 80)))
            .collect();
        let then = if since.is_empty() {
            lang.pick(
                "用户在最近一次交付之后还没有说过话。需要合并就问用户，等用户在这个任务的对话里回答。",
                "The user has said nothing since the last delivery. If it should be merged, ask them and wait for their answer in this run's conversation.",
            )
            .to_string()
        } else {
            let since = since.join("\n");
            tr!(
                lang,
                "用户在最近一次交付之后说过的：\n{since}\n其中有明确要求合并的，用它的编号；没有就问用户。",
                "What the user said since the last delivery:\n{since}\nIf one of these clearly asks for the merge, use its id; if none does, ask the user."
            )
        };
        Err(tr!(lang, "没有合并：{refused}。\n{then}", "Not merged: {refused}.\n{then}"))
    }

    /// Everything said to the lead of run `run_id` that the person could have said, oldest first:
    /// messages they did not take back, and answers to the lead's questions, by the question's key.
    fn words(&self, run_id: &str) -> Result<Vec<Word>> {
        let lang = self.k.run_lang(run_id);
        let kinds = [EventKind::UserMessage, EventKind::QuestionAnswered, EventKind::MessageRetracted];
        let events = self.k.db.events_of_kinds(run_id, &kinds)?;
        let gone = janus_session::history::taken_back(&events);
        let word = |e: &Event| {
            let d = e.data.as_ref()?;
            let text = |k: &str| d[k].as_str().unwrap_or_default();
            let (id, said) = match e.kind() {
                EventKind::UserMessage => (text("id"), text("text").to_string()),
                EventKind::QuestionAnswered => (
                    text("key"),
                    [text("answer"), text("note")]
                        .iter()
                        .filter(|s| !s.is_empty())
                        .copied()
                        .collect::<Vec<_>>()
                        .join(lang.list_sep()),
                ),
                _ => return None,
            };
            if id.is_empty()
                || gone.contains(id)
                || e.subtask.as_deref().is_some_and(|s| !s.is_empty())
                || e.to.as_deref() != Some("lead")
            {
                return None;
            }
            let not_theirs = match (By::person_said(e), By::parse(text("by"))) {
                (true, _) => None,
                (_, Some(By::Steward)) => Some(lang.pick("管家转告的", "their steward passed it on")),
                (_, Some(By::Chat)) => {
                    Some(lang.pick("派活的对话里的 Agent 说的", "the Agent that dispatched this run said it"))
                }
                (_, Some(By::Page)) => Some(lang.pick("页面上的评论或表单", "a comment or a form on a page")),
                _ => Some(lang.pick("其他人发的", "it is from someone else")),
            };
            Some(Word { id: id.to_string(), seq: e.seq, text: said, not_theirs })
        };
        Ok(events.iter().filter_map(word).collect())
    }

    fn merge_as_asked(&self, run: &Run, w: &WorktreeOf, asked: Asked, branch: Option<&str>) -> Result<String> {
        let (run_id, lang) = (run.hub.id.as_str(), run.hub.lang);
        let start = w.branch.clone().unwrap_or_else(|| own_branch(run_id));
        let current = self.merge_target(run_id, w)?;
        let there = |branch: &str| -> Result<bool> {
            let since = self.last_merged_to(run_id, branch)?.unwrap_or_else(|| run.base_ref.clone());
            Ok(!moved_on(&run.hub.workdir, &since))
        };
        // Where the delivery says it goes; one that is there already goes back where it started.
        let target = match branch {
            Some(branch) => branch.to_string(),
            None if there(&current)? => start.clone(),
            None => current.clone(),
        };
        if there(&target)? {
            return Ok(match self.last_merged_to(run_id, &target)? {
                Some(at) => tr!(
                    lang,
                    "结果已经在分支 {target}（提交 {}），没有新的改动要合并。{}",
                    "The result is on branch {target} already ({}), with nothing new to merge. {}",
                    short_sha(&at),
                    then_push(w, &target, lang)
                ),
                None => lang
                    .pick("这个任务没有改动，没有要合并的。", "This run changed nothing; there is nothing to merge.")
                    .into(),
            });
        }
        let quote = clip(&asked.text, 80);
        let basis = self.basis(run, asked);
        let retarget = target != current;
        let a_new_one = target != start && target != current;
        // What it changed since nobody has looked at: that goes with the delivery it ends in.
        if self.changed_since(run) {
            if a_new_one {
                self.may_go_on(run_id, w, &target)?;
            }
            if retarget {
                self.record_merge_target(run_id, w, &target, Actor::Lead)?;
            }
            self.asked(run, w, &target, &quote, basis);
            return Ok(tr!(
                lang,
                "交付之后你又改过成果，现在不合并：这一轮结束后 Janus 找人挑错，再次交付时按用户的要求合并进 {target}。之后新发现的问题没解决时，仍会先不合并。",
                "You changed the result after the delivery, so it is not merged now: after this turn Janus has it critiqued, and the next delivery merges it into {target} as the user asked. An issue found from here on still holds it back until it is resolved."
            ));
        }
        let m = if a_new_one {
            let m = self.put_there(run_id, w, &run.base_ref, &run.goal, &target)?;
            self.record_merge_target(run_id, w, &target, Actor::Lead)?;
            m
        } else {
            // Where later deliveries go changes only with a merge that is made, or that the lead
            // is to make possible: one that failed leaves the run as it was.
            let retargeted = || match retarget {
                true => self.record_merge_target(run_id, w, &target, Actor::Lead),
                false => Ok(()),
            };
            match self.merge_back_to(target.clone(), run_id, w, &run.base_ref, &commit_message(&run.goal, run_id)) {
                Ok(m) => {
                    // One that is gone went to the run's own branch, on record already.
                    if m.branch == target {
                        retargeted()?;
                    }
                    m
                }
                Err(err) if err.is::<WaitsFor>() => {
                    retargeted()?;
                    let waits = DeliveryMerge::Waiting(err.downcast::<WaitsFor>().map(|w| w.0).unwrap_or_default());
                    let note = self.delivery_note(run_id, w, &waits, false);
                    let mut basis = basis;
                    basis["merge"] = json!({ "state": waits.state(false), "note": note });
                    self.asked(run, w, &target, &quote, basis);
                    return Ok(note);
                }
                Err(err) => {
                    let hand = merge_handback(&err, MergeAt::Request, lang).ok_or(err)?;
                    retargeted()?;
                    self.asked(run, w, &target, &quote, basis);
                    self.sessions.emit(run, handed_back(&hand, None));
                    return Ok(hand.prompt);
                }
            }
        };
        Ok(self.merged_as_asked(run, w, &m, &quote, basis))
    }

    /// Whether `run`'s result is not what its last delivery had critiqued.
    fn changed_since(&self, run: &Run) -> bool {
        self.changed(run, &self.files_print(run), self.last_delivery_seq(&run.hub.id))
    }

    /// `run.merge_asked`: the person asked for the result on `target`, and it goes there later.
    fn asked(&self, run: &Run, w: &WorktreeOf, target: &str, quote: &str, basis: Value) {
        let place = on_branch(w, target, Lang::Zh);
        let text = format!("用户要求把结果合并到 {place}，依据：「{quote}」。下一次交付时合并");
        self.sessions.emit(run, ev(EventKind::RunMergeAsked, Actor::Lead, text).data(basis));
    }

    /// `run.merged` for a merge the person asked for, and what the lead hears of it.
    fn merged_as_asked(&self, run: &Run, w: &WorktreeOf, m: &MergedBack, quote: &str, basis: Value) -> String {
        let (lang, branch, at) = (run.hub.lang, &m.branch, short_sha(&m.back.result));
        let aside = |l: Lang| m.back.set_aside.as_ref().map(|s| s.words(l)).unwrap_or_default();
        let mut data = merged_data(&w.repo, branch, &m.back);
        data["asked"] = basis["asked"].clone();
        data["acceptedIssues"] = basis["acceptedIssues"].clone();
        let place = the_branch(branch, lang);
        data["note"] = json!(if w.branch.as_deref() == Some(branch.as_str()) {
            tr!(lang, "结果已合并到{place}（提交 {at}）。{}", "The result is merged into {place} ({at}). {}", aside(lang))
        } else {
            let look = janus_model::worktrees::look_at(branch);
            tr!(
                lang,
                "结果放到了新分支 {branch}（提交 {at}），你原来的分支和目录都没有动。在你的文件夹里用 {look} 查看。",
                "The result is on the new branch {branch} ({at}); your own branch and folder were left as they were. To see it, run {look} in your folder."
            )
        }
        .trim_end());
        let text = format!(
            "按用户的要求把结果合并到 {}（提交 {at}），依据：「{quote}」{}",
            on_branch(w, branch, Lang::Zh),
            after(&m.back.set_aside)
        );
        self.sessions.emit(run, ev(EventKind::RunMerged, Actor::Lead, text).data(data));
        let push = then_push(w, branch, lang);
        tr!(
            lang,
            "已合并到分支 {branch}（提交 {at}）。{}{push}",
            "Merged into branch {branch} ({at}). {}{push}",
            aside(lang)
        )
    }
}

/// What the lead does about pushing once the result is on `branch`.
fn then_push(w: &WorktreeOf, branch: &str, lang: Lang) -> String {
    let push = push_rule(w, branch, lang);
    tr!(
        lang,
        "用户还要求推送的，现在推：{push}；没有说就不要推。",
        "If the user asked for a push too, push now: {push}. If they did not, do not push."
    )
}
