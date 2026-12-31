//! The rules of the comments on a page, its frame's view of them and what the agent reads, with a reader made up
//! here: none of it knows of Janus's sessions.

use super::*;
use crate::artifacts::comments::{Anchor, Answer, Author, Comments, Desk, Part, Reader, Said, Sent, Stage};
use crate::artifacts::page::{Act, Form, Page, Shown};
use crate::artifacts::told;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A reader that keeps what it is sent, or refuses it, and is as far with it as the test says.
#[derive(Default)]
struct Friend {
    got: Mutex<Vec<(u32, Vec<Part>)>>,
    stage: Mutex<Option<Stage>>,
    /// It has yet to read the last message.
    behind: Mutex<bool>,
    away: Mutex<bool>,
}

impl Friend {
    fn at(&self, stage: Stage) {
        *self.stage.lock().unwrap() = Some(stage);
    }
}

impl Reader for Friend {
    fn name(&self) -> String {
        "小林".into()
    }

    fn heard(&self, _: &str) -> Result<HashMap<Sent, Stage>> {
        let stage = self.stage.lock().unwrap().unwrap_or(Stage::Waiting);
        let (got, behind) = (self.got.lock().unwrap(), *self.behind.lock().unwrap());
        let of = |i: usize| if behind && i + 1 == got.len() { Stage::Waiting } else { stage };
        let sent =
            got.iter().enumerate().flat_map(|(i, (_, parts))| Part::sent(parts).into_iter().map(move |s| (s, of(i))));
        Ok(sent.collect())
    }

    async fn send(&self, _: &str, version: u32, parts: &[Part]) -> std::result::Result<(), String> {
        if *self.away.lock().unwrap() {
            return Err("不在".into());
        }
        self.got.lock().unwrap().push((version, parts.to_vec()));
        Ok(())
    }
}

/// An artifact with `versions` versions, each with its page.
struct Site {
    root: PathBuf,
    id: String,
    desk: Arc<Desk>,
    friend: Friend,
}

impl Site {
    fn new(name: &str) -> Site {
        let root = janus_base::testkit::scratch::dir(name);
        let id = ok(publish(&root, new("报告", page("<h1>v1</h1>")), Lang::Zh)).artifact;
        Site { root, id, desk: Arc::default(), friend: Friend::default() }
    }

    fn publishes(&self) -> u32 {
        let newest = versions(&self.root, &self.id).len() as u32;
        let html = format!("<h1>v{}</h1>", newest + 1);
        ok(publish(&self.root, next(&self.id, newest, page(&html)), Lang::Zh)).version
    }

