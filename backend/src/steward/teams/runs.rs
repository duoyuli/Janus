//! The runs the steward dispatched and the chats it started: where each stands, the person's words
//! passed to a run's lead or into a chat, a request the person answered answered on, and stopping
//! a run or a chat's turn.

use super::*;

/// A refusal of a run's action, as the steward reads it.
pub(super) fn refused(r: Refused) -> anyhow::Error {
    match r {
        Refused::NotFound => anyhow!("没有这个任务"),
        Refused::Conflict(why) => why,
        Refused::Invalid(e) => e,
    }
}

/// The person's reply to #N, as the steward passes it on (`answer_run`).
pub(super) struct Reply {
    pub(super) n: i64,
    /// The letter of the option they picked, or its words; empty when they picked none.
    pub(super) choice: String,
    /// What else they said, or their answer when they picked no option.
    pub(super) answer: String,
    /// A form's values, by field.
    pub(super) content: Value,
    /// They will not fill the form in.
    pub(super) decline: bool,
}

/// Which of `options` choice `c` names: its letter, or its words.
pub(super) fn chosen(options: &[String], c: &str) -> Option<usize> {
    let c = c.trim().trim_end_matches(['.', '、', '。']).trim();
    let by_letter = c.chars().next().filter(|_| c.chars().count() == 1).map(|ch| ch.to_ascii_uppercase());
    if let Some(ch) = by_letter.filter(char::is_ascii_uppercase) {
        let i = (ch as u8 - b'A') as usize;
        return (i < options.len()).then_some(i);
    }
    let c = c.to_lowercase();
    let words: Vec<String> = options.iter().map(|o| o.to_lowercase()).collect();
    words.iter().position(|o| *o == c).or_else(|| words.iter().position(|o| o.starts_with(&c)))
}

/// The values a form is filled in with: every field it must have, given.
pub(super) fn form_content(schema: &Value, content: &Value, n: i64, l: Lang) -> Result<Value> {
    let fields = || crate::steward::teams::messages::form_fields(schema, l).join("\n");
    let Some(given) = content.as_object() else {
        bail!("#{n} 是一张表：content 按字段名写要填的值，用户不想填时 decline 为 true。字段：\n{}", fields())
    };
    let missing: Vec<String> = crate::engine::view::texts(&schema["required"])
        .into_iter()
        .filter(|k| given.get(k).is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty())))
        .collect();
    if !missing.is_empty() {
        bail!("#{n} 还缺必填的 {}：问用户要，不要替用户编。字段：\n{}", missing.join("、"), fields());
    }
    Ok(content.clone())
}

/// A run's state in words, with where it waits in the queue.
pub(super) fn state_line(row: &RecordRow, l: Lang) -> String {
    row_label(row, l).text
}

impl App {
    /// A run the steward dispatched, while its team is still one it may see, or a chat it started:
    /// what it wrote for it, and the record.
    pub(super) fn dispatched_run(&self, s: &Settings, run: &str) -> Result<(Dispatch, RecordRow)> {
        let d = self.db.dispatch_of_run(run.trim())?.context("这不是你派出的任务或开的对话")?;
        if !self.target_open(&d, s) {
            bail!("用户不再让你管这个团队的事");
        }
        let row = self.db.record(run.trim())?.context("已经删了")?;
        Ok((d, row))
    }

    /// Where a run it dispatched or a chat it started stands, from what its page shows: its state,
    /// what waits on the person, the latest delivery, or what the chat said last.
    pub(super) fn run_status(&self, d: &Dispatch, row: &RecordRow, l: Lang) -> Result<String> {
        let asks = self.run_asks(row, l)?;
        let to = self.passed(d).words(l);
        let mut out = vec![format!("{to} · {} · {}", row_title(row, l), state_line(row, l))];
        if d.to.team().is_none() && self.chat_taken_over(d, &row.id)? {
            out.push(tr!(l, "用户已经在对话里接手。", "The person took the chat over."));
        }
        for o in &asks.pending {
            out.push(tr!(l, "等用户处理：{} · {}", "Waits on the person: {} · {}", o.title, clip(&o.text, 300)));
            out.extend(
                crate::steward::teams::messages::lettered(&crate::steward::teams::messages::choices(o, l))
                    .into_iter()
                    .map(|c| format!("  {c}")),
            );
        }
        if let Some(r) = &asks.result {
            out.push(tr!(
                l,
                "交付：{}",
                "Delivered: {}",
                clip(&crate::team::run::lead::report::delivery_text(&r.d), 1500)
            ));
        }
        if d.to.team().is_none()
            && let Some(said) = self.chat_last_words(&row.id, i64::MAX)?
        {
            out.push(tr!(l, "最后说的：{}", "Said last: {}", clip(&said, 1500)));
        }
        Ok(out.join("\n"))
    }

