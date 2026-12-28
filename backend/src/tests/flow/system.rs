//! What the system Janus runs on has for it, as the clients are told.

use super::*;

/// `/api/meta` names the system and what is there; what is not is `false`, and the steward's page has
/// no part for it either.
#[tokio::test]
async fn the_clients_are_told_what_the_system_has() {
    let ask = async |name: &str, there: bool| {
        let app = served_app(&janus_base::testkit::scratch::dir(name), |c| {
            let f = &mut c.shared.features;
            (f.apple_apps, f.computer_use, f.keychain, f.other_devices, f.trash) = (there, there, there, there, there);
        });
        let read = async |path: &str| -> Value {
            let (status, body) = get(&app, path).await;
            assert_eq!(status, 200, "{path}: {body}");
            serde_json::from_str(&body).unwrap()
        };
        (read("/api/meta").await["system"].clone(), read("/api/steward?lang=zh").await.to_string())
    };
    let (system, steward) = ask("system-has-all", true).await;
    assert_eq!(system["os"], if cfg!(windows) { "windows" } else { "macos" });
    let all = json!({ "appleApps": true, "computerUse": true, "keychain": true, "otherDevices": true, "trash": true });
    assert_eq!(system["features"], all);
    assert!(steward.contains("Apple 应用"));
    let (system, steward) = ask("system-has-none", false).await;
    let none =
        json!({ "appleApps": false, "computerUse": false, "keychain": false, "otherDevices": false, "trash": false });
    assert_eq!(system["features"], none);
    assert!(!steward.contains("Apple 应用") && !steward.contains("系统通知"));
}
