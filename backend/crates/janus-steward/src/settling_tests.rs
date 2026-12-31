//! Ignoring and deleting follow-ups, one or many at once, and taking a batch back.

use super::{Picked, SettleAs, SettleAsk};
use crate::Steward;
use crate::store::projects::DispatchTarget;
use crate::store::wiki::{FollowUp, FollowUpState, NotedBy, Sent, Standing, WikiDb};
use crate::tests::ready;
use janus_base::lang::Lang;
use janus_base::util::now_ms;
use serde_json::Value;

/// Follow-up `id`, standing so.
fn noted(app: &Steward, id: &str, standing: Standing) {
    let f = FollowUp {
        id: id.into(),
        text: format!("跟进 {id}"),
        due: None,
        standing,
        created_at: now_ms() - 60_000,
        by: NotedBy::Steward,
        project: None,
        page: None,
        sent: None,
    };
    assert!(app.k.db.add_follow_up(&f).unwrap());
}

/// Settle `picked`, each as the person saw it.
pub(crate) fn settle(app: &Steward, to: SettleAs, picked: &[(&str, FollowUpState)]) -> Value {
    let follow_ups = picked.iter().map(|(id, state)| Picked { id: (*id).into(), state: *state }).collect();
    app.settle_follow_ups(SettleAsk { to, follow_ups }).unwrap()
}

fn standing(app: &Steward, id: &str) -> Standing {
    app.k.db.follow_up(id).unwrap().unwrap().standing
}