    pub(super) async fn tell_run(
        self: &Arc<Self>,
        wake: &Wake,
        s: &Settings,
        run: &str,
        text: &str,
        l: Lang,
    ) -> Result<String> {
        let said = answering(wake)?;
        let (d, row) = self.dispatched_run(s, run)?;
        if text.is_empty() {
            bail!("text 要写");
        }
        let words = quoted(&said.text, said.via, said.at, &self.clock(), l);
        let message = tr!(
            l,
            "来自用户的管家，转述用户的话：{text}\n\n用户的原话：{words}",
            "From the person's steward, passing on their words: {text}\n\nTheir own words: {words}"
        );
        let to = SessionTarget { member: "lead".into(), subtask: String::new() };
        let action = RecordAction::Message { text: message, images: vec![], to };
        let chat = d.to.team().is_none();
        // Counted before it is sent: the chat's turn may end before this returns, and the message
        // is the steward's, not the person's taking the chat over.
        if chat {
            self.db.add_chat_send(&d.id, 1)?;
        }
        let sent =
            self.request_action(&row.id, &ActionRequest { command_id: None, expected_sequence: None, action }).await;
        if let Err(e) = sent {
            if chat {
                self.db.add_chat_send(&d.id, -1)?;
            }
            return Err(refused(e));
        }
        let passed = self.passed(&d);
        let words = passed.words(l);
        log(self, wake, ActivityData::Relayed(RelayedLog { run: row.id, to: passed, text: clip(text, 300) }))?;
        Ok(match chat {
            false => tr!(l, "已转给{words}的负责人。", "Passed on to the lead of {words}."),
            true => tr!(l, "已转给{words}。", "Passed on to {words}."),
        })
    }

    /// Act on #N of the conversation as the person replied: answer a question, decide an
    /// approval, fill in a form or not; only one still open, of a run it dispatched, that the
    /// person saw before writing.
    pub(super) async fn answer_run(self: &Arc<Self>, wake: &Wake, s: &Settings, r: &Reply, l: Lang) -> Result<String> {
        use crate::steward::store::teams::TeamMessageKind;
        let said = answering(wake)?;
        let n = r.n;
        let (note, at, wechat_at) = self.db.team_message_numbered(n)?.with_context(|| format!("对话里没有 #{n}"))?;
        let event = match note.kind {
            TeamMessageKind::Question => EventKind::QuestionEscalated,
            TeamMessageKind::Approval => EventKind::ApprovalRequested,
            TeamMessageKind::Input => EventKind::InputRequested,
            _ => bail!("#{n} 不是在等用户回复的提问、审批或输入"),
        };
        // Seen where they said it: in WeChat, once it went there before their message.
        let seen = match (said.via, note.wechat) {
            (Via::Wechat, Some(WechatDelivery::Sent | WechatDelivery::Partial)) => {
                wechat_at.is_some_and(|w| w <= said.at)
            }
            (Via::Wechat, Some(_)) => false,
            _ => at <= said.at,
        };
        if !seen {
            bail!("用户写这条消息时还没看到 #{n}");
        }
        let (d, row) = self.dispatched_run(s, &note.run)?;
        let key = note.key.clone().unwrap_or_default();
        let asks = self.run_asks(&row, l)?;
        let o = asks
            .pending
            .iter()
            .find(|o| o.decision == key)
            .with_context(|| format!("#{n} 已经有人处理过了，或者团队撤回了"))?;
        let e = self.db.events_of_kinds(&row.id, &[event])?.into_iter().find(|e| e.seq == note.seq);
        let subtask = e.as_ref().and_then(|e| e.subtask.clone()).unwrap_or_default();
        let words = quoted(&said.text, said.via, said.at, &self.clock(), l);
        let options = crate::steward::teams::messages::choices(o, l);
        let picked = match r.choice.as_str() {
            "" => None,
            c => Some(chosen(&options, c).with_context(|| {
                format!("#{n} 没有选项 {c}。选项：\n{}", crate::steward::teams::messages::lettered(&options).join("\n"))
            })?),
        };
        // What the person said beyond the option, passed on to the session that asked.
        let more = (!r.answer.is_empty()).then(|| {
            tr!(
                l,
                "来自用户的管家，转述用户对 #{n} 的补充：{}\n\n用户的原话：{words}",
                "From the person's steward, passing on what they added to #{n}: {}\n\nTheir own words: {words}",
                r.answer
            )
        });
        let (action, more, done) = match note.kind {
            TeamMessageKind::Question => {
                let answer = match (picked, r.answer.as_str()) {
                    (Some(i), "") => options[i].clone(),
                    (Some(i), more) => tr!(l, "{}；{more}", "{}; {more}", options[i]),
                    (None, "") => bail!("answer 要写用户的回答，或者 choice 写用户选的那一项"),
                    (None, answer) => answer.to_string(),
                };
                let note_text = tr!(
                    l,
                    "用户经管家转述的回答。原话：{words}",
                    "The person's answer, passed on by their steward. Their own words: {words}"
                );
                (RecordAction::Answer { key, subtask, answer: answer.clone(), note: note_text }, None, answer)
            }
            TeamMessageKind::Approval => {
                let Some(i) = picked else {
                    bail!(
                        "批准要用户选一项，choice 写它的字母。选项：\n{}\n用户没说清选哪项就先问",
                        crate::steward::teams::messages::lettered(&options).join("\n")
                    )
                };
                if o.actions[i].disabled {
                    bail!("这一项现在不能选：{}。请用户换一项", o.actions[i].help);
                }
                let action: RecordAction = serde_json::from_value(o.actions[i].body.clone())?;
                let label = o.actions[i].label.clone();
                let done = if r.answer.is_empty() { label } else { tr!(l, "{label}；{}", "{label}; {}", r.answer) };
                (action, more, done)
            }
            _ => {
                if o.mode == Some(crate::engine::view::InputMode::Url) {
                    bail!("#{n} 要打开链接填写，只能由用户在 Mac 或手机网页上处理");
                }
                let member =
                    e.as_ref().map(|e| crate::engine::view::text(&e.data.clone().unwrap_or_default()["member"]));
                let member = member.unwrap_or_default();
                let (action, content) = if r.decline {
                    (InputAction::Decline, Value::Null)
                } else {
                    let schema =
                        e.as_ref().and_then(|e| e.data.as_ref()).map(|d| d["schema"].clone()).unwrap_or_default();
                    (InputAction::Accept, form_content(&schema, &r.content, n, l)?)
                };
                let done = match action {
                    InputAction::Decline => tr!(l, "不填", "not filled in"),
                    _ => tr!(l, "填写：{content}", "filled in: {content}"),
                };
                let done = if r.answer.is_empty() { done } else { tr!(l, "{done}；{}", "{done}; {}", r.answer) };
                (
                    RecordAction::Session(SessionAction::Input {
                        key,
                        subtask: subtask.clone(),
                        member,
                        action,
                        content,
                    }),
                    more,
                    done,
                )
            }
        };
        let session = match &action {
            RecordAction::Session(
                SessionAction::Approve { subtask, member, .. } | SessionAction::Input { subtask, member, .. },
            ) => SessionTarget { member: member.clone(), subtask: subtask.clone() },
            _ => SessionTarget::default(),
        };
        self.request_action(&row.id, &ActionRequest { command_id: None, expected_sequence: None, action })
            .await
            .map_err(refused)?;
        if let Some(text) = more {
            let message = RecordAction::Message { text, images: vec![], to: session };
            self.request_action(&row.id, &ActionRequest { command_id: None, expected_sequence: None, action: message })
                .await
                .map_err(refused)?;
        }
        let passed = self.passed(&d);
        let to = passed.words(l);
        let answered = AnsweredLog { run: row.id, to: passed, n, answer: clip(&done, 300) };
        log(self, wake, ActivityData::Answered(answered))?;
        Ok(tr!(l, "已把 #{n} 的回复转给{to}：{done}", "Passed #{n}'s reply on to {to}: {done}"))
    }