    async fn on<T>(&self, here: u32, with: impl AsyncFnOnce(Page<'_, Friend>) -> T) -> T {
        let all = versions(&self.root, &self.id);
        with(Page {
            desk: &self.desk,
            root: &self.root,
            artifact: &self.id,
            here,
            versions: &all,
            reader: &self.friend,
            lang: Lang::Zh,
            clock: &|_| "刚才".into(),
        })
        .await
    }

    async fn does(&self, here: u32, act: Value) -> std::result::Result<Value, String> {
        let act: Act = serde_json::from_value(act).unwrap();
        self.on(here, async |p| p.act(act).await.unwrap().map(|d| serde_json::to_value(d).unwrap())).await
    }

    async fn shown(&self, here: u32) -> Shown {
        self.on(here, async |p| p.shown().unwrap()).await
    }

    /// The numbers of the threads version `here` shows, and of the others with the version each opens on.
    async fn split(&self, here: u32) -> (Vec<u32>, Vec<(u32, u32)>) {
        let (mine, other): (Vec<_>, Vec<_>) = self.shown(here).await.threads.into_iter().partition(|t| t.here);
        (mine.iter().map(|t| t.id).collect(), other.iter().map(|t| (t.id, t.home)).collect())
    }

    /// The agent answers; the threads it resolved that stay open.
    fn answers(&self, answers: Value, newest: u32) -> std::result::Result<Vec<u32>, String> {
        let answers: Vec<Answer> = serde_json::from_value(answers).unwrap();
        self.desk
            .change(&self.root, &self.id, |c| match c.answers_refused(&answers, Lang::Zh) {
                Some(why) => Err(why),
                None => Ok(c.answer(&answers, newest, &self.friend.heard(&self.id).unwrap())),
            })
            .unwrap()
    }
}

fn spot() -> Value {
    json!({ "path": "main > h1", "label": "h1", "quote": "v1", "html": "<h1>", "x": 0.5, "y": 0.5 })
}

/// Comments wait until they are sent: one at once, the rest together with the forms, each once. An answer closes
/// what was asked, and what the person writes after it is to be sent again.
#[tokio::test]
async fn comments_are_sent_at_once_or_together() {
    let s = Site::new("comments_sent");
    assert_eq!(s.does(1, json!({ "do": "start", "anchor": spot(), "text": "大一点" })).await.unwrap()["thread"], 1);
    assert_eq!(s.does(1, json!({ "do": "start", "text": "整体太暗", "send": true })).await.unwrap()["thread"], 2);
    let got = |s: &Site| -> Vec<Vec<u32>> {
        s.friend.got.lock().unwrap().iter().map(|(_, p)| p.iter().map(|p| p.thread.id).collect()).collect()
    };
    assert_eq!(got(&s), [[2]], "only the one sent at once");
    let now = s.shown(1).await;
    assert_eq!((now.unsent, now.threads[0].unsent, now.threads[1].unsent), (1, 1, 0));
    assert_eq!(now.threads[1].stage.as_ref().unwrap().text, "等小林处理");
    assert!(now.threads[0].stage.is_none() && now.threads[0].entries[0].unsent);

    s.does(1, json!({ "do": "reply", "thread": 1, "text": "再粗一点" })).await.unwrap();
    s.does(1, json!({ "do": "send", "forms": [{ "label": "报名", "data": { "name": "张三" } }] })).await.unwrap();
    assert_eq!(got(&s)[1..], [[1, 3]], "both words of the first, and the form");
    assert_eq!(s.friend.got.lock().unwrap()[1].1[0].entries.len(), 2);
    assert_eq!(s.shown(1).await.unsent, 0);
    assert_eq!(s.does(1, json!({ "do": "send" })).await.unwrap_err(), "没有要发的评论或表单");

    s.friend.at(Stage::Working);
    assert_eq!(s.shown(1).await.threads[0].stage.as_ref().unwrap().kind, Stage::Working);
    s.answers(json!([{ "thread": 1, "text": "改好了", "resolved": true }, { "thread": 2, "text": "调亮了" }]), 1)
        .unwrap();
    let now = s.shown(1).await;
    assert!(now.threads[0].resolved && now.threads[0].stage.is_none() && now.threads[1].stage.is_none());
    assert_eq!((now.threads[1].entries[1].who.as_str(), now.threads[1].entries[1].by), ("小林", Author::Agent));
    assert!(!now.threads[1].resolved, "an answer alone leaves it open");

    // The person writes on, which opens it again.
    s.does(1, json!({ "do": "reply", "thread": 1, "text": "还是小", "send": true })).await.unwrap();
    assert!(!s.shown(1).await.threads[0].resolved);
    assert_eq!(s.friend.got.lock().unwrap()[2].1[0].entries.len(), 1, "what was answered is not sent again");
}

/// What the person wrote but did not send before the agent answered what came before it is still to be sent, however
/// the answer closes the thread; so are words changed since they were sent. What they close themselves is not.
#[tokio::test]
async fn an_answer_is_to_what_was_sent() {
    let s = Site::new("comments_unsent_reply");
    s.friend.at(Stage::Working);
    s.does(1, json!({ "do": "start", "anchor": spot(), "text": "大一点", "send": true })).await.unwrap();
    s.does(1, json!({ "do": "start", "text": "太暗", "send": true })).await.unwrap();
    s.does(1, json!({ "do": "reply", "thread": 1, "text": "再粗一点" })).await.unwrap();
    s.does(1, json!({ "do": "edit", "thread": 2, "entry": 2, "text": "太亮" })).await.unwrap();
    let done =
        json!([{ "thread": 1, "text": "大了", "resolved": true }, { "thread": 2, "text": "亮了", "resolved": true }]);
    assert_eq!(s.answers(done.clone(), 1).unwrap(), [1, 2]);
    let now = s.shown(1).await;
    assert_eq!((now.unsent, now.threads[0].unsent, now.threads[1].unsent), (2, 1, 1));
    assert!(now.threads.iter().all(|t| !t.resolved && t.stage.is_none()), "{now:?}");
    let unsent: Vec<_> = now.threads[0].entries.iter().map(|e| e.unsent).collect();
    assert_eq!(unsent, [false, false, true], "only the one it was not sent");

    s.does(1, json!({ "do": "send" })).await.unwrap();
    let sent: Vec<u32> = Part::sent(&s.friend.got.lock().unwrap()[2].1).iter().map(|s| s.entry).collect();
    assert_eq!(sent, [3, 2]);
    // It goes the way of any other that was sent.
    assert_eq!(s.shown(1).await.threads[0].stage.as_ref().unwrap().kind, Stage::Working);
    s.friend.at(Stage::Failed);
    s.does(1, json!({ "do": "send", "thread": 1 })).await.unwrap();
    assert_eq!(s.friend.got.lock().unwrap()[3].1[0].entries.len(), 1, "what was answered is not sent again");
    assert_eq!(s.answers(done, 1).unwrap(), [0; 0]);
    let now = s.shown(1).await;
    assert!(now.unsent == 0 && now.threads.iter().all(|t| t.resolved), "{now:?}");

    s.does(1, json!({ "do": "edit", "thread": 1, "entry": 3, "text": "再细一点" })).await.unwrap();
    let t = &s.shown(1).await.threads[0];
    assert!(!t.resolved && t.unsent == 1, "changed after it was answered, it is open again");
    s.does(1, json!({ "do": "resolve", "thread": 1, "resolved": true })).await.unwrap();
    assert_eq!(s.shown(1).await.unsent, 0);
    assert!(s.does(1, json!({ "do": "send" })).await.is_err());
}

/// An answer stands under what it is to: before the person's words that had yet to reach the agent, kept or on their
/// way, or changed since they were sent; and after the first comment, whatever became of that.
#[tokio::test]
async fn an_answer_stands_before_what_it_is_not_to() {
    let s = Site::new("comments_order");
    let texts = async |i: usize| -> Vec<String> {
        s.shown(1).await.threads[i].entries.iter().map(|e| e.text.clone()).collect()
    };
    let reply = |text: &str, send: bool| json!({ "do": "reply", "thread": 1, "text": text, "send": send });
    let answer = |thread: u32, text: &str| s.answers(json!([{ "thread": thread, "text": text }]), 1).unwrap();
    s.friend.at(Stage::Working);
    s.does(1, json!({ "do": "start", "text": "数据是真的吗？", "send": true })).await.unwrap();
    s.does(1, reply("那就注明", false)).await.unwrap();
    s.does(1, reply("写在开头", false)).await.unwrap();
    answer(1, "是示例");
    assert_eq!(texts(0).await, ["数据是真的吗？", "是示例", "那就注明", "写在开头"]);
    s.does(1, json!({ "do": "send", "thread": 1 })).await.unwrap();
    answer(1, "注明了");
    answer(1, "也写在开头了");
    let so_far = ["数据是真的吗？", "是示例", "那就注明", "写在开头", "注明了", "也写在开头了"];
    assert_eq!(texts(0).await, so_far);

    // Changed since it was sent: the answer is to the words it had.
    s.does(1, reply("字大一点", true)).await.unwrap();
    s.does(1, json!({ "do": "edit", "thread": 1, "entry": 7, "text": "字小一点" })).await.unwrap();
    answer(1, "大了");
    assert_eq!(texts(0).await[6..], ["大了", "字小一点"]);
    // Sent, and waiting for the turn to end: the agent has not read it.
    s.does(1, json!({ "do": "send", "thread": 1 })).await.unwrap();
    s.friend.at(Stage::Waiting);
    answer(1, "行距也调了");
    assert_eq!(texts(0).await[6..], ["大了", "行距也调了", "字小一点"]);
    s.friend.at(Stage::Working);
    answer(1, "小了");
    assert_eq!(texts(0).await[7..], ["行距也调了", "字小一点", "小了"]);

    // The first comment is what the thread is about: it stays first when it was never sent, and when it was changed.
    s.does(1, json!({ "do": "start", "text": "太暗" })).await.unwrap();
    s.does(1, json!({ "do": "reply", "thread": 2, "text": "标题也是" })).await.unwrap();
    answer(2, "看到了");
    assert_eq!(texts(1).await, ["太暗", "看到了", "标题也是"]);
    s.does(1, json!({ "do": "start", "text": "太亮", "send": true })).await.unwrap();
    let first = s.shown(1).await.threads[2].entries[0].id;
    s.does(1, json!({ "do": "edit", "thread": 3, "entry": first, "text": "太花" })).await.unwrap();
    answer(3, "暗了");
    assert_eq!(texts(2).await, ["太花", "暗了"]);
    s.does(1, json!({ "do": "delete", "thread": 3, "entry": first })).await.unwrap();
    assert_eq!(s.shown(1).await.threads.len(), 2, "with the first one goes the thread");
}

/// Words sent while the agent works on what came before are not answered by what it says of that: they go on waiting,
/// on the newest version too, and the thread stays open though it resolves it. Read, they go the way of any other.
#[tokio::test]
async fn what_waits_is_answered_once_it_is_read() {
    let s = Site::new("comments_waiting");
    let done =
        |text: &str, newest: u32| s.answers(json!([{ "thread": 1, "text": text, "resolved": true }]), newest).unwrap();
    let again = json!({ "do": "send", "thread": 1 });
    s.friend.at(Stage::Working);
    s.does(1, json!({ "do": "start", "text": "数据是真的吗？", "send": true })).await.unwrap();
    s.does(1, json!({ "do": "reply", "thread": 1, "text": "那就注明", "send": true })).await.unwrap();
    *s.friend.behind.lock().unwrap() = true;
    assert_eq!(s.shown(1).await.threads[0].stage.as_ref().unwrap().kind, Stage::Working, "the first is worked on");

    assert_eq!(s.publishes(), 2);
    assert_eq!(done("是示例", 2), [1], "it is told that the thread stays open");
    assert_eq!(s.publishes(), 3);
    let t = &s.shown(3).await.threads[0];
    let stage = t.stage.as_ref().unwrap();
    assert_eq!((stage.kind, stage.text.as_str(), stage.again), (Stage::Waiting, "等小林处理", false));
    assert!(!t.resolved && t.unsent == 0 && t.here, "{t:?}");
    assert!(s.does(3, again.clone()).await.is_err(), "on its way, it is not sent twice");

    // Read, and nothing said of it: that shows, and it can go again.
    *s.friend.behind.lock().unwrap() = false;
    s.friend.at(Stage::Unanswered);
    let t = &s.shown(3).await.threads[0];
    assert!(t.stage.as_ref().unwrap().kind == Stage::Unanswered && t.stage.as_ref().unwrap().again, "{t:?}");
    s.does(3, again).await.unwrap();
    assert_eq!(s.friend.got.lock().unwrap()[2].1[0].entries.len(), 1, "without what was answered");
    s.friend.at(Stage::Working);
    assert_eq!(done("注明了", 3), [0; 0]);
    let t = &s.shown(3).await.threads[0];
    assert!(t.resolved && t.stage.is_none(), "{t:?}");
    let texts: Vec<_> = t.entries.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, ["数据是真的吗？", "是示例", "那就注明", "注明了"]);
}

