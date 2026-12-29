//! Signing a connector in with OAuth, on rmcp's `auth`: discovering the server's authorization
//! server, PKCE, exchanging the code and refreshing the token. GitHub signs in with Janus's own
//! OAuth app (`client`); any other server with a client Janus registers there (DCR). Janus keeps
//! that client and the tokens in the source's sign-in file (`Store`); rmcp keeps no secret of its
//! own (`StoredCredentials` has no client secret, so Janus registers the client itself and keeps
//! it).
//!
//! The browser comes back to `GET /oauth/steward/callback` on the loopback listener; the `state`
//! it carries is Janus's own, taken once (`flow`).

use super::{Connector, Preset, Secrets, is_loopback};
use crate::Steward;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::tr;
use rmcp::transport::auth::{
    AuthError, AuthorizationManager, AuthorizationMetadata, AuthorizationMetadataSource, AuthorizationRequest,
    AuthorizationSession, CredentialStore, OAuthClientConfig, StoredCredentials,
};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Where rmcp keeps a connector's tokens: in the sign-in being set up, and in its file once the
/// source has one.
// @project-doc docs/operations/20261206-security_steward.md#steward_connectors
#[derive(Clone)]
pub(super) struct Store {
    pub secrets: Arc<Mutex<Secrets>>,
    pub file: Option<PathBuf>,
}

type Boxed<'a, T> = Pin<Box<dyn Future<Output = Result<T, AuthError>> + Send + 'a>>;

impl Store {
    fn write(&self) -> Result<(), AuthError> {
        let Some(file) = &self.file else { return Ok(()) };
        let bytes =
            self.secrets.lock().unwrap().to_vec().map_err(|e| AuthError::CredentialStoreError(e.to_string()))?;
        janus_base::util::write_private(file, &bytes).map_err(|e| AuthError::CredentialStoreError(format!("{e:#}")))
    }
}

// rmcp declares the trait with `async_trait`; its methods are written out as that expands them.
impl CredentialStore for Store {
    fn load<'a: 'b, 'b>(&'a self) -> Boxed<'b, Option<StoredCredentials>> {
        Box::pin(async move { Ok(self.secrets.lock().unwrap().oauth().and_then(|o| o.credentials.clone())) })
    }

    fn save<'a: 'b, 'b>(&'a self, credentials: StoredCredentials) -> Boxed<'b, ()> {
        Box::pin(async move {
            self.secrets.lock().unwrap().oauth_mut().credentials = Some(credentials);
            self.write()
        })
    }

    fn clear<'a: 'b, 'b>(&'a self) -> Boxed<'b, ()> {
        Box::pin(async move {
            self.secrets.lock().unwrap().oauth_mut().credentials = None;
            self.write()
        })
    }
}

/// Janus's OAuth app on GitHub, which the GitHub preset signs in with. Its secret is given to the
/// release build and never written in the repository (`StewardConfig::github_secret`). An app on the
/// person's Mac keeps no secret truly secret (RFC 8252 §8.5): PKCE and the loopback redirect are what
/// protect the code.
const GITHUB_CLIENT_ID: &str = "Ov23liBI986NLPyKNDmL";

/// GitHub's endpoints, for when its server does not name its authorization server.
fn github_metadata() -> Result<AuthorizationMetadata> {
    Ok(serde_json::from_value(serde_json::json!({
        "authorization_endpoint": "https://github.com/login/oauth/authorize",
        "token_endpoint": "https://github.com/login/oauth/access_token",
        "issuer": "https://github.com/login/oauth",
        "code_challenge_methods_supported": ["S256"],
    }))?)
}

/// The OAuth client `c` signs in with: Janus's own for GitHub (its secret only in a release
/// build, `github_secret`; a stand-in server on this Mac takes none), else the one registered for it.
fn client(c: &Connector, secrets: &Secrets, github_secret: &str, l: Lang) -> Result<(String, String)> {
    if c.preset != Preset::Github {
        let o = secrets.oauth().cloned().unwrap_or_default();
        return Ok((o.client_id, o.client_secret));
    }
    let on_this_mac = reqwest::Url::parse(&c.url).is_ok_and(|u| is_loopback(&u));
    if github_secret.is_empty() && !on_this_mac {
        anyhow::bail!(tr!(
            l,
            "这个版本的 Janus 还不能登录 GitHub，其他来源照常能连",
            "This version of Janus can't sign in to GitHub yet; the other sources still connect"
        ));
    }
    Ok((GITHUB_CLIENT_ID.into(), github_secret.into()))
}

/// A manager for `c`'s server keeping its tokens in `store`, its authorization server found
/// (from the server's `WWW-Authenticate` when it gave one). A server on this Mac may name a
/// private address; one elsewhere may not.
pub(super) async fn manager(c: &Connector, challenge: Option<&str>, store: Store) -> Result<AuthorizationManager> {
    let url = reqwest::Url::parse(&c.url)?;
    let mut m = if is_loopback(&url) {
        AuthorizationManager::new_allowing_private_addresses(url).await?
    } else {
        AuthorizationManager::new(url).await?
    };
    m.set_credential_store(store);
    // Endpoints rmcp only guessed from the address are no sign it signs in with OAuth.
    let found = m
        .resolve_metadata_from_challenge(challenge)
        .await
        .ok()
        .filter(|r| r.source != AuthorizationMetadataSource::LegacyEndpointFallback);
    let mut metadata = match found {
        Some(r) => r.metadata,
        None if c.preset == Preset::Github => github_metadata()?,
        None => anyhow::bail!("这个服务器没有说明怎样登录（找不到 OAuth 的授权服务器）"),
    };
    if c.preset == Preset::Github {
        // GitHub takes the client's secret in the request's body, as its documentation says.
        metadata
            .additional_fields
            .insert("token_endpoint_auth_methods_supported".into(), serde_json::json!(["client_secret_post"]));
    }
    m.set_metadata(metadata);
    Ok(m)
}