    /// Why run `row` the steward dispatched cannot be stopped: it delivered or ended; or why chat
    /// `row` it started has no turn to stop. None while it can.
    pub(in crate::steward) fn stop_blocked(&self, to: DispatchTarget, row: &RecordRow) -> Option<String> {
        use RecordStatus::*;
        let l = self.language();
        match to {
            DispatchTarget::Team => (!matches!(row.status, Queued | Starting | Running | Interrupted))
                .then(|| tr!(l, "这个任务{}，不能再停止", "This run {}, and cannot be stopped", state_line(row, l))),
            DispatchTarget::Chat => (!matches!(row.status, Starting | Running)).then(|| {
                tr!(l, "这个对话{}，没有在做的一轮可以停下", "This chat {}, with no turn to stop", state_line(row, l))
            }),
        }
    }

    /// Stop run `row` the steward dispatched, while it has not delivered; or the turn chat `row`
    /// it started is at.
    pub(in crate::steward) async fn stop_dispatched(
        self: &Arc<Self>,
        to: DispatchTarget,
        row: &RecordRow,
    ) -> Result<()> {
        if let Some(why) = self.stop_blocked(to, row) {
            bail!(why);
        }
        let action = match to {
            DispatchTarget::Team => RecordAction::Cancel,
            DispatchTarget::Chat => RecordAction::Session(SessionAction::Interrupt(SessionTarget {
                member: "lead".into(),
                subtask: String::new(),
            })),
        };
        let req = ActionRequest { command_id: None, expected_sequence: None, action };
        self.request_action(&row.id, &req).await.map(drop).map_err(refused)
    }

    /// The runs it dispatched and the chats it started in the last `DISPATCHED_DAYS` days, newest
    /// first.
    pub(super) fn dispatched_lately(&self) -> Result<Vec<(Dispatch, RecordRow)>> {
        let since = now_ms() - DISPATCHED_DAYS * DAY;
        let mut out = vec![];
        for d in self.db.dispatches(since)?.into_iter().rev() {
            let Some(run) = d.run.as_deref() else { continue };
            if let Some(row) = self.db.record(run)? {
                out.push((d, row));
            }
        }
        Ok(out)
    }
}
