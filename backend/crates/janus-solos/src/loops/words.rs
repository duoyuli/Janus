//! What the clients say about a Loop, written here once: its schedule in words (`schedule::words`), its state as a pill, when it wakes next and what
//! keeps it from working. Times are written here too, in Janus's time zone (`text::Clock`):
//! a client never converts one through its own zone.

use super::LoopPhase;
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_base::text::Clock;
use janus_base::tr;
use janus_model::schedule::words::{shape, words};
use serde_json::{Value, json};

/// Loop `view` (as `Solos::loop_view` gives it) with what the clients show of it, written in `lang`:
/// `scheduleText` (its schedule in words, or that it wakes only when called), `scheduleShape`
/// (the form's shape of its cron expression; `null` without a schedule), `pill` (its state:
/// working, paused, error or idle), `wakesAt` (when it wakes next, while it sleeps) and `wakes`
/// (that time in words, 「明天 09:00 开工」, or that it waits its turn), `whenText` (its schedule with that, or with
/// its state: 「每小时，今天 05:00 开工」, 「每小时，已暂停」), and `stopped` (why no Loop works now, as given). Times are
/// written by `clock`, in Janus's time zone.
pub fn shown(mut view: Value, stopped: Option<&Problem>, lang: Lang, clock: &Clock) -> Value {
    let l = lang;
    let s = view["status"].clone();
    let cron = view["schedule"]["cron"].as_str().map(shape);
    let phase = s["phase"].as_str().and_then(LoopPhase::parse);
    // One the person paused, or that got to work all the same, is as it is.
    let stopped = stopped.filter(|_| !matches!(phase, Some(LoopPhase::Awake | LoopPhase::Paused)));
    let (text, tone) = match phase {
        Some(LoopPhase::Awake) => (l.pick("干活中", "Working"), "blue"),
        Some(LoopPhase::Paused) => (l.pick("已暂停", "Paused"), "gray"),
        _ if stopped.is_some() => (l.pick("停了", "Stopped"), "red"),
        Some(LoopPhase::Failed) => (l.pick("出错了", "Error"), "red"),
        Some(LoopPhase::Sleeping) | None => (l.pick("摸鱼中", "Idle"), "gray"),
    };
    let wakes_at = s["nextWakeAt"].as_i64().filter(|_| phase == Some(LoopPhase::Sleeping) && stopped.is_none());
    let when = wakes_at.map(|at| clock.date_time_within(at, l));
    let schedule = match &cron {
        Some(c) => words(c, l),
        None => l.pick("只在你叫它时", "Only when you call it").into(),
    };
    view["scheduleShape"] = json!(cron);
    view["pill"] = json!({ "text": text, "tone": tone });
    view["wakesAt"] = json!(wakes_at);
    // Its time came, and it waits for what Janus does on its own before it.
    let in_line = phase == Some(LoopPhase::Sleeping) && stopped.is_none() && s["waiting"] == true;
    let wakes = match &when {
        _ if in_line => Some(l.pick("排队中，轮到就开工", "waiting its turn").to_string()),
        w => w.as_ref().map(|w| tr!(l, "{w} 开工", "wakes {w}")),
    };
    // Read on after the schedule: the state, a line of its own in the pill, is in lower case here.
    let now = wakes.clone().unwrap_or_else(|| text.to_lowercase());
    view["whenText"] = json!(tr!(l, "{schedule}，{now}", "{schedule}, {now}"));
    view["scheduleText"] = json!(schedule);
    view["wakes"] = json!(wakes);
    view["stopped"] = json!(stopped);
    // A wake asked for while it works only queues another: 「现在开工」 waits for it to rest.
    let working = phase == Some(LoopPhase::Awake);
    // Outside a repository Janus cannot tell what it changed.
    view["filesNote"] = json!((s["watchesFiles"] == false).then(|| l.pick(
        "这里不是 Git 仓库，它改了什么 Janus 看不出来，也没法提醒你。",
        "This isn't a Git repository, so Janus can't see what it changes or tell you."
    )));
    view["canWake"] = json!(!working && stopped.is_none());
    view["wakeNote"] = json!(match (working, stopped) {
        (true, _) => Some(l.pick("它正在看", "It's looking right now")),
        (false, Some(why)) => Some(why.title.as_str()),
        (false, None) => None,
    });
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_says_its_state_and_when_it_wakes() {
        let sleeping = json!({
            "schedule": { "cron": "0 9 * * 1-5" },
            "status": { "phase": "sleeping", "nextWakeAt": 100, "nextWakeReason": "timer",
                        "dispatched": { "running": 1, "delivered": 2 } },
        });
        // 100 ms after the epoch, read in Shanghai from the same day.
        let clock = Clock { now: 0, zone: jiff::tz::TimeZone::get("Asia/Shanghai").unwrap() };
        let v = shown(sleeping, None, Lang::Zh, &clock);
        assert_eq!(v["scheduleText"], "工作日 09:00");
        assert_eq!(v["pill"], json!({ "text": "摸鱼中", "tone": "gray" }));
        assert_eq!(v["wakesAt"], 100);
        assert_eq!(v["wakes"], "今天 08:00 开工");
        assert_eq!(v["whenText"], "工作日 09:00，今天 08:00 开工");
        assert!(v["wakeNote"].is_null());
        let elsewhere = Clock { now: 0, zone: jiff::tz::TimeZone::get("America/Chicago").unwrap() };
        let en = shown(v.clone(), None, Lang::En, &elsewhere);
        assert_eq!(en["wakes"], "wakes today at 18:00", "the zone given, not the system's");
        assert_eq!(en["whenText"], "Weekdays at 09:00, wakes today at 18:00");
        let in_line = json!({ "schedule": null, "status": { "phase": "sleeping", "waiting": true } });
        assert_eq!(shown(in_line, None, Lang::Zh, &clock)["wakes"], "排队中，轮到就开工");
        assert!(v["filesNote"].is_null(), "not known before it woke");
        let no_git = json!({ "schedule": null, "status": { "phase": "sleeping", "watchesFiles": false } });
        assert!(shown(no_git, None, Lang::Zh, &clock)["filesNote"].as_str().unwrap().contains("不是 Git 仓库"));
        let paused = shown(
            json!({ "schedule": null, "status": { "phase": "paused", "nextWakeAt": 5 } }),
            None,
            Lang::En,
            &clock,
        );
        assert_eq!(paused["scheduleText"], "Only when you call it");
        assert!(paused["scheduleShape"].is_null() && paused["wakesAt"].is_null());
        assert_eq!(paused["pill"]["text"], "Paused");
        assert_eq!(paused["whenText"], "Only when you call it, paused", "with no next time, what it is doing instead");
        assert!(paused["wakes"].is_null());
        assert!(paused["canWake"] == true && v["canWake"] == true, "a resting loop can be woken");
        let working = shown(json!({ "schedule": null, "status": { "phase": "awake" } }), None, Lang::Zh, &clock);
        assert_eq!(
            (&working["canWake"], &working["wakeNote"]),
            (&json!(false), &json!("它正在看")),
            "not while it works"
        );
        assert_eq!(working["pill"], json!({ "text": "干活中", "tone": "blue" }));
        let failed = shown(
            json!({ "schedule": null, "status": { "phase": "failed", "nextWakeAt": 5 } }),
            None,
            Lang::Zh,
            &clock,
        );
        assert_eq!(failed["pill"], json!({ "text": "出错了", "tone": "red" }));
        assert!(failed["wakesAt"].is_null(), "only a sleeping loop says when it wakes");
    }

    /// With nobody to do it, one that slept or failed says it stopped and why, and no time; one the person
    /// paused is paused.
    #[test]
    fn a_loop_nobody_can_do_says_so() {
        let clock = Clock { now: 0, zone: jiff::tz::TimeZone::UTC };
        let why = Problem::user("值班停了", "项目主控还没有绑定 Agent");
        let of = |phase: &str| {
            let view = json!({ "schedule": { "cron": "0 * * * *" }, "status": { "phase": phase, "nextWakeAt": 5 } });
            shown(view, Some(&why), Lang::Zh, &clock)
        };
        for phase in ["sleeping", "failed"] {
            let v = of(phase);
            assert_eq!(v["pill"], json!({ "text": "停了", "tone": "red" }));
            assert_eq!(v["stopped"]["fix"], "项目主控还没有绑定 Agent");
            assert!(v["wakesAt"].is_null() && v["wakes"].is_null(), "{v}");
        }
        let paused = of("paused");
        assert_eq!((&paused["pill"]["text"], &paused["stopped"]), (&json!("已暂停"), &Value::Null));
    }
}