/// Whether `c`'s server signs in with OAuth: it names an authorization server.
pub(super) async fn offers_oauth(c: &Connector, challenge: Option<&str>) -> bool {
    let store = Store { secrets: Arc::default(), file: None };
    manager(c, challenge, store).await.is_ok()
}

/// Begin signing in: register a client when `c` has none of its own and none is kept in
/// `secrets`, and the page the person's browser opens, with the `state` that brings it back. The
/// manager waits for the code.
pub(super) async fn begin(
    c: &Connector,
    challenge: Option<&str>,
    store: Store,
    redirect: &str,
    github_secret: &str,
    l: Lang,
) -> Result<(AuthorizationManager, String, String)> {
    let mut m = manager(c, challenge, store.clone()).await?;
    let scopes = c.preset.scopes();
    let (id, secret) = client(c, &store.secrets.lock().unwrap(), github_secret, l)?;
    let (id, secret) = if id.is_empty() {
        let registered = m.register_client("Janus", redirect, scopes).await.context("向服务器注册 Janus 失败")?;
        let secret = registered.client_secret.clone().unwrap_or_default();
        let mut s = store.secrets.lock().unwrap();
        let o = s.oauth_mut();
        o.client_id = registered.client_id.clone();
        o.client_secret = secret.clone();
        (registered.client_id, secret)
    } else {
        (id, secret)
    };
    let mut request = AuthorizationRequest::new(redirect).with_client_name("Janus").with_preregistered_client(id);
    if !secret.is_empty() {
        request = request.with_client_secret(secret);
    }
    if !scopes.is_empty() {
        request = request.with_scopes(scopes.iter().copied());
    }
    let session = AuthorizationSession::new(m, request).await.map_err(|(_, e)| e).context("打不开登录页")?;
    let url = reqwest::Url::parse(&session.auth_url)?;
    let state =
        url.query_pairs().find(|(k, _)| k == "state").map(|(_, v)| v.into_owned()).context("登录页没有 state")?;
    Ok((session.auth_manager, url.to_string(), state))
}

impl Steward {
    /// A fresh access token for OAuth source `id`, refreshed when it is about to expire; its
    /// manager is kept, and made again once the sign-in changed.
    pub(super) async fn access_token(&self, id: &str, c: &Connector, secrets: &Secrets) -> Result<String> {
        let kept = self.state.connectors.auth.lock().unwrap().get(id).cloned();
        let m = match kept {
            Some(m) => m,
            None => {
                let file = self.k.cfg.layout.steward_source_secrets(id);
                let store = Store { secrets: Arc::new(Mutex::new(secrets.clone())), file: Some(file) };
                let mut m = manager(c, None, store).await?;
                if !m.initialize_from_store().await? {
                    return Err(AuthError::AuthorizationRequired.into());
                }
                let (client_id, client_secret) = client(c, secrets, self.cfg.github_secret, self.k.language())?;
                let mut config = OAuthClientConfig::new(&client_id, self.oauth_redirect());
                if !client_secret.is_empty() {
                    config = config.with_client_secret(&client_secret);
                }
                m.configure_client(config)?;
                let m = Arc::new(m);
                self.state.connectors.auth.lock().unwrap().insert(id.to_string(), m.clone());
                m
            }
        };
        Ok(m.get_access_token().await?)
    }
}

/// The page the browser shows once it is back: only whether it went, never whose account.
pub(crate) fn callback_page(ok: bool, l: Lang) -> String {
    let (title, line) = if ok {
        (
            tr!(l, "登录好了", "Signed in"),
            tr!(l, "可以关掉这一页，回到 Janus。", "You can close this page and go back to Janus."),
        )
    } else {
        (
            tr!(l, "没有登录成功", "Not signed in"),
            tr!(
                l,
                "这个登录链接已经用过或过期了。回到 Janus 再试一次。",
                "This sign-in link was used or has expired. Go back to Janus and try again."
            ),
        )
    };
    format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Janus</title>\
         <body style=\"font:15px -apple-system,sans-serif;margin:15vh auto;max-width:28em;padding:0 1em\">\
         <h2>{title}</h2><p>{line}</p></body>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A release packed without the secret says so in words for a person, who has no variable to set.
    #[test]
    fn a_janus_without_githubs_secret_says_it_cannot_sign_in() {
        let mut c = Connector::sample(Preset::Github);
        c.url = "https://api.githubcopilot.com/mcp/".into();
        for l in [Lang::Zh, Lang::En] {
            let why = client(&c, &Secrets::default(), "", l).unwrap_err().to_string();
            assert!(why.contains("GitHub") && !why.contains("JANUS_") && !why.contains("SECRET"), "{why}");
            assert_eq!(client(&c, &Secrets::default(), "given", l).unwrap(), (GITHUB_CLIENT_ID.into(), "given".into()));
        }
    }
}