/// What came to nothing can be sent again, what is under way cannot, and words changed since are sent anew.
#[tokio::test]
async fn what_came_to_nothing_is_sent_again() {
    let s = Site::new("comments_again");
    s.does(1, json!({ "do": "start", "text": "太暗", "send": true })).await.unwrap();
    let again = json!({ "do": "send", "thread": 1 });
    assert!(s.does(1, again.clone()).await.is_err(), "still waiting");
    for stage in [Stage::Failed, Stage::Unanswered] {
        s.friend.at(stage);
        let t = &s.shown(1).await.threads[0];
        assert!(t.stage.as_ref().unwrap().again && t.unsent == 0, "{stage}");
        s.does(1, again.clone()).await.unwrap();
    }
    assert_eq!(s.friend.got.lock().unwrap().len(), 3);
    s.friend.at(Stage::Working);
    let edit = |entry: u32, text: &str| json!({ "do": "edit", "thread": 1, "entry": entry, "text": text });
    s.does(1, edit(1, "太暗")).await.unwrap();
    assert_eq!(s.shown(1).await.unsent, 0, "the same words are no change");
    s.does(1, edit(1, "太亮")).await.unwrap();
    let t = &s.shown(1).await.threads[0];
    assert!(t.entries[0].edited && t.entries[0].unsent && t.stage.is_none());

    // Not reached: the comment is kept to be sent later, and a form stays the browser's.
    *s.friend.away.lock().unwrap() = true;
    let kept = s.does(1, json!({ "do": "start", "text": "字太小", "send": true })).await.unwrap();
    assert_eq!((&kept["thread"], &kept["problem"]), (&json!(2), &json!("不在")));
    assert_eq!(s.does(1, json!({ "do": "send", "forms": [{ "data": 1 }] })).await.unwrap_err(), "不在");
    let now = s.shown(1).await;
    assert_eq!((now.threads.len(), now.unsent), (2, 2));
    // While one send is going out another waits.
    let _going = s.desk.sending(&s.id).unwrap();
    assert!(s.does(1, json!({ "do": "send" })).await.unwrap_err().contains("上一次还在发"));
}

