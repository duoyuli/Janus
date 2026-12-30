//! The service's flow tests' harness: an app served as a real Janus serves one, over the scene
//! and the waits every flow test shares (`janus_session::testkit::flow`) with what goal runs' flows
//! add (`janus_runs::testkit::flow`), and what only the service
//! does there: reach a Solo's sessions, hear the global stream, stop every holder at a restart.

use super::*;
use crate::app::Configs;
pub(super) use janus_runs::testkit::flow::*;
pub(super) use janus_session::serve::SessionServers;
pub(super) use janus_session::testkit::flow::*;

pub(super) struct Harness {
    pub(super) app: Arc<App>,
    pub(super) dir: PathBuf,
    pub(super) repo: PathBuf,
}

impl Stage for Harness {
    type App = Arc<App>;

    fn app(&self) -> &Arc<App> {
        &self.app
    }

    fn dir(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        show_if_failed(&self.dir);
    }
}

impl GoalServing for App {
    fn goal_runs(&self) -> Arc<janus_runs::Runs> {
        self.runs.clone()
    }
}

/// The service serves the `janus` tools of a run's and a Solo's sessions alike: each holder's
/// own server answers its sessions.
impl SessionServers for App {
    async fn janus(&self, id: &str, token: &str, seat: &SessionKey, req: Value) -> Result<Option<Value>> {
        match self.runs.run(id) {
            Some(_) => self.runs.janus(id, token, seat, req).await,
            None => self.solos.janus(id, token, seat, req).await,
        }
    }

    async fn routed(&self, id: &str, token: &str, seat: &SessionKey, req: Value) -> Result<Option<Value>> {
        match self.runs.run(id) {
            Some(_) => self.runs.routed(id, token, seat, req).await,
            None => self.solos.routed(id, token, seat, req).await,
        }
    }

    fn computer_use(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        message: Value,
    ) -> Result<Option<tokio::sync::mpsc::UnboundedReceiver<Value>>> {
        match self.runs.run(id) {
            Some(_) => self.runs.computer_use(id, token, seat, message),
            None => self.solos.computer_use(id, token, seat, message),
        }
    }
}

impl Serving for App {
    fn secret(&self, id: &str) -> String {
        match (self.runs.run(id), self.solos.solo(id)) {
            (Some(r), _) => r.hub.st.lock().unwrap().mcp_token.clone(),
            (None, Some(s)) => s.hub.st.lock().unwrap().mcp_token.clone(),
            (None, None) => String::new(),
        }
    }
}

/// `members`: (employee id, writable). The first one leads.
pub(super) fn harness(name: &str, members: &[(&str, bool)], script: Value) -> Harness {
    harness_with(name, members, script, |_| {})
}

/// `harness` with some of the app's settings changed by `set`.
pub(super) fn harness_with(
    name: &str,
    members: &[(&str, bool)],
    script: Value,
    set: impl FnOnce(&mut Configs),
) -> Harness {
    let (dir, repo) = scene(name, script);
    let app = served_app(&dir, set);
    cast(&app, &dir, &repo, members);
    Harness { app, dir, repo }
}

/// An app over `dir` as a real Janus runs one: its routes served on a free local port, which the
/// MCP URLs it hands to agents point at, so the scripted agent calls the janus tools over HTTP as
/// a real one does. `set` changes some of its settings. Restarts in the tests make a new one.
pub(super) fn served_app(dir: &Path, set: impl FnOnce(&mut Configs)) -> Arc<App> {
    let (listener, addr) = local_port();
    let app = test_app_with(dir, |cfg| {
        cfg.shared.addr = addr;
        set(cfg)
    });
    serve(listener, crate::api::router(app.clone()));
    app
}

/// The service behind `app` exits, leaving what a process that ends leaves: its agents are killed
/// and it reads and writes the database no more. The real service's home lock lets a new one start
/// only then, so a restart in these tests stops the old `App` before making the new one.
pub(super) async fn stop(app: &App) {
    stop_runs(&app.runs).await;
    // A chat's, a Loop's or a consolidation's agent too: one left running beside the new app's
    // took the same session after a restart, as no real restart does.
    for solo in janus_session::testkit::drain(&app.solos.registry) {
        stop_hub(&solo.hub).await;
    }
}

/// The global stream's `run` notices, as a client hears them: how many it has had of each record
/// since `Notices::new`.
pub(super) struct Notices {
    rx: tokio::sync::broadcast::Receiver<janus_kernel::Change>,
    heard: HashMap<String, usize>,
}

