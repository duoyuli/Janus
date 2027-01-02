//! GitHub's API addresses and the pages they stand for. Its notifications give only the API's; the
//! person opens the page. Only addresses whose page is certain from the address itself are read: a
//! release by its number, as its notification has it, is found on the repository's releases (its own page
//! is under its tag); a comment (its page is under what it is on) has none here.

const API: &str = "https://api.github.com/";
const API_REPOS: &str = "https://api.github.com/repos/";
const PAGES: &str = "https://github.com/";

/// Something an address names: its words in the API and on the page, and what its id looks like.
struct Kind {
    api: &'static str,
    page: &'static str,
    is: fn(&str) -> bool,
}

const KINDS: [Kind; 4] = [
    Kind { api: "pulls", page: "pull", is: is_number },
    Kind { api: "issues", page: "issues", is: is_number },
    Kind { api: "commits", page: "commit", is: is_commit },
    Kind { api: "releases/tags", page: "releases/tag", is: is_name },
];

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn is_commit(s: &str) -> bool {
    s.len() >= 7 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.+%".contains(&b))
}

/// Whether `address` is the API's: no page a person opens.
pub(super) fn is_api(address: &str) -> bool {
    address.starts_with(API)
}

/// The page the API's `address` stands for.
pub(super) fn page_of(address: &str) -> Option<String> {
    let (repo, kind, id) = parts(address.strip_prefix(API_REPOS)?)?;
    if kind == "releases" && is_number(id) {
        return Some(format!("{PAGES}{repo}/releases"));
    }
    let Kind { page, is, .. } = KINDS.iter().find(|k| k.api == kind)?;
    is(id).then(|| format!("{PAGES}{repo}/{page}/{id}"))
}

/// The API's address whose page is `page`.
pub(super) fn api_of(page: &str) -> Option<String> {
    let (repo, kind, id) = parts(page.strip_prefix(PAGES)?)?;
    let Kind { api, is, .. } = KINDS.iter().find(|k| k.page == kind)?;
    is(id).then(|| format!("{API_REPOS}{repo}/{api}/{id}"))
}

/// `owner/name/kind/id` as (`owner/name`, `kind`, `id`); a kind may be two words.
fn parts(path: &str) -> Option<(&str, &str, &str)> {
    let (owner, rest) = path.split_once('/')?;
    let (name, rest) = rest.split_once('/')?;
    let (kind, id) = rest.rsplit_once('/')?;
    (is_name(owner) && is_name(name)).then(|| (&path[..owner.len() + 1 + name.len()], kind, id))
}
