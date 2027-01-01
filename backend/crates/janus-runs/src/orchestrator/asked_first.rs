//! A run's questions and approvals that someone hears before the person. What its lead asks goes to the
//! chat or the Loop that dispatched the run (`janus_ports::HearsFirst`); an approval of a collaborator
//! goes to the lead, who answers it on the board, and to whoever dispatched the run once the lead is off
//! duty. What they do not answer comes to the person with why (`question.returned`). The person can
//! answer throughout; whoever answers first settles it.

use super::*;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::numbers::NumbersDb;
use janus_model::record::Actor;
use janus_model::record::log::ev;
use janus_model::session::delivery::PromptChannel;
use janus_model::session::first_asked::{FirstAsked, Returned};
use janus_model::session::{SessionKey, number};
use janus_session::action::{By, RecordAction};
use janus_session::first_asked::{HeardFirst, Stands};
use janus_session::{Ask, Ctx, Decision};

impl Runs {
    /// Who hears run `run`'s questions before the person; `None` when they go straight to them.
    pub(crate) fn first_asked(&self, run: &str) -> Option<FirstAsked> {
        self.asking.get()?.upgrade()?.first_asked(run)
    }

    /// Request `key` of run `run` is on record as its chat's to answer first: the chat is told.
    pub(crate) fn ask_first(&self, run: &str, key: &str) {
        if let Some(chats) = self.asking.get().and_then(|c| c.upgrade()) {
            chats.ask(run, key);
        }
    }

    /// The person answered request `key` of run `run`: the chat it was put to need not any more.
    pub(crate) fn answered_by_person(&self, run: &str, key: &str) {
        if let Some(chats) = self.asking.get().and_then(|c| c.upgrade()) {
            chats.answered(run, key);
        }
    }

    /// Whoever had request `key` of run `run` first does not answer it: it waits for the person from now
    /// on, and `why` says so. False when they do not have it any more.
    pub fn question_returned(&self, run: &str, key: &str, why: Returned) -> Result<bool> {
        self.sessions.return_first(&self.registry, run, key, why)
    }

    /// Chat (or Loop's session) `chat` answers request `key` of run `run` (`Sessions::answer_first`).
    pub async fn answer_from_chat(self: &Arc<Self>, chat: &str, run: &str, key: &str, answer: &str) -> Result<Stands> {
        let act = |action: RecordAction| {
            let act: std::pin::Pin<Box<dyn Future<Output = _> + Send>> =
                Box::pin(async move { self.act_on_run(run, &action).await });
            act
        };
        self.sessions.answer_first(chat, run, key, answer, &act).await
    }

    /// Who hears an approval of the session `ctx` speaks for before the person: a collaborator's goes
    /// to the lead while it is there to answer, any other to whoever dispatched the run. A critique is
    /// Janus's, not the lead's or theirs, so what it asks goes to the person.
    pub(crate) fn approval_first(&self, run: &Run, ctx: &Ctx<'_>) -> Option<FirstAsked> {
        if let Some(subtask) = ctx.subtask {
            if run.is_critique(subtask) {
                return None;
            }
            if self.lead_decides(run) {
                return Some(FirstAsked { chat: None, name: run.hub.member_name("lead").to_string(), of_loop: None });
            }
        }
        self.first_asked(&run.hub.id)
    }

    /// The lead reads the board and can answer on it.
    pub(crate) fn lead_decides(&self, run: &Run) -> bool {
        let st = run.hub.st.lock().unwrap();
        run.lead_on_duty(&st) && !run.lead_out_of_quota(&st)
    }

