//! Getting the program and putting it in the agents' places, with a feed on disk and a stand-in for
//! the program: nothing here is downloaded, and OpenAI's program is never started.

use super::*;
use crate::testkit::{agents_config, kernel_with, test_agent};
use janus_base::paths::file_url;
use janus_base::process::Start;
use janus_kernel::Change;
use janus_store::ConfigKind;
use std::process::Command;

/// A stand-in is the program unless it says otherwise.
fn stands_in(app: &Path, _log: &Path) -> Result<()> {
    if app.join("not-openai").exists() {
        bail!("下载的程序没有通过核对");
    }
    Ok(())
}

/// The feed under `dir/feed` offers `version` alone, its zip as OpenAI lays it out; `more` goes in
/// beside the program's own files.
fn publish(dir: &Path, version: &str, more: &[&str]) {
    let feed = dir.join("feed");
    std::fs::create_dir_all(&feed).unwrap();
    let home = "ChatGPT.app/Contents/Resources/cua_node/lib/node_modules/@oai/sky/";
    let mut files = vec![
        ("ChatGPT.app/Contents/Info.plist".to_string(), 0o100644, b"the app's own".to_vec()),
        (format!("{home}{APP}/Contents/Info.plist"), 0o100644, version.as_bytes().to_vec()),
        (format!("{home}{APP}/{CLIENT}"), 0o100755, format!("program {version}").into_bytes()),
    ];
    files.extend(more.iter().map(|f| (format!("{home}{APP}/{f}"), 0o100644, vec![])));
    files.push((format!("{home}package.json"), 0o100644, b"beside it".to_vec()));
    let files: Vec<(&str, u32, &[u8])> = files.iter().map(|(n, m, b)| (n.as_str(), *m, b.as_slice())).collect();
    let zip = zip::testkit::zip(&files);
    std::fs::write(feed.join(format!("app-{version}.zip")), &zip).unwrap();
    let url = file_url(&feed.join(format!("app-{version}.zip")));
    let item = format!(
        "<item><sparkle:shortVersionString>{version}</sparkle:shortVersionString>\
         <enclosure url=\"{url}\" length=\"{}\" /></item>",
        zip.len()
    );
    for name in ["appcast.xml", "appcast-x64.xml"] {
        std::fs::write(feed.join(name), &item).unwrap();
    }
}

/// The feed `publish` writes under `dir`, asked for its newest as macOS does.
fn feed_of(dir: &Path) -> Source {
    Source { base: format!("{}/", file_url(&dir.join("feed"))), only: None, verify: stands_in }
}

/// Agents over `dir`, their program from `dir/feed`: two of Codex and one of Claude Code.
fn agents(dir: &Path) -> Arc<Agents> {
    let source = feed_of(dir);
    let k = kernel_with(dir, crate::shape::check, Box::leak(Box::default()), |_| {});
    let app = Agents::new(k, crate::AgentsConfig { computer_use: source, ..agents_config() });
    for (id, kind) in [("cx", "codex"), ("cx-2", "codex"), ("cc", "claude")] {
        app.k.db.put_config(ConfigKind::Agent, id, &test_agent(id, kind, json!({})), 1).unwrap();
    }
    app
}

/// The version of the program agent `id` has, whole.
fn placed(app: &Agents, id: &str) -> Option<String> {
    let copy = app.computer_use_home(id).join(APP);
    let client = std::fs::read_to_string(copy.join(CLIENT)).ok()?;
    let version = std::fs::read_to_string(copy.join("Contents/Info.plist")).unwrap();
    assert_eq!(client, format!("program {version}"), "one version, whole");
    let left = std::fs::read_dir(app.computer_use_home(id)).unwrap().flatten().map(|e| e.file_name());
    assert!(left.into_iter().all(|e| e == APP || e == NEXT), "nothing beside it but one that waits");
    Some(version)
}

fn standing(app: &Agents, id: &str) -> Standing {
    app.computer_use_standing(&app.agent(id).unwrap()).unwrap()
}

/// Where Janus does not get the program, no agent has a line about it, nothing is fetched, and a session
/// gets no server of it, even with a copy in the agent's place.
#[test]
fn a_system_without_it_has_none_of_it() {
    let dir = janus_base::testkit::scratch::dir("cu-not-here");
    publish(&dir, "26.1", &[]);
    let source = feed_of(&dir);
    let k = kernel_with(&dir, crate::shape::check, Box::leak(Box::default()), |c| c.features.computer_use = false);
    let app = Agents::new(k, crate::AgentsConfig { computer_use: source, ..agents_config() });
    app.k.db.put_config(ConfigKind::Agent, "cx", &test_agent("cx", "codex", json!({})), 1).unwrap();
    app.check_computer_use();
    assert!(!app.k.cfg.layout.computer_use().exists() && placed(&app, "cx").is_none());
    crate::testkit::stand_in_computer_use(&app.k.cfg.layout, "cx");
    assert!(app.computer_use_standing(&app.agent("cx").unwrap()).is_none());
    assert!(app.hold_computer_use("cx", AgentKind::Codex).is_none());
    assert!(app.computer_use_given("cx", AgentKind::Codex).is_none());
}