/// Each version has its comments: a thread stays on the one it was started on, goes to the newest while it waits, and
/// is on the one that was the newest when it was answered; one on an old version is not brought to one already out.
#[tokio::test]
async fn each_version_has_its_comments() {
    let s = Site::new("comments_versions");
    s.does(1, json!({ "do": "start", "text": "第一版的", "send": true })).await.unwrap();
    s.does(1, json!({ "do": "start", "text": "还没发的" })).await.unwrap();
    assert_eq!(s.publishes(), 2);
    assert_eq!(s.split(2).await, (vec![1, 2], vec![]), "both wait for an answer");
    s.friend.at(Stage::Working);
    s.answers(json!([{ "thread": 1, "text": "改了", "resolved": true }]), 2).unwrap();
    s.does(1, json!({ "do": "start", "text": "回头看第一版" })).await.unwrap();
    assert_eq!(s.split(2).await, (vec![1, 2], vec![(3, 1)]), "v2 was out when it was written");
    assert_eq!(s.split(1).await.0, [1, 2, 3]);
    assert_eq!(s.publishes(), 3);
    assert_eq!(s.split(3).await, (vec![2, 3], vec![(1, 2)]), "answered on v2, it opens there");
    assert_eq!(s.split(2).await, (vec![1], vec![(2, 3), (3, 3)]));
    // Written on again, it goes on with the person.
    s.does(3, json!({ "do": "reply", "thread": 1, "text": "v3 又变回去了" })).await.unwrap();
    assert_eq!(s.split(3).await, (vec![1, 2, 3], vec![]));
    s.does(3, json!({ "do": "resolve", "thread": 2, "resolved": true })).await.unwrap();
    assert_eq!(s.split(3).await, (vec![1, 3], vec![(2, 1)]), "resolved unanswered, it is its own version's");
}

