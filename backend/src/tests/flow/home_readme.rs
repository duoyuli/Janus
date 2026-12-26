//! `README.md` of Janus home, as the service writes it from its built-in texts.

use crate::app::testkit::test_app;
use serde_json::json;

/// It names every folder there, in the language the app is used in, and nothing an installed Janus's
/// person has no use for: developer commands and variables.
#[tokio::test]
async fn it_follows_the_apps_language_and_names_every_folder() {
    let dir = janus_base::testkit::scratch::dir("home-readme-app");
    let app = test_app(&dir);
    app.k.write_home_readme();
    let read = || std::fs::read_to_string(app.k.cfg.layout.readme()).unwrap();
    let zh = read();
    app.k.save_language(&json!({ "language": "en" })).unwrap();
    let en = read();
    assert!(zh.contains("能不能删") && en.contains("Can it be deleted?"), "{zh}{en}");
    for text in [&zh, &en] {
        for name in ["data", "work", "cache", "tmp", "logs", "backups"] {
            assert!(text.contains(&format!("| `{name}` |")), "{name}: {text}");
        }
        for name in ["config.toml", "bin", "janus.pid"] {
            assert!(text.contains(&format!("`{name}`")), "{name}: {text}");
        }
        assert!(!text.contains("just ") && !text.contains("JANUS_"), "{text}");
    }
    assert!(app.k.cfg.layout.foreign().iter().all(|n| n != "README.md"));
    let _ = std::fs::remove_dir_all(&dir);
}
