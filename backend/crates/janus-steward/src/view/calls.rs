//! What a reply says of the collaboration tools its run called (`Message::calls`), as a chat's turn does
//! (`janus_model::calls`): how many times it looked at how things stand and was turned back, with each of
//! them a click away, and a line for what was refused and stayed undone. What went through is told by what
//! it did (`handed`).

use crate::Steward;
use crate::store::projects::StewardProjectsDb;
use crate::store::{Called, Message};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::calls::{Acting, Counted, counted, left_undone, looked, that_work};
use janus_model::record::LogOwner;
use janus_model::session::number;
use janus_model::shown::{Act, Span};
use janus_model::tools::CallEnd;
use janus_model::tools::common::CommonTool;
use janus_session::row_title;
use serde::Serialize;

/// What a reply's calls are counted as, and those counted.
#[derive(Serialize)]
pub(super) struct Counts {
    /// `看进展 2 次 · 退回 1 次`.
    line: String,
    acts: Vec<Act>,
}

impl Steward {
    /// What the calls of reply `m` are counted as, none for nothing to count; and what they left undone.
    pub(super) fn calls_view(&self, m: &Message, l: Lang) -> Result<(Option<Counts>, Vec<Act>)> {
        let mut acting = vec![];
        for c in m.calls.iter().filter(|c| c.purpose().acts()) {
            let things = Some(c.about.clone()).filter(|a| !a.is_empty()).into_iter().collect();
            let known = self.called(c, l)?.is_some();
            acting.push(Acting::new(c.purpose(), things, c.words.clone(), known, Some(c.end)));
        }
        let undone = left_undone(&acting);
        let (mut looks, mut refused, mut place) = (0, 0, 0);
        let (mut acts, mut failed) = (vec![], vec![]);
        for c in &m.calls {
            let purpose = c.purpose();
            let stays = purpose.acts() && {
                place += 1;
                undone.contains(&(place - 1))
            };
            if c.tool == CommonTool::Status && c.end == CallEnd::Completed {
                looks += 1;
                let at =
                    if c.about.is_empty() { None } else { Some(self.called(c, l)?.unwrap_or_else(|| that_work(l))) };
                acts.push(Act::new(purpose.icon(), looked(at, l)));
            } else if c.end == CallEnd::Failed {
                let act = purpose.undone(&c.about, &c.words, self.called(c, l)?, l);
                if stays {
                    failed.push(act);
                } else {
                    refused += 1;
                    acts.push(Act { icon: purpose.icon(), tone: None, ..act });
                }
            }
        }
        let line = counted([Counted::LOOKED.text(looks, l), Counted::REFUSED.text(refused, l)]);
        Ok(((!line.is_empty()).then_some(Counts { line, acts }), failed))
    }

    /// How what call `c` names is called now: a run or a chat, a Loop, what asked a question by its number,
    /// or a project; none when it is none of them.
    fn called(&self, c: &Called, l: Lang) -> Result<Option<Span>> {
        let asked = match number::of(&c.about) {
            Some(n) => self.k.db.team_message_numbered(n)?.map(|(t, ..)| t.run),
            None => None,
        };
        if let Some(r) = self.k.db.record(asked.as_deref().unwrap_or(&c.about))? {
            return Ok(Some(Span::record(&row_title(&r, l), &r.id, r.kind.owner())));
        }
        if c.about.is_empty() {
            return Ok(None);
        }
        if let Some(of) = self.loop_called(&c.about)? {
            return Ok(Some(Span::record(&of.title, &of.solo, LogOwner::Solo)));
        }
        let project = self.project_named(&c.about).ok();
        Ok(project.map(|p| Span::plain(tr!(l, "「{}」项目", "the “{}” project", p.name))))
    }
}
