//! A record's state in a word or two, as the lists, the run card and the inbox say it: one pill
//! each, written once so every place that names a record's state says the same.

use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::tr;
use janus_kernel::records::RecordRow;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};

/// A delivery waiting for acceptance that left work unfinished (`Review::left_unfinished`), as the
/// run card and the run's row in the lists say it.
pub fn delivered_unfinished(l: Lang) -> Pill {
    Pill { text: l.pick("已交付 · 有没完成的", "Delivered · Some work unfinished").into(), tone: Tone::Amber }
}

/// `n` things waiting on the person, as the run card and a run's row in the lists say it.
pub fn pending(n: usize, l: Lang) -> Pill {
    Pill { text: tr!(l, "{n} 件待处理", "{n} pending"), tone: Tone::Amber }
}

/// A run's state as its row in the lists shows it: a chat is in session or ended; a queued run
/// says where it is in the queue; a run at work that is `paused` (goal runs' memory) says so, as
/// its run card does (D1).
pub fn row_label(row: &RecordRow, paused: bool, lang: Lang) -> Pill {
    let l = lang;
    let pill = |text: &str, tone| Pill { text: text.into(), tone };
    if row.kind == RecordKind::Solo(SoloKind::Chat) {
        return if row.status.is_active() {
            pill(l.pick("会话中", "In session"), Tone::Blue)
        } else {
            pill(l.pick("已结束", "Ended"), Tone::Gray)
        };
    }
    if paused && row.status.holds_pause() {
        return pill(l.pick("已暂停", "Paused"), Tone::Gray);
    }
    match row.status {
        RecordStatus::Queued => match row.queue_position {
            Some(n) => Pill { text: tr!(l, "排队中 · 第 {n} 位", "Queued · #{n}"), tone: Tone::Gray },
            None => pill(l.pick("排队中", "Queued"), Tone::Gray),
        },
        RecordStatus::Starting => pill(l.pick("负责人上岗中", "Lead getting started"), Tone::Blue),
        RecordStatus::Running => pill(l.pick("干活中", "Working"), Tone::Blue),
        RecordStatus::Delivered => pill(l.pick("已交付", "Delivered"), Tone::Green),
        RecordStatus::Accepted => pill(l.pick("已验收", "Accepted"), Tone::Green),
        RecordStatus::Failed => pill(l.pick("失败", "Failed"), Tone::Red),
        RecordStatus::Cancelled => pill(l.pick("已停止", "Stopped"), Tone::Gray),
        RecordStatus::Interrupted => pill(l.pick("已中断", "Interrupted"), Tone::Gray),
    }
}