    /// Approval `key` is on record as `first`'s: whoever dispatched the run is told; the lead reads it on
    /// its board (`needs_lead`), and has as long as a session may be silent.
    pub(crate) fn approval_put(self: &Arc<Self>, run: &Run, key: &str, first: &FirstAsked) {
        let (id, key) = (run.hub.id.clone(), key.to_string());
        if first.chat.is_some() {
            return self.ask_first(&id, &key);
        }
        // Off duty since it was asked who decides: nobody reads the board any more.
        if !self.lead_decides(run) {
            return self.lead_returns(run, Returned::Gone, |_| true);
        }
        let runs = Arc::downgrade(self);
        let wait = self.sessions.cfg.stall_after;
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            let Some(runs) = runs.upgrade() else { return };
            let gave = runs.question_returned(&id, &key, Returned::TookLong);
            janus_base::config::logged(gave, "giving an approval back to the person");
        });
    }

    /// The approvals the lead of `run` has now.
    fn with_lead(&self, run: &Run) -> Vec<HeardFirst> {
        if !run.hub.st.lock().unwrap().pending.values().any(|p| p.ask == Ask::Request) {
            return vec![];
        }
        let open = janus_base::config::logged(self.sessions.first_with(None), "reading the approvals a lead has");
        open.unwrap_or_default().into_iter().filter(|q| q.run == run.hub.id && q.first.chat.is_none()).collect()
    }

    /// Give the person the approvals the lead has that it `left`.
    fn lead_returns(&self, run: &Run, why: Returned, left: impl Fn(&HeardFirst) -> bool) {
        for q in self.with_lead(run).iter().filter(|q| left(q)) {
            let gave = self.question_returned(&run.hub.id, &q.key, why);
            janus_base::config::logged(gave, "giving an approval back to the person");
        }
    }

    /// The lead asks what is new on the board while it has approvals it read and did not answer: it
    /// leaves those to the person. One pushed into its turn is read only once a call after it ended.
    pub(crate) fn lead_left_approvals(&self, run: &Run) {
        let (cursor, called) = {
            let st = run.hub.st.lock().unwrap();
            (st.lead.cursor, st.lead.called_at)
        };
        self.lead_returns(run, Returned::Unanswered, |q| {
            let pushed = janus_base::config::logged(
                self.k.db.events_of(&run.hub.id, EventKind::SessionPrompt, q.seq),
                "reading the board's pushes",
            );
            let push = |e: &&Event| e.data.as_ref().is_some_and(|d| d["channel"] == PromptChannel::Board.as_str());
            let given = pushed.unwrap_or_default().iter().find(push).map_or(q.seq, |e| e.seq);
            q.seq <= cursor && given < called
        });
    }

    /// The lead is off duty: nobody answers on the board any more, so its approvals are the person's.
    pub(crate) fn lead_off_approvals(&self, run: &Run) {
        let cursor = run.hub.st.lock().unwrap().lead.cursor;
        self.lead_returns(run, Returned::Unanswered, |q| q.seq <= cursor);
        self.lead_returns(run, Returned::Gone, |_| true);
    }

    /// The lead's Agent is out of quota: its approvals are the person's.
    pub(crate) fn lead_quota_approvals(&self, run: &Run) {
        self.lead_returns(run, Returned::OutOfQuota, |_| true);
    }

    /// The lead answers request `n` of its run: a collaborator's question, or an approval that went to
    /// it first. Whatever else has that number is not its to answer.
    pub(crate) fn lead_answers(&self, run: &Run, n: i64, said: &str) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let failed = |e: anyhow::Error| format!("{e:#}");
        let named = number::named(n);
        let asked = self.k.db.numbered(&run.hub.id, n).map_err(failed)?.filter(|r| r.record_id == run.hub.id);
        let Some(key) = asked.map(|r| r.key) else {
            return Err(tr!(lang, "这个任务里没有 {named}", "This run has no {named}"));
        };
        let asker = {
            let st = run.hub.st.lock().unwrap();
            st.pending.get(&key).map(|p| (p.ask.clone(), p.owner.session.clone()))
        };
        let Some((ask, session)) = asker else {
            return Err(tr!(
                lang,
                "{named} 已经有了回答，或者对方撤回了，不用再答",
                "{named} was answered already, or was withdrawn; it needs no answer"
            ));
        };
        let SessionKey::Subtask(subtask) = session else {
            return Err(tr!(lang, "{named} 是你自己问的，等对方回答", "{named} is your own; it waits for the answer"));
        };
        let member = self.assignee(run, &subtask);
        let who = run.hub.member_name(&member).to_string();
        if ask == Ask::Question {
            self.lead_answers_question(run, &key, &subtask, &member, said).map_err(failed)?;
            return Ok(tr!(lang, "已回答 {named}，{who} 会接着做。", "Answered {named}; {who} carries on."));
        }
        let heard = || self.sessions.heard_first(&run.hub.id, &key).map_err(failed);
        let Some(q) = heard()?.filter(|q| q.first.chat.is_none()) else {
            return Err(tr!(lang, "{named} 由用户决定，你不能代答", "{named} is the user's to decide, not yours"));
        };
        let RecordAction::Session(action) = q.answered_with(said, By::Lead, lang).map_err(failed)? else {
            unreachable!("an approval is decided as one")
        };
        let done = self.sessions.session_action(run, &action, &member);
        match (heard()?.map(|q| q.stands), done) {
            (Some(Stands::Answered { answer, by }), _) if By::parse(&by) != Some(By::Lead) => Ok(tr!(
                lang,
                "用户先决定了，以用户的为准：{answer}",
                "The user decided first, and theirs stands: {answer}"
            )),
            (_, Err(err)) => Err(failed(err)),
            (_, Ok(())) => Ok(tr!(lang, "已决定 {named}，{who} 会接着做。", "Decided {named}; {who} carries on.")),
        }
    }

    /// The lead answers question `key` of `member`'s, in `subtask`.
    pub(crate) fn lead_answers_question(
        &self,
        run: &Run,
        key: &str,
        subtask: &str,
        member: &str,
        text: &str,
    ) -> Result<()> {
        let said = ev(EventKind::QuestionAnswered, Actor::Lead, format!("负责人回答：{}", clip(text, 40)))
            .subtask(subtask)
            .to(Actor::of(member))
            .data(json!({ "key": key, "answer": text }));
        self.sessions.resolve(run, key, said, Decision::Answer { answer: text.to_string(), note: String::new() })
    }
}