/// The person changes and deletes what they wrote, not what the agent did; a number is never used again; what is
/// too long, empty or not there is refused, and refused answers are given none of.
#[tokio::test]
async fn only_ones_own_words_are_changed() {
    let s = Site::new("comments_own");
    s.does(1, json!({ "do": "start", "text": "一" })).await.unwrap();
    s.does(1, json!({ "do": "start", "text": "二" })).await.unwrap();
    s.answers(json!([{ "thread": 1, "text": "好" }]), 1).unwrap();
    let on = |act: &str, entry: u32| json!({ "do": act, "thread": 1, "entry": entry });
    let mut edit = on("edit", 3);
    edit["text"] = json!("不好");
    assert!(s.does(1, edit).await.unwrap_err().contains("自己写的"));
    assert!(s.does(1, on("delete", 3)).await.unwrap_err().contains("自己写的"));
    s.does(1, json!({ "do": "delete", "thread": 2, "entry": 2 })).await.unwrap();
    assert_eq!(s.does(1, json!({ "do": "start", "text": "三" })).await.unwrap()["thread"], 3);
    s.does(1, on("delete", 1)).await.unwrap();
    assert_eq!(s.shown(1).await.threads.iter().map(|t| t.id).collect::<Vec<_>>(), [3], "with its first word it goes");

    let before = s.desk.read(&s.root, &s.id).unwrap();
    for refused in [
        json!({ "do": "start", "text": "  " }),
        json!({ "do": "start", "text": "字".repeat(4001) }),
        json!({ "do": "reply", "thread": 9, "text": "x" }),
        json!({ "do": "send", "forms": [{ "data": "x".repeat(64 * 1024) }] }),
    ] {
        assert!(s.does(1, refused.clone()).await.is_err(), "{refused:.80}");
    }
    for (answers, why) in [
        (json!([{ "thread": 3, "text": "好" }, { "thread": 1, "text": "好" }]), "没有评论 #1"),
        (json!([{ "thread": 3, "text": " " }]), "写一句回答"),
    ] {
        let refused = s.answers(answers, 1).unwrap_err();
        assert!(refused.contains(why), "{refused}");
    }
    assert_eq!(s.desk.read(&s.root, &s.id).unwrap(), before);
}