/// Every Codex agent gets a copy of its own, and only those; a newer version follows.
#[test]
fn every_codex_agent_gets_its_own_copy_and_keeps_up() {
    let dir = janus_base::testkit::scratch::dir("cu-copies");
    let app = agents(&dir);
    let mut heard = app.k.changes.subscribe();
    assert!(!standing(&app, "cx").ready && standing(&app, "cx").preparing);
    publish(&dir, "26.1", &[]);
    app.check_computer_use();
    for id in ["cx", "cx-2"] {
        assert_eq!(placed(&app, id).as_deref(), Some("26.1"));
        assert!(standing(&app, id).ready && standing(&app, id).failure.is_none());
    }
    assert!(!app.agent_config("cc").exists(), "Claude Code has none");
    assert!(app.computer_use_standing(&app.agent("cc").unwrap()).is_none());
    let mut told = vec![];
    while let Ok(Change::Agents(id)) = heard.try_recv() {
        told.push(id);
    }
    assert_eq!(told, ["cx", "cx-2", "cx", "cx-2"], "the app hears it start and end");
    let client = app.computer_use_home("cx").join(APP).join(CLIENT);
    // On Windows its name alone says that it can be run.
    assert!(Os::HERE == Os::Windows || janus_base::sys::is_executable(&std::fs::metadata(&client).unwrap()));

    std::fs::remove_file(&client).unwrap();
    app.check_computer_use();
    assert_eq!(placed(&app, "cx").as_deref(), Some("26.1"), "one with something missing is made whole");

    publish(&dir, "26.2", &[]);
    app.check_computer_use();
    assert_eq!(placed(&app, "cx").as_deref(), Some("26.2"));
    assert_eq!(placed(&app, "cx-2").as_deref(), Some("26.2"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What does not come through, or is not OpenAI's, leaves nothing behind and is said; what was
/// there stays and goes on.
#[test]
fn a_download_that_fails_leaves_nothing_and_takes_nothing_away() {
    let dir = janus_base::testkit::scratch::dir("cu-fails");
    let app = agents(&dir);
    let cache = app.k.cfg.layout.computer_use();
    let empty = || std::fs::read_dir(&cache).into_iter().flatten().count() == 0;
    app.check_computer_use();
    let s = standing(&app, "cx");
    assert_eq!(s.failure.unwrap().fault, janus_base::problem::install::Fault::Network, "no feed to read");
    assert!(!s.ready && !s.preparing);

    publish(&dir, "26.1", &["not-openai"]);
    app.check_computer_use();
    assert!(standing(&app, "cx").failure.unwrap().detail.contains("没有通过核对"));
    assert!(empty() && placed(&app, "cx").is_none(), "one that is not OpenAI's is kept nowhere");

    // The zip is cut short: the server says more than it has.
    publish(&dir, "26.1", &[]);
    let zip = dir.join("feed/app-26.1.zip");
    let whole = std::fs::read(&zip).unwrap();
    std::fs::write(&zip, &whole[..whole.len() - 40]).unwrap();
    app.check_computer_use();
    assert!(standing(&app, "cx").failure.is_some() && empty() && placed(&app, "cx").is_none());

    publish(&dir, "26.1", &[]);
    app.check_computer_use();
    assert!(standing(&app, "cx").failure.is_none());
    publish(&dir, "26.2", &["not-openai"]);
    app.check_computer_use();
    assert_eq!(placed(&app, "cx").as_deref(), Some("26.1"));
    assert!(standing(&app, "cx").ready && standing(&app, "cx").failure.is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a Janus stopped halfway left is cleared, and never taken for a copy.
#[test]
fn a_copy_left_halfway_is_made_anew() {
    let dir = janus_base::testkit::scratch::dir("cu-halfway");
    let app = agents(&dir);
    let half = app.computer_use_home("cx").join(".staging-x").join(APP);
    std::fs::create_dir_all(half.join("Contents")).unwrap();
    assert!(!standing(&app, "cx").ready && app.computer_use_given("cx", AgentKind::Codex).is_none());
    publish(&dir, "26.1", &[]);
    app.check_computer_use();
    assert_eq!(placed(&app, "cx").as_deref(), Some("26.1"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// An agent saved while the program is downloaded gets its copy with the others, and is told.
#[test]
fn an_agent_saved_during_the_download_gets_its_copy_too() {
    let dir = janus_base::testkit::scratch::dir("cu-late");
    let app = agents(&dir);
    publish(&dir, "26.1", &[]);
    let mut job = PrepareGuard::begin(&app, &app.computer_users().unwrap()).unwrap();
    app.k.db.put_config(ConfigKind::Agent, "late", &test_agent("late", "codex", json!({})), 1).unwrap();
    app.check_computer_use();
    assert!(placed(&app, "late").is_none(), "one at a time");
    let got = app.get_computer_use(&mut job.ids);
    assert_eq!(job.ids, ["cx", "cx-2", "late"]);
    job.finish(got);
    assert_eq!(placed(&app, "late").as_deref(), Some("26.1"));
    assert!(standing(&app, "late").ready);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A copy a session holds stays as it is; the next session has the new one, made and checked
/// before it opens.
#[test]
fn a_copy_in_use_is_not_replaced() {
    let dir = janus_base::testkit::scratch::dir("cu-held");
    let app = agents(&dir);
    publish(&dir, "26.1", &[]);
    app.check_computer_use();
    let held = app.hold_computer_use("cx", AgentKind::Codex).expect("a copy to hold");
    publish(&dir, "26.2", &[]);
    app.check_computer_use();
    assert_eq!(placed(&app, "cx").as_deref(), Some("26.1"), "a session has it");
    assert_eq!(placed(&app, "cx-2").as_deref(), Some("26.2"));
    assert!(
        app.computer_use_home("cx").join(NEXT).join(APP).is_dir() && !app.computer_use_home("cx-2").join(NEXT).exists()
    );
    drop(held);
    let _held = app.hold_computer_use("cx", AgentKind::Codex).unwrap();
    assert_eq!(placed(&app, "cx").as_deref(), Some("26.2"), "brought up to date as the next session opens");
    assert!(!app.computer_use_home("cx").join(NEXT).exists());
    assert!(app.hold_computer_use("cc", AgentKind::Claude).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Stays until it is ended: what `a_running_copy_outlives_its_agent` runs out of a copy, this test
/// program being one that can be copied and run anywhere.
#[test]
#[ignore = "run by a_running_copy_outlives_its_agent"]
fn stays_running() {
    std::thread::sleep(Duration::from_secs(60));
}

/// A copy something still runs from is neither replaced nor deleted with its agent: the rest of
/// the agent goes at once, the copy when it stopped.
#[test]
fn a_running_copy_outlives_its_agent() {
    let dir = janus_base::testkit::scratch::dir("cu-running");
    let app = agents(&dir);
    publish(&dir, "26.1", &[]);
    app.check_computer_use();
    let home = app.computer_use_home("cx");
    let service = home.join(APP).join("Contents/MacOS/service").with_extension(std::env::consts::EXE_EXTENSION);
    std::fs::create_dir_all(service.parent().unwrap()).unwrap();
    std::fs::copy(std::env::current_exe().unwrap(), &service).unwrap();
    let mut running = Command::new(&service)
        .args(["--ignored", "--exact", "computer_use::tests::stays_running"])
        .stdout(std::process::Stdio::null())
        .start()
        .unwrap();
    assert!((0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        runs_from(&home)
    }));
    publish(&dir, "26.2", &[]);
    app.check_computer_use();
    assert_eq!(std::fs::read_to_string(home.join(APP).join("Contents/Info.plist")).unwrap(), "26.1");

    std::fs::write(app.agent_config("cx").join("auth.json"), "{}").unwrap();
    std::fs::create_dir_all(app.agent_dir("cx").join("home")).unwrap();
    app.remove_agent("cx").unwrap();
    assert!(service.is_file(), "left while it runs");
    assert!(!app.agent_config("cx").join("auth.json").exists() && !app.agent_dir("cx").join("home").exists());
    assert!(!app.clear_left_computer_use().unwrap(), "still running");
    app.remove_agent("cx-2").unwrap();
    assert!(!app.agent_dir("cx-2").exists(), "one that does not run goes with its agent");

    running.kill().unwrap();
    running.wait().unwrap();
    std::fs::create_dir_all(app.agent_config("someone").join("sessions")).unwrap();
    assert!(app.clear_left_computer_use().unwrap());
    assert!(!app.agent_dir("cx").exists());
    assert!(app.agent_config("someone").exists(), "a folder with anything else in it is not touched");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What sessions showed is said on the agent's line until one shows otherwise; the permission is
/// the Mac's, so it stands for every agent.
#[test]
fn what_a_session_showed_stands_until_the_next_shows_otherwise() {
    let dir = janus_base::testkit::scratch::dir("cu-seen");
    let app = agents(&dir);
    let mut heard = app.k.changes.subscribe();
    app.computer_use_seen("cx", Seen::NotStarted("exited".into()));
    assert_eq!(standing(&app, "cx").not_started.as_deref(), Some("exited"));
    assert!(standing(&app, "cx-2").not_started.is_none());
    app.computer_use_seen("cx-2", Seen::NotPermitted);
    assert!(standing(&app, "cx").not_permitted);
    app.computer_use_seen("cx", Seen::Works);
    assert!(standing(&app, "cx").not_started.is_none() && !standing(&app, "cx-2").not_permitted);
    let told =
        |heard: &mut tokio::sync::broadcast::Receiver<Change>| std::iter::from_fn(|| heard.try_recv().ok()).count();
    assert_eq!(told(&mut heard), 3);
    app.computer_use_seen("cx", Seen::Works);
    assert_eq!(told(&mut heard), 0, "nothing new, nothing told");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program macOS does not confirm as OpenAI's is refused: here, scripts.
#[cfg(target_os = "macos")]
#[test]
fn a_program_openai_did_not_sign_is_refused() {
    let dir = janus_base::testkit::scratch::dir("cu-unsigned");
    let app = dir.join(APP);
    for program in [CLIENT, "Contents/MacOS/SkyComputerUseService"] {
        std::fs::create_dir_all(app.join(program).parent().unwrap()).unwrap();
        std::fs::write(app.join(program), "#!/bin/sh\n").unwrap();
    }
    assert!(verified(&app, &dir.join("log")).unwrap_err().to_string().contains("没有通过核对"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where one release is written in the code, that one is taken whatever is newest, and takes the place of any
/// other, a newer one too: a Janus gone back to an older version has the one it knows.
#[test]
fn the_release_written_in_the_code_is_taken_and_no_other() {
    const ONE: pinned::Pinned = pinned::Pinned {
        version: "26.1",
        package: "a.msix",
        length: 0,
        entry: "app/%40oai/operate.exe",
        ..pinned::HERE
    };
    let dir = janus_base::testkit::scratch::dir("cu-pinned-release");
    let beside = dir.join("feed/releases/26.1");
    std::fs::create_dir_all(&beside).unwrap();
    let zip = zip::testkit::zip(&[(ONE.entry, 0, b"the one"), ("app/other.exe", 0, b"another")]);
    std::fs::write(beside.join("a.msix"), &zip).unwrap();
    let sha256 = janus_base::util::hex(&<sha2::Sha256 as sha2::Digest>::digest(b"the one")).leak();
    let only: &'static pinned::Pinned = Box::leak(Box::new(pinned::Pinned { length: zip.len() as u64, sha256, ..ONE }));
    let source = Source { only: Some(only), ..feed_of(&dir) };
    let k = kernel_with(&dir, crate::shape::check, Box::leak(Box::default()), |_| {});
    let app = Agents::new(k, crate::AgentsConfig { computer_use: source, ..agents_config() });
    app.k.db.put_config(ConfigKind::Agent, "cx", &test_agent("cx", "codex", json!({})), 1).unwrap();
    let cache = app.k.cfg.layout.computer_use();
    let newer = cache.join("27.0").join(APP).join(CLIENT);
    std::fs::create_dir_all(newer.parent().unwrap()).unwrap();
    std::fs::write(newer, "a newer one").unwrap();
    std::fs::write(cache.join("27.0/.janus-runtime.json"), "{}").unwrap();
    switch_current(&cache, "27.0").unwrap();

    app.check_computer_use();
    assert!(standing(&app, "cx").failure.is_none(), "{:?}", standing(&app, "cx").failure);
    assert_eq!(std::fs::read(app.computer_use_home("cx").join(APP).join(CLIENT)).unwrap(), b"the one");
    assert!(!cache.join("27.0").exists());
    let (feed, away) = (dir.join("feed"), dir.join("away"));
    std::fs::rename(&feed, &away).unwrap();
    app.check_computer_use();
    assert!(standing(&app, "cx").failure.is_none(), "it is here: nothing is asked for");

    // A copy of another version, as after an update of Janus: not given, and not said to be ready.
    let own = app.computer_use_home("cx").join(APP).join(CLIENT);
    std::fs::write(&own, "the one before").unwrap();
    assert!(!standing(&app, "cx").ready && app.computer_use_given("cx", AgentKind::Codex).is_none());
    assert!(app.serve_computer_use("cx", AgentKind::Codex).is_err());
    // The one kept to copy from is gone too, its folder is not: got again.
    std::fs::remove_file(cache.join("26.1").join(APP).join(CLIENT)).unwrap();
    app.check_computer_use();
    assert!(standing(&app, "cx").failure.is_some(), "it cannot be had now");
    std::fs::rename(&away, &feed).unwrap();
    app.check_computer_use();
    assert!(standing(&app, "cx").ready, "{:?}", standing(&app, "cx").failure);
    assert_eq!(std::fs::read(own).unwrap(), b"the one");
}
