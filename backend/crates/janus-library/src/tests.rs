//! The library through `App`: what each operation keeps, refuses and leaves behind.

use super::*;
use crate::testkit::library as test_app;
use janus_base::paths::Written;
use janus_base::process::Start;
use janus_base::sys::RealPath;
use std::sync::Arc;

fn app(name: &str) -> (Arc<Library>, PathBuf) {
    let dir = janus_base::testkit::scratch::dir(&format!("library-{name}"));
    (test_app(&dir), dir)
}

fn sh(dir: &Path, args: &[&str]) {
    janus_base::testkit::git(dir, args);
}

fn skill_folder(dir: &Path, name: &str, body: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("SKILL.md"), format!("---\nname: {name}\ndescription: does {name}\n---\n{body}\n"))
        .unwrap();
}

/// A skill written in Janus: stored by content, named for every agent, edited into a new revision.
#[tokio::test]
async fn editor_skills_are_stored_and_edited() {
    let (app, dir) = app("editor");
    let item = app
        .create_skill(&json!({ "name": "Release Notes", "description": "写发布说明", "content": "按模板写。" }))
        .await
        .unwrap();
    assert_eq!(item.name, "release-notes");
    assert_eq!(item.origin, Origin::Created);
    let text = app.skill_text(&item).unwrap();
    assert!(text.starts_with("---\nname: release-notes\ndescription: \"写发布说明\"\n---"), "{text}");
    let dup = app.create_skill(&json!({ "name": "release-notes", "description": "d", "content": "x" })).await;
    assert!(dup.unwrap_err().to_string().contains("已经有"));
    assert!(app.create_skill(&json!({ "name": "x", "content": "no description" })).await.is_err());

    let edited = app
        .edit_skill(&item.id, &json!({ "name": "release-notes", "content": text.replace("按模板写", "按新模板写") }))
        .await
        .unwrap();
    assert_ne!(edited.revision, item.revision);
    assert!(!app.store_dir().join(&item.revision).exists(), "the old tree is swept");
    assert_eq!(edited.description, "写发布说明");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The name of the skill router goes to no skill: not a new one, a renamed one or a saved script, and
/// an imported one gets the next. A skill that had it before Janus took it is edited as ever, and
/// takes another name; the router's name of before is free.
#[tokio::test]
async fn the_skill_routers_name_is_taken() {
    let (app, dir) = app("router-name");
    let body = |name: &str| json!({ "name": name, "description": "d", "content": "x" });
    let refused = |r: Result<Resource>| r.unwrap_err().to_string().contains("留给 Janus 的 Skill 路由");
    assert!(refused(app.create_skill(&body(SKILL_ROUTER)).await));
    assert!(refused(app.save_code_skill(SKILL_ROUTER, "d", "export default async () => 1").await));
    let item = app.create_skill(&body("janus-skills")).await.unwrap();
    assert!(refused(app.edit_skill(&item.id, &body(SKILL_ROUTER)).await));
    skill_folder(&dir.join("theirs"), SKILL_ROUTER, "x");
    let imported = app.import_skill_folder(&dir.join("theirs").written()).await.unwrap();
    assert_eq!(imported.name, format!("{SKILL_ROUTER}-2"));

    let before = Resource { name: SKILL_ROUTER.into(), ..item };
    app.put_item(&before).unwrap();
    let edited = app.edit_skill(&before.id, &body(SKILL_ROUTER)).await.unwrap();
    assert_eq!(edited.name, SKILL_ROUTER);
    assert_eq!(app.edit_skill(&before.id, &body("mine")).await.unwrap().name, "mine");
    assert!(refused(app.edit_skill(&before.id, &body(SKILL_ROUTER)).await));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A script `run_code` saved is a skill written in Janus with its `code.js`, which an edit keeps;
/// one without a default export, a bad name, no description or a taken name is refused. Code mode
/// is on until turned off, and takes only true or false.
#[tokio::test]
async fn skills_with_code_are_saved_and_kept_through_edits() {
    let (app, dir) = app("code");
    let code = "export default async (args) => args.n + 1\n";
    let item = app.save_code_skill("add-one", "Add one to args.n", code).await.unwrap();
    assert_eq!((item.origin.clone(), app.skill_code(&item).as_deref()), (Origin::Created, Some(code)));
    assert!(app.skill_text(&item).unwrap().contains("skills.add_one(args)"));
    for (name, about, code, why) in [
        ("no-export", "d", "const x = 1", "export default"),
        ("！！", "d", code, "Skill 名称"),
        ("quiet", " ", code, "描述"),
        ("add-one", "d", code, "已经有"),
    ] {
        let err = app.save_code_skill(name, about, code).await.unwrap_err().to_string();
        assert!(err.contains(why), "{name}: {err}");
    }
    let text = app.skill_text(&item).unwrap();
    let edited =
        app.edit_skill(&item.id, &json!({ "name": "add-one", "content": text + "\n更多说明。" })).await.unwrap();
    assert_ne!(edited.revision, item.revision);
    assert_eq!(app.skill_code(&edited).as_deref(), Some(code), "the edit keeps the code");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder is copied once; refreshing copies it again. Only editor skills are edited in place.
#[tokio::test]
async fn folder_skills_are_copied_and_refreshed() {
    let (app, dir) = app("folder");
    let src = dir.join("mine/PDF Tools");
    skill_folder(&src, "PDF Tools", "v1");
    let item = app.import_skill_folder(&src.written()).await.unwrap();
    assert_eq!(item.name, "pdf-tools");
    let again = app.import_skill_folder(&src.written()).await.unwrap();
    assert_eq!(again.name, "pdf-tools-2", "a taken name gets a suffix");
    assert_eq!(again.revision, item.revision, "one stored tree for the same content");
    skill_folder(&src, "PDF Tools", "v2");
    let fresh = app.refresh_item(&item.id).await.unwrap();
    assert_ne!(fresh.revision, item.revision);
    assert!(app.edit_skill(&item.id, &json!({ "name": "x", "content": "y" })).await.is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn folder_preview_distinguishes_a_full_page_from_a_truncated_scan() {
    let (app, dir) = app("scan-limits");
    let root = dir.join("skills");
    for n in 0..500 {
        skill_folder(&root.join(format!("s{n:03}")), "skill", "test");
    }
    let scan = |p: &Path| app.scan_skill_folder(p.to_str().unwrap()).unwrap();
    assert_eq!(scan(&root)["warnings"], json!([]));
    skill_folder(&root.join("s500"), "extra", "test");
    let limited = scan(&root);
    assert_eq!(limited["offers"].as_array().unwrap().len(), 500);
    assert!(limited["warnings"][0].as_str().unwrap().contains("500"));
    let deep = dir.join("deep");
    skill_folder(&deep.join("a/b/c/d/e/f/g/h/i"), "deep", "test");
    assert!(scan(&deep)["warnings"][0].as_str().unwrap().contains("8"));
    assert_eq!(scan(&deep.join("a"))["offers"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn folder_selection_imports_only_picked_skills() {
    let (app, dir) = app("folder-selection");
    let root = dir.join("local skills");
    let alpha = root.join("alpha");
    let beta = root.join(".agents/skills/beta");
    let outside = dir.join("outside");
    skill_folder(&alpha, "alpha", "v1");
    skill_folder(&alpha.join("examples/inner"), "inner", "part of alpha");
    skill_folder(&beta, "beta", "v1");
    skill_folder(&root.join("unselected"), "unselected", "v1");
    skill_folder(&root.join("node_modules/ignored"), "ignored", "v1");
    skill_folder(&root.join(".git/ignored"), "ignored", "v1");
    skill_folder(&outside, "outside", "v1");
    janus_base::sys::link(&outside, root.join("link")).unwrap();
    std::fs::write(root.join("mcp.json"), r#"{"mcpServers":{"search":{"command":"search-mcp"}}}"#).unwrap();
    let root = root.real_path().unwrap();
    let path = root.to_str().unwrap();

    let preview = app.scan_skill_folder(path).unwrap();
    let offered: Vec<_> = preview["offers"].as_array().unwrap().iter().map(|o| o["path"].as_str().unwrap()).collect();
    assert_eq!(offered, [".agents/skills/beta", "alpha", "unselected"]);
    assert!(app.items().unwrap().is_empty(), "preview does not import");
    let single = app.scan_skill_folder(alpha.to_str().unwrap()).unwrap();
    assert_eq!(single["offers"].as_array().unwrap().len(), 1);
    assert_eq!(single["offers"][0]["path"], "");
    assert_eq!(single["offers"][0]["name"], "alpha");

    for invalid in ["../outside", outside.to_str().unwrap(), "link", "alpha/examples/inner"] {
        let error = app.import_skill_selection(path, &["alpha".into(), invalid.into()]).await.unwrap_err();
        assert!(error.to_string().contains("没有 Skill 路径"));
        assert!(app.items().unwrap().is_empty(), "invalid selection must not import alpha");
    }

    let picked = [".agents/skills/beta".into(), "alpha".into(), "alpha".into()];
    let imported = app.import_skill_selection(path, &picked).await.unwrap();
    assert_eq!(imported["warnings"], json!([]));
    assert_eq!(imported["imported"].as_array().unwrap().len(), 2);
    let alpha_id = imported["imported"][1]["item"].as_str().unwrap();
    let alpha_item = app.item(alpha_id).unwrap();
    assert_eq!(alpha_item.origin, Origin::Folder { path: alpha.real_path().unwrap().to_str().unwrap().into() });
    assert!(app.store_dir().join(&alpha_item.revision).join("examples/inner/SKILL.md").is_file());
    assert_eq!(app.import_skill_selection(path, &picked).await.unwrap(), imported);
    let single_import = app.import_skill_selection(alpha.to_str().unwrap(), &[String::new()]).await.unwrap();
    assert_eq!(single_import["imported"][0]["item"], alpha_id);
    assert_eq!(app.items().unwrap().len(), 2);
    let preview = app.scan_skill_folder(path).unwrap();
    assert_eq!(preview["imported"], imported["imported"]);

    skill_folder(&alpha, "alpha", "v2");
    assert_ne!(app.refresh_item(alpha_id).await.unwrap().revision, alpha_item.revision);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn folder_selection_keeps_successes_when_one_copy_fails() {
    let (app, dir) = app("folder-retry");
    let root = dir.join("skills");
    let bad = root.join("bad");
    skill_folder(&root.join("good"), "good", "v1");
    skill_folder(&bad, "bad", "v1");
    let large = bad.join("too-large");
    std::fs::File::create(&large).unwrap().set_len(21 * 1024 * 1024).unwrap();
    let picked = ["good".into(), "bad".into()];

    let result = app.import_skill_selection(root.to_str().unwrap(), &picked).await.unwrap();
    assert_eq!(result["imported"].as_array().unwrap().len(), 1);
    assert_eq!(result["imported"][0]["path"], "good");
    assert!(result["warnings"][0].as_str().unwrap().contains("超过 20MB"));
    std::fs::remove_file(large).unwrap();

    let retry = app.import_skill_selection(root.to_str().unwrap(), &picked).await.unwrap();
    assert_eq!(retry["warnings"], json!([]));
    assert_eq!(retry["imported"][0], result["imported"][0]);
    assert_eq!(retry["imported"][1]["path"], "bad");
    assert_eq!(app.items().unwrap().len(), 2);
}

/// Server values live in their own 0600 file, never in the item, the view or the database.
#[tokio::test]
async fn mcp_values_stay_out_of_records() {
    let (app, dir) = app("mcp");
    let body = json!({
        "name": "github", "transport": "stdio", "command": "npx -y gh-mcp",
        "vars": [{ "name": "GITHUB_TOKEN", "value": "ghp-secret" }, { "name": "UNSET", "value": "" }]
    });
    let item = app.save_mcp(None, &body).await.unwrap();
    assert_eq!(
        item.body,
        Body::Mcp {
            server: McpServer::Stdio {
                command: "npx".into(),
                args: vec!["-y".into(), "gh-mcp".into()],
                env_keys: vec!["GITHUB_TOKEN".into(), "UNSET".into()],
            }
        }
    );
    assert_eq!(app.mcp_values(&item.id).env["GITHUB_TOKEN"], "ghp-secret");
    let view = app.library_view().unwrap().to_string();
    assert!(!view.contains("ghp-secret") && view.contains("\"set\":true"), "{view}");
    let db = std::fs::read(app.k.cfg.layout.db()).unwrap();
    assert!(!String::from_utf8_lossy(&db).contains("ghp-secret"));
    assert!(janus_base::testkit::system::is_owner_only(&app.values_path(&item.id).unwrap()));

    // The editor reads the values back, the declared ones only.
    assert_eq!(app.mcp_values_view(&item.id).unwrap(), json!({ "values": { "GITHUB_TOKEN": "ghp-secret" } }));

    // No value keeps the saved one; an empty value clears it; a key no longer listed loses its value.
    let keep = json!({ "name": "github", "transport": "stdio", "command": "npx -y gh-mcp", "vars": [{ "name": "GITHUB_TOKEN" }] });
    app.save_mcp(Some(&item.id), &keep).await.unwrap();
    assert_eq!(app.mcp_values(&item.id).env.get("GITHUB_TOKEN").map(String::as_str), Some("ghp-secret"));
    let clear = json!({ "name": "github", "transport": "stdio", "command": "npx -y gh-mcp", "vars": [{ "name": "GITHUB_TOKEN", "value": "" }] });
    app.save_mcp(Some(&item.id), &clear).await.unwrap();
    assert!(!app.mcp_values(&item.id).env.contains_key("GITHUB_TOKEN"), "an emptied value is gone");
    app.save_mcp(Some(&item.id), &body).await.unwrap();
    assert!(app.save_mcp(None, &json!({ "name": "janus", "command": "x" })).await.is_err(), "the board's name");
    let router = json!({ "name": "janus-mcp-router", "command": "x" });
    assert!(app.save_mcp(None, &router).await.is_err(), "the router's name");
    app.save_mcp(None, &json!({ "name": "janus-tools", "command": "x" })).await.expect("no longer the router's");
    // One that had the router's name before the router did: changed as any other, its name kept or given up.
    let mut before = app.item(&item.id).unwrap();
    before.name = "janus-mcp-router".into();
    app.put_item(&before).unwrap();
    app.save_mcp(Some(&item.id), &router).await.unwrap();
    app.save_mcp(Some(&item.id), &body).await.unwrap();
    assert!(app.save_mcp(Some(&item.id), &router).await.is_err(), "given up, it is the router's");
    assert!(app.save_mcp(None, &json!({ "name": "github", "command": "x" })).await.is_err(), "names are unique");

    let pasted = app
        .import_mcp_config(r#"{"mcpServers": {"github": {"command": "npx"}, "docs": {"type": "sse", "url": "https://d.example/sse", "headers": {"Authorization": "Bearer h"}}}}"#)
        .await
        .unwrap();
    let names: Vec<&str> =
        pasted["resources"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["docs", "github-2"]);
    let docs = pasted["resources"][0]["id"].as_str().unwrap();
    assert_eq!(app.mcp_values(docs).headers["Authorization"], "Bearer h");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Deleting an item takes its saved values along.
#[tokio::test]
async fn deleting_an_item_takes_its_values() {
    let (app, dir) = app("delete");
    let item = app
        .save_mcp(None, &json!({ "name": "fs", "command": "mcp-fs", "vars": [{ "name": "K", "value": "v" }] }))
        .await
        .unwrap();
    assert!(app.values_path(&item.id).unwrap().exists());
    app.delete_item(&item.id).await.unwrap();
    assert!(app.item(&item.id).is_err());
    assert!(!app.values_path(&item.id).unwrap().exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A server being prepared is prepared once per revision, and deleting it stops that: nothing it
/// owned comes back afterwards, and no result is kept for it.
#[tokio::test]
async fn deleting_a_server_being_prepared_leaves_nothing_behind() {
    let (app, dir) = app("delete-warming");
    let item = app
        .save_mcp(None, &json!({ "name": "slow", "command": "python3", "args": ["-c", "import time; time.sleep(30)"] }))
        .await
        .unwrap();
    app.warm_mcp(&item.id);
    let first = app.state.warm.lock().unwrap()[&item.id].task.id();
    app.warm_mcp(&item.id);
    assert_eq!(app.state.warm.lock().unwrap()[&item.id].task.id(), first, "the same revision once at a time");
    app.delete_item(&item.id).await.unwrap();
    assert!(!app.state.warm.lock().unwrap().contains_key(&item.id), "no result kept for it");
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    for path in app.k.cfg.layout.item_paths(&item.id) {
        assert!(!path.exists(), "{} came back", path.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Git source lists what it offers; imported items follow it on update and stay when it drops them.
#[tokio::test]
async fn git_sources_offer_import_and_update() {
    let (app, dir) = app("git");
    let upstream = dir.join("upstream");
    skill_folder(&upstream.join("skills/pdf"), "pdf", "v1");
    skill_folder(&upstream.join(".claude/skills/review"), "review", "v1");
    skill_folder(&upstream.join("deep/a/b/c/d/e/f/g/h/i"), "too-deep", "v1");
    skill_folder(&upstream.join("skills/pdf/examples/inner"), "inner", "x"); // part of pdf
    std::fs::create_dir_all(upstream.join("node_modules/x")).unwrap();
    std::fs::write(upstream.join("node_modules/x/SKILL.md"), "no").unwrap();
    // MCP servers are added by hand or pasted, never taken from a repository.
    std::fs::write(upstream.join("mcp.json"), r#"{"mcpServers": {"search": {"command": "search-mcp"}}}"#).unwrap();
    sh(&upstream, &["init", "-q"]);
    sh(&upstream, &["add", "-A"]);
    // A link in the repository, put in by its content: Git for Windows would add a folder's link as the folder.
    std::fs::write(dir.join("target"), "skills").unwrap();
    let target = janus_base::testkit::git(&upstream, &["hash-object", "-w", dir.join("target").to_str().unwrap()]);
    sh(&upstream, &["update-index", "--add", "--cacheinfo", &format!("120000,{target},linked")]);
    sh(&upstream, &["commit", "-q", "-m", "init"]);

    let url = format!("file://{}", upstream.display());
    let at = || sources::RepoAt { repo: "acme/kit".into(), git_ref: String::new(), path: String::new() };
    let deep = sources::RepoAt { path: "deep".into(), ..at() };
    assert!(app.add_source_at(deep, &url).await.unwrap_err().to_string().contains("只扫描了 8 层"));
    let src = app.add_source_at(at(), &url).await.unwrap();
    let id = src["id"].as_str().unwrap().to_string();
    let offered: Vec<&str> = src["offers"].as_array().unwrap().iter().map(|o| o["path"].as_str().unwrap()).collect();
    assert_eq!(
        offered,
        [".claude/skills/review", "skills/pdf"],
        "no links, node_modules, nested folders or MCP manifests"
    );
    assert!(app.add_source_at(at(), &url).await.is_err(), "the same source twice");
    let shouting = sources::RepoAt { repo: "ACME/Kit".into(), ..at() };
    assert!(app.add_source_at(shouting, &url).await.is_err(), "GitHub reads owner and name in any case");
    let picked = app.repo_source("Acme/KIT").await.unwrap();
    assert_eq!(picked.id, id, "a recommendation imports from the source already there, not a second one");
    assert!(app.items().unwrap().is_empty(), "nothing is imported until picked");

    assert!(app.import_from_source(&id, &["mcp.json#search".into()]).await.is_err());
    let added = app.import_from_source(&id, &["skills/pdf".into(), ".claude/skills/review".into()]).await.unwrap();
    let (pdf, review) = (&added[0], &added[1]);
    assert_eq!(pdf.origin, Origin::Git { source: id.clone(), path: "skills/pdf".into() });
    let again = app.import_from_source(&id, &["skills/pdf".into()]).await.unwrap();
    assert_eq!((again[0].id.as_str(), again[0].name.as_str()), (pdf.id.as_str(), "pdf"), "asked for twice");
    assert_eq!(app.items().unwrap().len(), 2, "no second copy");
    assert!(app.delete_source(&id).await.unwrap_err().to_string().contains("2 项"));

    // Upstream changes pdf, drops review and adds a skill.
    skill_folder(&upstream.join("skills/pdf"), "pdf", "v2");
    std::fs::remove_dir_all(upstream.join(".claude")).unwrap();
    skill_folder(&upstream.join("skills/lint"), "lint", "v1");
    sh(&upstream, &["add", "-A"]);
    sh(&upstream, &["commit", "-q", "-m", "next"]);
    // With auto-update off, as it starts, a check only says the source moved on.
    let checked = app.check_sources().await.unwrap();
    assert_eq!(checked["sources"][0]["updateAvailable"], true, "{checked}");
    assert_eq!(checked["autoUpdated"], json!([]));

    let done = app.update_source(&id).await.unwrap();
    assert_eq!(done["updated"], json!(["pdf"]));
    assert_eq!(done["missing"], json!(["review"]));
    assert_eq!(done["source"]["updateAvailable"], false);
    assert_ne!(app.item(&pdf.id).unwrap().revision, pdf.revision);
    let view = app.library_view().unwrap();
    let gone = view["resources"].as_array().unwrap().iter().find(|i| i["id"] == review.id.as_str()).unwrap();
    assert_eq!(gone["source"]["inSource"], false);

    app.delete_item(&pdf.id).await.unwrap();
    app.delete_item(&review.id).await.unwrap();
    app.delete_source(&id).await.unwrap();
    assert!(!dir.join("data/library/sources").join(&id).exists());
    assert!(app.store_dir().read_dir().map(|d| d.count()).unwrap_or(0) == 0, "no tree is left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Auto-update is off until turned on. On, a check that finds news fetches the source and its
/// imported skills follow; one that cannot be fetched keeps the update waiting, with the error.
/// Turned back on, the updates waiting are made without another check.
#[tokio::test]
async fn sources_with_news_update_on_their_own() {
    let (app, dir) = app("auto-update");
    let upstream = dir.join("upstream");
    skill_folder(&upstream.join("skills/pdf"), "pdf", "v1");
    sh(&upstream, &["init", "-q"]);
    sh(&upstream, &["add", "-A"]);
    sh(&upstream, &["commit", "-q", "-m", "init"]);
    let at = sources::RepoAt { repo: "acme/kit".into(), git_ref: String::new(), path: String::new() };
    let src = app.add_source_at(at, &format!("file://{}", upstream.display())).await.unwrap();
    let id = src["id"].as_str().unwrap().to_string();
    let pdf = app.import_from_source(&id, &["skills/pdf".into()]).await.unwrap().remove(0);
    assert_eq!(app.library_view().unwrap()["autoUpdate"], false, "off by default");
    app.save_library_settings(&json!({ "autoUpdate": true })).unwrap();
    let commit = |dir: &Path| {
        let out =
            std::process::Command::new("git").args(["rev-parse", "HEAD"]).current_dir(dir).start_output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };

    skill_folder(&upstream.join("skills/pdf"), "pdf", "v2");
    sh(&upstream, &["commit", "-q", "-am", "v2"]);
    let checked = app.check_sources().await.unwrap();
    assert_eq!(checked["autoUpdated"], json!(["pdf"]), "{checked}");
    assert_eq!(checked["sources"][0]["updateAvailable"], false);
    assert_eq!(checked["sources"][0]["commit"], commit(&upstream).as_str());
    assert_ne!(app.item(&pdf.id).unwrap().revision, pdf.revision, "the imported skill follows");

    // A remote that answers the check but cannot be cloned: the update waits, with why.
    let mut s = app.sources().unwrap().remove(0);
    s.clone_url = format!("file://{}", dir.join("nowhere").display());
    app.put_source(&s).unwrap();
    s.latest = "f".repeat(40);
    app.put_source(&s).unwrap();
    app.update_waiting_sources().await;
    let v = app.library_view().unwrap();
    assert_eq!(v["sources"][0]["updateAvailable"], true);
    assert!(!v["sources"][0]["updateError"].as_str().unwrap().is_empty(), "{v}");
    assert_eq!(v["sources"][0]["checkError"], "", "the check went through; the update did not");

    // Off, then on again: what waits is updated right away.
    let mut s = app.sources().unwrap().remove(0);
    s.clone_url = format!("file://{}", upstream.display());
    app.put_source(&s).unwrap();
    app.save_library_settings(&json!({ "autoUpdate": false })).unwrap();
    // Meanwhile a check that goes through keeps the failed update: it still waits.
    sh(&upstream, &["commit", "-q", "--allow-empty", "-m", "v3"]);
    app.check_sources().await.unwrap();
    let mut dressed = app.library_view().unwrap()["sources"][0].clone();
    assert!(!dressed["updateError"].as_str().unwrap().is_empty(), "a check does not clear it: {dressed}");
    crate::view::dress_source(&mut dressed, janus_base::lang::Lang::Zh);
    assert!(dressed["problem"].to_string().contains("更新失败"), "{dressed}");
    assert_eq!(app.library_view().unwrap()["autoUpdate"], false);
    assert!(app.save_library_settings(&json!({ "autoUpdate": "yes" })).is_err());
    let mut changes = app.k.changes.subscribe();
    app.save_library_settings(&json!({ "autoUpdate": true })).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        while app.sources().unwrap()[0].has_news() {
            let _ = changes.recv().await;
        }
    })
    .await
    .expect("turned on, the waiting update is made");
    assert_eq!(
        (app.sources().unwrap()[0].check_error.as_str(), app.sources().unwrap()[0].update_error.as_str()),
        ("", "")
    );
    // Checking touches no source's folder: one deleted while it was being asked leaves none.
    let id = app.sources().unwrap()[0].id.clone();
    std::fs::remove_dir_all(app.k.cfg.layout.source(&id)).unwrap();
    app.check_sources().await.unwrap();
    assert!(!app.k.cfg.layout.source(&id).exists(), "the check made no folder");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An update cut off or failed halfway still waits, also once Janus is started again; the next
/// one brings the rest, and what it had brought stays as it is.
#[tokio::test]
async fn an_update_that_did_not_reach_every_skill_still_waits() {
    let (app, dir) = app("half-update");
    let upstream = dir.join("upstream");
    let names = ["a", "b", "c"];
    let write = |body: &str| names.iter().for_each(|n| skill_folder(&upstream.join(n), n, body));
    write("v1");
    sh(&upstream, &["init", "-q"]);
    sh(&upstream, &["add", "-A"]);
    sh(&upstream, &["commit", "-q", "-m", "init"]);
    let at = sources::RepoAt { repo: "acme/kit".into(), git_ref: String::new(), path: String::new() };
    let src = app.add_source_at(at, &format!("file://{}", upstream.display())).await.unwrap();
    let id = src["id"].as_str().unwrap().to_string();
    app.import_from_source(&id, &names.map(String::from)).await.unwrap();
    let revisions = |app: &Library| -> std::collections::BTreeMap<String, String> {
        app.items().unwrap().into_iter().map(|i| (i.name, i.revision)).collect()
    };
    let (first, was) = (revisions(&app), app.sources().unwrap().remove(0));

    // One of the three cannot be stored; the person had not checked before updating.
    write("v2");
    std::fs::write(upstream.join("b/big.bin"), vec![0u8; crate::skill::store::MAX_BYTES as usize + 1]).unwrap();
    sh(&upstream, &["add", "-A"]);
    sh(&upstream, &["commit", "-q", "-m", "v2"]);
    let why = app.update_source(&id).await.unwrap_err().to_string();
    assert!(why.starts_with("1 个 Skill 没能更新：b：") && why.contains("20MB"), "{why}");
    let mut shown = app.library_view().unwrap()["sources"][0].clone();
    crate::view::dress_source(&mut shown, janus_base::lang::Lang::Zh);
    assert!(shown["problem"]["detail"].as_str().is_some_and(|d| d.contains("20MB")), "why, beside the source: {shown}");
    let half = revisions(&app);
    assert!(half["a"] != first["a"] && half["b"] == first["b"] && half["c"] != first["c"], "one holds back no other");

    janus_store::testkit::detach(&app.k.db);
    let app = test_app(&dir);
    let v = app.library_view().unwrap()["sources"][0].clone();
    assert_eq!(v["updateAvailable"], true, "{v}");
    let s = app.sources().unwrap().remove(0);
    assert_eq!((&s.commit, s.fetched_at), (&was.commit, was.fetched_at), "not updated yet");

    // On its own it fails the same way, and says so; a check does not take the update for done.
    app.save_library_settings(&json!({ "autoUpdate": false })).unwrap();
    app.update_waiting_sources().await;
    app.check_sources().await.unwrap();
    let s = app.sources().unwrap().remove(0);
    assert!(s.has_news() && s.update_error.contains("b："), "{s:?}");
    assert_eq!(revisions(&app), half, "done again, nothing changes");

    std::fs::remove_file(upstream.join("b/big.bin")).unwrap();
    sh(&upstream, &["commit", "-q", "-am", "smaller"]);
    let done = app.update_source(&id).await.unwrap();
    assert_eq!(done["updated"], json!(["b"]), "only what was left");
    assert_eq!(done["source"]["updateAvailable"], false);
    let s = app.sources().unwrap().remove(0);
    assert!(s.commit != was.commit && s.update_error.is_empty(), "{s:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Items serialize with their kind beside the other fields, the way the app and run records read them.
#[test]
fn items_read_back_as_written() {
    let item = Resource {
        id: "i1".into(),
        name: "docs".into(),
        description: String::new(),
        origin: Origin::Git { source: "s1".into(), path: "mcp.json#docs".into() },
        revision: "r".into(),
        updated_at: 1,
        body: Body::Mcp { server: McpServer::Http { url: "https://d/mcp".into(), header_keys: vec![] } },
    };
    let v = serde_json::to_value(&item).unwrap();
    assert_eq!(v["kind"], "mcp");
    assert!(v.get("reach").is_none(), "every item is for every digital employee");
    assert_eq!(v["origin"], json!({ "type": "git", "source": "s1", "path": "mcp.json#docs" }));
    assert_eq!(v["server"]["transport"], "http");
    assert_eq!(serde_json::from_value::<Resource>(v).unwrap(), item);
    let skill: Resource = serde_json::from_value(json!({
        "id": "i2", "name": "pdf", "origin": { "type": "created" }, "revision": "h", "updatedAt": 0, "kind": "skill"
    }))
    .unwrap();
    assert_eq!(skill.kind(), ResourceKind::Skill);
}