/// They are kept beside the versions, where no page can read them, and a file that cannot be read is said rather
/// than written over.
#[tokio::test]
async fn comments_are_kept_with_the_artifact() {
    let s = Site::new("comments_kept");
    let mut changes = s.desk.changes();
    s.does(1, json!({ "do": "start", "text": "一" })).await.unwrap();
    assert_eq!(changes.try_recv().unwrap(), s.id, "whoever shows them is told");
    let kept = s.root.join(&s.id).join(".comments.json");
    assert!(kept.is_file() && file(&s.root, &s.id, 1, "../.comments.json").is_none());
    assert_eq!(versions(&s.root, &s.id).len(), 1);
    let again = Desk::default().read(&s.root, &s.id).unwrap();
    assert_eq!(again.threads.len(), 1, "another start of the service finds them");
    std::fs::write(&kept, "{").unwrap();
    assert!(s.desk.read(&s.root, &s.id).is_err());
    let start = |c: &mut Comments| c.start((1, 1), None, Said::Text { text: "二".into() }, Lang::Zh);
    assert!(s.desk.change(&s.root, &s.id, start).is_err());
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "{");
    assert!(s.desk.read(&s.root, "../up").is_err());
}

/// The frames that go on to a new version by themselves are counted while they are open.
#[test]
fn a_frame_in_front_of_the_person_is_known() {
    let desk = Arc::new(Desk::default());
    let (one, two) = (desk.watch("a1"), desk.watch("a1"));
    drop(one);
    assert!(desk.is_watched("a1") && !desk.is_watched("a2"));
    drop(two);
    assert!(!desk.is_watched("a1"));
}