/// An open one, one of each settled kind, and how the settled ones stand.
fn one_of_each(app: &Steward) -> [(&'static str, Standing); 4] {
    let at = now_ms() - 1000;
    let all = [
        ("open", Standing::Open),
        ("done", Standing::Done { at }),
        ("dismissed", Standing::Dismissed { at: at - 1 }),
        ("closed", Standing::Closed { at: at - 2, why: "已经缴过了".into() }),
    ];
    for (id, standing) in all.clone() {
        noted(app, id, standing);
    }
    all
}

const EACH: [(&str, FollowUpState); 4] = [
    ("open", FollowUpState::Open),
    ("done", FollowUpState::Done),
    ("dismissed", FollowUpState::Dismissed),
    ("closed", FollowUpState::Closed),
];

/// Deleted together they are in no list; taken back, each stands exactly as it did, with when it
/// was settled and why the steward closed it. Taking back works once.
#[tokio::test]
async fn a_batch_deleted_goes_back_to_what_each_was() {
    let (app, _d) = ready("settle-delete");
    let was = one_of_each(&app);
    let did = settle(&app, SettleAs::Deleted, &EACH);
    assert_eq!((did["changed"].as_u64(), did["said"].as_str()), (Some(4), Some("删除了 4 条")));
    let view = app.steward_view(Lang::Zh, None).unwrap()["followUps"].clone();
    assert!(view["open"].as_array().unwrap().is_empty() && view["settled"].as_array().unwrap().is_empty(), "{view}");

    let undo = did["undo"].as_str().unwrap();
    let back = app.undo_settled_follow_ups(undo).unwrap();
    assert_eq!((back["changed"].as_u64(), back["said"].as_str()), (Some(4), Some("恢复了 4 条")));
    for (id, standing_was) in was {
        assert_eq!(standing(&app, id), standing_was, "{id}");
    }
    assert!(app.undo_settled_follow_ups(undo).is_err(), "taken back once");
    assert!(app.undo_settled_follow_ups("made-up").is_err());
}

/// Ignoring is for the open ones: the settled ones picked with them stay as they are, and are not
/// told of as having changed meanwhile.
#[tokio::test]
async fn ignoring_passes_over_the_settled_ones() {
    let (app, _d) = ready("settle-ignore");
    let was = one_of_each(&app);
    let did = settle(&app, SettleAs::Dismissed, &EACH);
    assert_eq!((did["changed"].as_u64(), did["said"].as_str()), (Some(1), Some("忽略了 1 条")));
    assert!(matches!(standing(&app, "open"), Standing::Dismissed { .. }));
    for (id, standing_was) in &was[1..] {
        assert_eq!(standing(&app, id), *standing_was, "{id}");
    }
    let row = app.steward_view(Lang::Zh, None).unwrap()["followUps"]["settled"][0].clone();
    assert!(row["id"] == "open" && row["closed"].as_str().unwrap().starts_with("忽略于"), "{row}");
}

/// What the steward or another window settled since the person saw it stays theirs; the rest of the
/// batch goes on, and the answer counts both. One named twice counts once, one unknown as gone.
#[tokio::test]
async fn one_settled_meanwhile_is_left_alone() {
    let (app, _d) = ready("settle-race");
    for id in ["a", "b", "c"] {
        noted(&app, id, Standing::Open);
    }
    app.mark_follow_up("b", FollowUpState::Done).unwrap();
    let open = |id| (id, FollowUpState::Open);
    let did = settle(&app, SettleAs::Deleted, &[open("a"), open("a"), open("b"), open("c"), open("gone")]);
    assert_eq!(did["said"], "删除了 2 条，另外 2 条刚在别处处理过，没有动");
    assert_eq!(standing(&app, "b").state(), FollowUpState::Done);

    // Sent a second time, nothing is as it was seen: nothing changes, and there is nothing to take back.
    let again = settle(&app, SettleAs::Deleted, &[open("a"), open("c")]);
    assert!(again["changed"] == 0 && again["undo"].is_null(), "{again}");
    assert_eq!(again["said"], "什么也没动：这 2 条刚在别处处理过");
    assert!(app.settle_follow_ups(SettleAsk { to: SettleAs::Deleted, follow_ups: vec![] }).is_err());
}

/// Taking a batch back leaves alone what was changed after it, even when that ended in the same
/// state: ignored, opened again and ignored once more is a later word of the person's.
#[tokio::test]
async fn taking_back_leaves_what_changed_since() {
    let (app, _d) = ready("settle-undo-race");
    for id in ["a", "b", "c"] {
        noted(&app, id, Standing::Open);
    }
    let open = |id| (id, FollowUpState::Open);
    let did = settle(&app, SettleAs::Dismissed, &[open("a"), open("b"), open("c")]);
    app.mark_follow_up("a", FollowUpState::Open).unwrap();
    app.mark_follow_up("a", FollowUpState::Done).unwrap();
    app.mark_follow_up("b", FollowUpState::Open).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2));
    settle(&app, SettleAs::Dismissed, &[open("b")]);

    let back = app.undo_settled_follow_ups(did["undo"].as_str().unwrap()).unwrap();
    assert_eq!(back["said"], "恢复了 1 条，另外 2 条刚在别处处理过，没有动");
    let states = ["a", "b", "c"].map(|id| standing(&app, id).state());
    assert_eq!(states, [FollowUpState::Done, FollowUpState::Dismissed, FollowUpState::Open]);
}

/// A follow-up out as a run or a chat is ignored or deleted like any other, and still says where it went once
/// taken back.
#[tokio::test]
async fn one_passed_on_keeps_where_it_went() {
    let (app, _d) = ready("settle-sent");
    noted(&app, "a", Standing::Open);
    let sent = Sent { to: DispatchTarget::Chat, run: "r1".into() };
    assert!(app.k.db.follow_up_sent("a", (None, Some(&sent)), None).unwrap());
    let did = settle(&app, SettleAs::Deleted, &[("a", FollowUpState::Open)]);
    app.undo_settled_follow_ups(did["undo"].as_str().unwrap()).unwrap();
    let f = app.k.db.follow_up("a").unwrap().unwrap();
    assert!(f.is_open() && f.sent == Some(sent));
}

/// Only so many batches are kept, the newest: an older one can no longer be taken back.
#[tokio::test]
async fn the_newest_batches_can_be_taken_back() {
    let (app, _d) = ready("settle-kept");
    let mut undo = vec![];
    for n in 0..=super::KEPT {
        let id = format!("f{n}");
        noted(&app, &id, Standing::Open);
        undo.push(settle(&app, SettleAs::Dismissed, &[(&id, FollowUpState::Open)])["undo"].clone());
    }
    assert!(app.undo_settled_follow_ups(undo[0].as_str().unwrap()).is_err());
    assert!(app.undo_settled_follow_ups(undo[1].as_str().unwrap()).is_ok());
}