impl Notices {
    pub(super) fn new(app: &App) -> Self {
        Notices { rx: app.k.changes.subscribe(), heard: HashMap::new() }
    }

    /// How many notices of record `id` have come so far.
    pub(super) fn of(&mut self, id: &str) -> usize {
        while let Ok(c) = self.rx.try_recv() {
            if let janus_kernel::Change::Run { run, .. } = c {
                *self.heard.entry(run).or_default() += 1;
            }
        }
        self.heard.get(id).copied().unwrap_or_default()
    }
}

/// Wait until the global stream has told of record `id` `n` times since `notices` began.
pub(super) async fn told(app: &App, notices: &mut Notices, id: &str, n: usize, what: &str) {
    if settle(app, Duration::from_secs(60), || notices.of(id) >= n).await {
        return;
    }
    panic!("the global stream told of {id} {} times, waiting for {what}", notices.of(id));
}

/// The person's action `a` on live run or Solo `run`.
pub(super) fn act(h: &Harness, run: &str, a: Value) {
    match (h.app.runs.run(run), h.app.solos.solo(run)) {
        (Some(r), _) => h.app.runs.action(&r, &action_of(a)).unwrap(),
        (None, Some(s)) => h.app.solos.solo_action(&s, &action_of(a)).unwrap(),
        (None, None) => panic!("{run} is not live"),
    }
}

/// A client that asks as the app on this Mac asks.
pub(super) fn mac(app: &App) -> reqwest::Client {
    crate::api::as_this_mac(&app.k.cfg.layout)
}

pub(super) async fn get(app: &App, path: &str) -> (u16, String) {
    let r = mac(app).get(format!("http://{}{path}", app.k.cfg.addr)).send().await.unwrap();
    (r.status().as_u16(), r.text().await.unwrap())
}

/// POST `body` to `path` of the served app, as the Mac app does: the status and the answer.
pub(super) async fn post(app: &App, path: &str, body: Value) -> (u16, Value) {
    let r = mac(app).post(format!("http://{}{path}", app.k.cfg.addr)).json(&body).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap())
}

/// `post`, answered with success.
pub(super) async fn post_ok(h: &Harness, path: &str, body: Value) -> Value {
    let (status, said) = post(&h.app, path, body.clone()).await;
    assert_eq!(status, 200, "{path} {body}: {said}");
    said
}

/// The page of chat or Loop session `solo` as the app reads it.
pub(super) async fn page(h: &Harness, solo: &str) -> Value {
    let (status, body) = get(&h.app, &format!("/api/solos/{solo}/view?session=member:lead&events=1&lang=zh")).await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).unwrap()
}

/// What the conversation of `solo` draws as said by the person.
pub(super) async fn bubbles(h: &Harness, solo: &str) -> Vec<String> {
    let shown = page(h, solo).await;
    let lines = shown["lines"].as_object().unwrap().values().filter(|l| l["kind"] == "bubbles");
    let items = lines.flat_map(|l| l["items"].as_array().unwrap().iter());
    items.filter(|b| b["by"].is_null()).map(|b| b["text"].as_str().unwrap().to_string()).collect()
}

/// The person says `text` to the lead, whose turn does as it says in brackets and is over.
pub(super) async fn ask_lead(h: &Harness, run: &str, text: &str) {
    let turns = || events(&h.app, run).iter().filter(|e| e.kind.as_str() == "session.prompt").count();
    let before = turns();
    act(h, run, json!({ "type": "message", "member": "lead", "text": text }));
    assert!(settle(&h.app, Duration::from_secs(60), || turns() > before).await, "{text}");
    lead_idle(&h.app, run).await;
}

/// The lead answers what `subtask` last asked, by its number.
pub(super) async fn answer_question(h: &Harness, run: &str, subtask: &str, text: &str) {
    let asked = events(&h.app, run)
        .into_iter()
        .rfind(|e| e.kind.as_str() == "question.asked" && e.subtask.as_deref() == Some(subtask))
        .and_then(|e| e.data)
        .unwrap();
    let to = h.app.sessions.named(run, asked["key"].as_str().unwrap());
    let (said, err) = tool(&h.app, run, "lead", "send", json!({ "to": to, "text": text })).await;
    assert!(!err && to.starts_with('#') && said.contains("已"), "{to}: {said}");
}