/// The message a send is: what came, each thread by its number with where it is, what is new in it, and how to answer;
/// `read_artifact` lists the open threads whole and the resolved ones in a line.
#[test]
fn the_agent_reads_where_each_comment_is() {
    let mut c = Comments::default();
    let area = Anchor { w: Some(0.2), h: Some(0.4), ..serde_json::from_value(spot()).unwrap() };
    let text = |t: &str| Said::Text { text: t.into() };
    c.start((1, 1), Some(serde_json::from_value(spot()).unwrap()), text(" 标题再大一点 "), Lang::Zh).unwrap();
    c.start((1, 1), None, text("配色太暗"), Lang::Zh).unwrap();
    c.start((1, 1), Some(area), text("这块挤"), Lang::Zh).unwrap();
    let form = Said::Form { label: "报名".into(), data: json!({ "days": ["一"] }) };
    c.start((1, 1), None, form, Lang::Zh).unwrap();
    let all = |c: &Comments| -> Vec<Part> {
        c.threads.iter().map(|t| Part { thread: t.clone(), entries: t.entries.clone() }).collect()
    };
    assert_eq!(
        told::message("你发布的页面上", &all(&c), Lang::Zh),
        "用户在你发布的页面上发来 3 条评论和 1 份表单：\n\n\
         评论 #1 · 在 `main > h1` 上，那里写着「v1」\n元素：`<h1>`\n标题再大一点\n\n\
         评论 #2 · 整个页面\n配色太暗\n\n\
         评论 #3 · 在 `main > h1` 里框出的一块，那里写着「v1」\n元素：`<h1>`\n这块挤\n\n\
         表单 #4「报名」\n```json\n{\n  \"days\": [\n    \"一\"\n  ]\n}\n```\n\n\
         处理完用 publish_artifact 的 replies 按编号逐条回答，可以和新版本一起发，不用改页面时只给 replies。"
    );
    let heard: HashMap<Sent, Stage> = Part::sent(&all(&c)).into_iter().map(|s| (s, Stage::Working)).collect();
    c.answer(&[Answer { thread: 2, text: "调亮了".into(), resolved: true }], 2, &heard);
    c.reply(1, "再大一点".into(), 2, Lang::En).unwrap();
    let more = Part { thread: c.threads[0].clone(), entries: c.threads[0].entries[1..].to_vec() };
    let said = told::message("the page", &[more], Lang::En);
    assert!(
        said.starts_with("The person sent 1 comment(s) from the page:\n\nComment #1 · on `main > h1`, which reads \"v1\", going on from before\n再大一点\n\n"),
        "{said}"
    );
    let listed = told::threads(&c, &heard, "你", Lang::Zh);
    assert!(
        listed.contains(
            "评论 #1 · 在 `main > h1` 上，那里写着「v1」（写在 v1）\n用户：标题再大一点\n用户（还没发给你）：再大一点"
        ),
        "{listed}"
    );
    assert!(listed.ends_with("已解决：\n#2 配色太暗"), "{listed}");
    assert_eq!(told::threads(&Comments::default(), &heard, "你", Lang::Zh), "");
}

/// A form's data as the person reads it.
#[tokio::test]
async fn a_form_is_shown_field_by_field() {
    let s = Site::new("comments_form");
    let form = Form { label: "报名".into(), data: json!({ "name": "张三", "days": ["一", "三"], "n": 2 }) };
    s.on(1, async |p| p.act(Act::Send { thread: None, forms: vec![form] }).await.unwrap().unwrap()).await;
    let e = &s.shown(1).await.threads[0].entries[0];
    let field = |k: &str, v: &str| (k.to_string(), v.to_string());
    let mut fields = e.form.clone().unwrap();
    fields.sort();
    assert_eq!(
        (e.text.as_str(), fields),
        ("报名", vec![field("days", "一, 三"), field("n", "2"), field("name", "张三")])
    );
    assert!(!e.editable);
}
