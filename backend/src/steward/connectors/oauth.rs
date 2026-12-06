//! Signing a connector in with OAuth, on rmcp's `auth`: discovering the server's authorization
//! server, registering a client when the person brought none (DCR), PKCE, exchanging the code and
//! refreshing the token. Janus keeps the client and the tokens in the source's sign-in file
//! (`Store`); rmcp keeps no secret of its own (`StoredCredentials` has no client secret, so Janus
//! registers the client itself and keeps it).
//!
//! The browser comes back to `GET /oauth/steward/callback` on the loopback listener; the `state`
//! it carries is Janus's own, taken once (`flow`).
// @project-doc docs/operations/20261031-security.md#steward_connectors

use super::{Connector, Preset, Secrets, is_loopback};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use anyhow::{Context, Result};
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
#[derive(Clone)]
pub(super) struct Store {
    pub secrets: Arc<Mutex<Secrets>>,
    pub file: Option<PathBuf>,
}

type Boxed<'a, T> = Pin<Box<dyn Future<Output = Result<T, AuthError>> + Send + 'a>>;

impl Store {
    fn write(&self) -> Result<(), AuthError> {
        let Some(file) = &self.file else { return Ok(()) };
        let bytes = serde_json::to_vec(&*self.secrets.lock().unwrap())
            .map_err(|e| AuthError::CredentialStoreError(e.to_string()))?;
        crate::util::write_private(file, &bytes).map_err(|e| AuthError::CredentialStoreError(format!("{e:#}")))
    }
}

// rmcp declares the trait with `async_trait`; its methods are written out as that expands them.
impl CredentialStore for Store {
    fn load<'a: 'b, 'b>(&'a self) -> Boxed<'b, Option<StoredCredentials>> {
        Box::pin(async move { Ok(self.secrets.lock().unwrap().credentials.clone()) })
    }

    fn save<'a: 'b, 'b>(&'a self, credentials: StoredCredentials) -> Boxed<'b, ()> {
        Box::pin(async move {
            self.secrets.lock().unwrap().credentials = Some(credentials);
            self.write()
        })
    }

    fn clear<'a: 'b, 'b>(&'a self) -> Boxed<'b, ()> {
        Box::pin(async move {
            self.secrets.lock().unwrap().credentials = None;
            self.write()
        })
    }
}

/// Google's endpoints, for when Gmail's server does not name its authorization server.
fn google_metadata() -> Result<AuthorizationMetadata> {
    Ok(serde_json::from_value(serde_json::json!({
        "authorization_endpoint": "https://accounts.google.com/o/oauth2/v2/auth",
        "token_endpoint": "https://oauth2.googleapis.com/token",
        "issuer": "https://accounts.google.com",
        "code_challenge_methods_supported": ["S256"],
    }))?)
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
    let metadata = match found {
        Some(r) => r.metadata,
        None if c.preset == Preset::Gmail => google_metadata()?,
        None => anyhow::bail!("这个服务器没有说明怎样登录（找不到 OAuth 的授权服务器）"),
    };
    m.set_metadata(metadata);
    Ok(m)
}

/// Whether `c`'s server signs in with OAuth: it names an authorization server.
pub(super) async fn offers_oauth(c: &Connector, challenge: Option<&str>) -> bool {
    let store = Store { secrets: Arc::default(), file: None };
    manager(c, challenge, store).await.is_ok()
}

/// Begin signing in: register a client when there is none (kept in `secrets`), and the page the
/// person's browser opens, with the `state` that brings it back. The manager waits for the code.
pub(super) async fn begin(
    c: &Connector,
    challenge: Option<&str>,
    store: Store,
    redirect: &str,
) -> Result<(AuthorizationManager, String, String)> {
    let mut m = manager(c, challenge, store.clone()).await?;
    let scopes = c.preset.scopes();
    let (id, secret) = {
        let s = store.secrets.lock().unwrap();
        (s.client_id.clone(), s.client_secret.clone())
    };
    let (id, secret) = if id.is_empty() {
        let registered = m.register_client("Janus", redirect, scopes).await.context("向服务器注册 Janus 失败")?;
        let secret = registered.client_secret.clone().unwrap_or_default();
        let mut s = store.secrets.lock().unwrap();
        s.client_id = registered.client_id.clone();
        s.client_secret = secret.clone();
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
    let mut url = reqwest::Url::parse(&session.auth_url)?;
    let state =
        url.query_pairs().find(|(k, _)| k == "state").map(|(_, v)| v.into_owned()).context("登录页没有 state")?;
    if c.preset == Preset::Gmail {
        // Google gives a refresh token only when asked for one this way.
        url.query_pairs_mut().append_pair("access_type", "offline").append_pair("prompt", "consent");
    }
    Ok((session.auth_manager, url.to_string(), state))
}

/// The email address the person signed in with, from the ID token Google gave (`openid email`).
pub(super) fn email(credentials: &Option<StoredCredentials>) -> Option<String> {
    use base64::Engine;
    let token = serde_json::to_value(credentials.as_ref()?.token_response.as_ref()?).ok()?;
    let payload = token["id_token"].as_str()?.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    let claims: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    claims["email"].as_str().map(str::to_string)
}

impl App {
    /// A fresh access token for OAuth source `id`, refreshed when it is about to expire; its
    /// manager is kept, and made again once the sign-in changed.
    pub(super) async fn access_token(&self, id: &str, c: &Connector, secrets: &Secrets) -> Result<String> {
        let kept = self.steward.connectors.auth.lock().unwrap().get(id).cloned();
        let m = match kept {
            Some(m) => m,
            None => {
                let file = self.cfg.layout.steward_source_secrets(id);
                let store = Store { secrets: Arc::new(Mutex::new(secrets.clone())), file: Some(file) };
                let mut m = manager(c, None, store).await?;
                if !m.initialize_from_store().await? {
                    return Err(AuthError::AuthorizationRequired.into());
                }
                let mut client = OAuthClientConfig::new(&secrets.client_id, self.oauth_redirect());
                if !secrets.client_secret.is_empty() {
                    client = client.with_client_secret(&secrets.client_secret);
                }
                m.configure_client(client)?;
                let m = Arc::new(m);
                self.steward.connectors.auth.lock().unwrap().insert(id.to_string(), m.clone());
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
    #[test]
    fn the_email_comes_from_googles_id_token() {
        use base64::Engine;
        let claims = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"email":"me@example.com"}"#);
        let token = serde_json::json!({
            "access_token": "a", "token_type": "bearer", "id_token": format!("h.{claims}.s")
        });
        let stored = rmcp::transport::auth::StoredCredentials::new(
            "c".into(),
            Some(serde_json::from_value(token).unwrap()),
            vec![],
            None,
        );
        assert_eq!(super::email(&Some(stored)).as_deref(), Some("me@example.com"));
        assert_eq!(super::email(&None), None);
    }
}
