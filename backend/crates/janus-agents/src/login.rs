//! The account sign-ins under way (`Profile::account_login`): which agents have one, how each is
//! stopped, and the one thing Janus takes from what the sign-in program prints, the address of the
//! maker's own sign-in page. Starting and ending them is the session layer's (`Sessions::start_login`).

use crate::kinds::AgentKind;
use janus_base::util::now_ms;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

/// How long the person has to finish a sign-in in the browser.
pub const LOGIN_WAIT: std::time::Duration = std::time::Duration::from_secs(600);

/// The sign-ins under way, by agent. Kept in memory only: a link in it is of one sign-in and goes
/// with it.
#[derive(Default)]
pub struct Logins(Mutex<HashMap<String, Running>>);

struct Running {
    sign_in: SignIn,
    kind: AgentKind,
    link: Option<String>,
}

/// One sign-in: when it started, which tells it from a later one of the same agent, and what stops it.
#[derive(Clone)]
pub struct SignIn {
    pub started: i64,
    stop: Arc<Notify>,
}

/// What came of asking for a sign-in (`Logins::begin`).
pub enum Begun {
    Now(SignIn),
    /// The agent has one under way.
    Already,
    /// The agent named has one under way, to the account both use.
    Other(String),
}

impl SignIn {
    /// Returns once the sign-in is to stop, also when it was told to before this was asked.
    pub async fn stopped(&self) {
        self.stop.notified().await
    }
}

impl Logins {
    /// Take the place of `id`'s sign-in, unless it has one under way or, for an account agents of
    /// `kind` share (`shared`), another of them does.
    pub fn begin(&self, id: &str, kind: AgentKind, shared: bool) -> Begun {
        let mut running = self.0.lock().unwrap();
        if running.contains_key(id) {
            return Begun::Already;
        }
        if let Some((other, _)) = running.iter().find(|(_, r)| shared && r.kind == kind) {
            return Begun::Other(other.clone());
        }
        let sign_in = SignIn { started: now_ms(), stop: Arc::default() };
        running.insert(id.to_string(), Running { sign_in: sign_in.clone(), kind, link: None });
        Begun::Now(sign_in)
    }

    /// The sign-in that started at `started` is over: whether it was still `id`'s, not one stopped
    /// or replaced meanwhile.
    pub fn end(&self, id: &str, started: i64) -> bool {
        let mut running = self.0.lock().unwrap();
        let own = running.get(id).is_some_and(|r| r.sign_in.started == started);
        if own {
            running.remove(id);
        }
        own
    }

    /// Stop `id`'s sign-in, if there is one: when it started.
    pub fn stop(&self, id: &str) -> Option<i64> {
        let stopped = self.0.lock().unwrap().remove(id)?;
        stopped.sign_in.stop.notify_one();
        Some(stopped.sign_in.started)
    }

    pub fn running(&self, id: &str) -> bool {
        self.0.lock().unwrap().contains_key(id)
    }

    /// The page to sign in on, while the sign-in is under way.
    pub fn link(&self, id: &str) -> Option<String> {
        self.0.lock().unwrap().get(id)?.link.clone()
    }

    /// Keep the page the sign-in that started at `started` printed.
    pub fn found(&self, id: &str, started: i64, link: String) {
        if let Some(r) = self.0.lock().unwrap().get_mut(id).filter(|r| r.sign_in.started == started) {
            r.link = Some(link);
        }
    }
}

/// The first address in `printed` that begins as one of `pages` does, the maker's own sign-in pages
/// (`AccountLogin::pages`). Nothing else a sign-in prints is taken: other addresses, codes to type
/// in, the account's name. An address counts once something follows it, so none is cut short.
// @project-doc docs/operations/20261031-security.md#account_login
pub fn sign_in_page(printed: &str, pages: &[&str]) -> Option<String> {
    let breaks = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '\'');
    let whole = &printed[..printed.rfind(breaks)?];
    whole
        .split(breaks)
        // Colors and terminal links stand right before the address.
        .filter_map(|word| word.find("https://").map(|at| &word[at..]))
        .filter_map(|word| reqwest::Url::parse(word).ok())
        .map(String::from)
        .find(|url| pages.iter().any(|page| url.starts_with(page)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGES: &[&str] = &["https://auth.example.com/oauth/authorize?"];

    /// Only the maker's own page is taken, whatever colors or marks stand around it.
    #[test]
    fn only_the_makers_page_is_taken() {
        let page = "https://auth.example.com/oauth/authorize?client_id=a&state=b";
        for printed in [
            format!("Open {page}\n"),
            format!("see http://localhost:1455 or\n\u{1b}[4m{page}\u{1b}[0m"),
            format!("\u{1b}]8;;{page}\u{7}here\u{1b}]8;;\u{7}"),
            format!("<{page}>"),
        ] {
            assert_eq!(sign_in_page(&printed, PAGES).as_deref(), Some(page), "{printed:?}");
        }
        for printed in [
            "https://auth.example.com.evil.example/oauth/authorize?x=1 ",
            "https://auth.example.com@evil.example/oauth/authorize?x=1 ",
            "https://evil.example/?next=https://auth.example.com/oauth/authorize?x=1 ",
            "http://auth.example.com/oauth/authorize?x=1 ",
            "https://auth.example.com:8443/oauth/authorize?x=1 ",
            "https://auth.example.com/oauth/../account?x=1 ",
            "https://auth.example.com/help ",
            "Signed in as someone@example.com, code ABCD-EFGH ",
            "",
        ] {
            assert_eq!(sign_in_page(printed, PAGES), None, "{printed:?}");
        }
        assert_eq!(sign_in_page(page, PAGES), None, "it may go on in what is printed next");
        assert_eq!(sign_in_page(&format!("{page}\n"), &[]), None, "a kind whose page is of no use here");
    }

    /// One sign-in an agent at a time; one that was stopped or replaced neither ends nor names the
    /// page of the next.
    #[tokio::test]
    async fn a_sign_in_stopped_is_not_the_next_one() {
        let logins = Logins::default();
        let begin = |id: &str, kind, shared| match logins.begin(id, kind, shared) {
            Begun::Now(sign_in) => sign_in,
            Begun::Already => panic!("{id} has one"),
            Begun::Other(other) => panic!("{other} has one"),
        };
        let mut first = begin("a", AgentKind::Codex, false);
        assert!(matches!(logins.begin("a", AgentKind::Codex, false), Begun::Already));
        begin("b", AgentKind::Codex, false);
        begin("g", AgentKind::Antigravity, true);
        assert!(matches!(logins.begin("h", AgentKind::Antigravity, true), Begun::Other(id) if id == "g"));
        assert!(matches!(logins.begin("g", AgentKind::Antigravity, true), Begun::Already));
        assert_eq!(logins.stop("a"), Some(first.started));
        first.stopped().await;
        first.started -= 1;
        let second = begin("a", AgentKind::Codex, false);
        logins.found("a", first.started, "old".into());
        assert_eq!((logins.link("a"), logins.end("a", first.started)), (None, false));
        logins.found("a", second.started, "new".into());
        assert_eq!(logins.link("a").as_deref(), Some("new"));
        assert!(logins.end("a", second.started) && !logins.running("a") && logins.stop("a").is_none());
        assert_eq!(logins.link("a"), None, "the page goes with the sign-in");
    }
}
