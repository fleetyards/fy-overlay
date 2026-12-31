//! Connects a Fleetyards account over OAuth (Authorization Code + PKCE, a
//! public native client; RFC 8252). The browser comes back to a one-shot
//! listener on 127.0.0.1. The refresh token is kept in the system's
//! password store (Windows Credential Manager, Secret Service on Linux); the access token only in memory.

use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// The scopes of the overlay's application on Fleetyards
/// (`Oauth::Application::OVERLAY_SCOPES`); asking for more is refused.
pub const SCOPES: &str = "public profile:read hangar:read hangar:write game:write game:wallet game:contract game:live game:enemies game:beacons game:markers fleet:read";
/// The overlay's application on Fleetyards (`Oauth::Application::OVERLAY_UID`).
const OVERLAY_CLIENT_ID: &str = "M1uN7pWvW7FYuJ8itlU5scf7vX28nPbY8EDfIyJGC7g";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
const KEYRING_SERVICE: &str = "net.fleetyards.overlay";
const KEYRING_USER: &str = "fleetyards-oauth";

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string())
}

/// OAuth endpoints. Override with `FY_OVERLAY_AUTH` (e.g. a local Fleetyards).
pub fn auth_base() -> String {
    env_or("FY_OVERLAY_AUTH", "https://fleetyards.net/oauth")
}

/// API base. Override with `FY_OVERLAY_API`.
pub fn api_base() -> String {
    env_or("FY_OVERLAY_API", "https://api.fleetyards.net/v1")
}

/// The live channel's WebSocket. Override with `FY_OVERLAY_CABLE`.
pub fn cable_url() -> String {
    env_or("FY_OVERLAY_CABLE", "wss://fleetyards.net/cable")
}

/// The site the overlay logs in to, e.g. `https://fleetyards.net`: the
/// `Origin` the live channel expects.
pub fn site() -> String {
    reqwest::Url::parse(&auth_base()).map(|u| u.origin().ascii_serialization()).unwrap_or_default()
}

/// The scopes a login asks for. `FY_OVERLAY_SCOPES` overrides them, e.g. for a
/// local Fleetyards that doesn't know all of them.
pub fn scopes() -> String {
    env_or("FY_OVERLAY_SCOPES", SCOPES)
}

/// Which login, queue, sync settings and HUD position to use; `None` is the normal one.
/// Another server always gets its own ("dev"), so testing can't touch the real
/// login or the flights waiting for it. `FY_OVERLAY_PROFILE` names one, e.g.
/// for a second player on the same computer.
pub fn profile() -> Option<String> {
    let set = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let name: String = set("FY_OVERLAY_PROFILE")
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    if !name.is_empty() {
        return Some(name);
    }
    (set("FY_OVERLAY_AUTH").is_some() || set("FY_OVERLAY_API").is_some()).then(|| "dev".to_string())
}

/// The overlay's OAuth application on Fleetyards. `FY_OVERLAY_CLIENT_ID`
/// (build or run time) points it at another application, e.g. on a local Fleetyards.
pub fn client_id() -> Option<String> {
    std::env::var("FY_OVERLAY_CLIENT_ID")
        .ok()
        .or_else(|| option_env!("FY_OVERLAY_CLIENT_ID").map(str::to_string))
        .filter(|v| !v.is_empty())
        .or_else(|| Some(OVERLAY_CLIENT_ID.to_string()))
}

/// The registered redirect is `http://127.0.0.1/callback`. Fleetyards (Doorkeeper)
/// ignores the port of a loopback IP redirect (RFC 8252, 7.3), so the listener
/// takes whatever port is free.
fn redirect_uri(port: u16) -> String {
    format!("http://127.0.0.1:{port}/callback")
}

pub fn user_agent() -> String {
    format!("fy-overlay/{}", env!("CARGO_PKG_VERSION"))
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
}

#[derive(Deserialize)]
struct OAuthError {
    error: String,
    error_description: Option<String>,
}

pub struct Tokens {
    pub access: String,
    pub expires_at: DateTime<Utc>,
    /// The scopes Fleetyards granted; an older login may lack some.
    pub scopes: Vec<String>,
}

impl Tokens {
    /// A login from an earlier version, without everything the overlay asks for now.
    pub fn outdated(&self) -> bool {
        lacks(&self.scopes, &scopes())
    }
}

fn lacks(granted: &[String], wanted: &str) -> bool {
    wanted.split_whitespace().any(|w| !granted.iter().any(|g| g == w))
}

#[derive(Debug)]
pub enum AuthError {
    /// The grant is gone (revoked, expired): the account has to be connected again.
    Revoked(String),
    Other(String),
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::Revoked(m) | AuthError::Other(m) => f.write_str(m),
        }
    }
}

fn random_b64(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::fill(&mut buf[..]);
    URL_SAFE_NO_PAD.encode(buf)
}

fn keyring() -> Result<keyring::Entry, String> {
    let user = match profile() {
        Some(p) => format!("{KEYRING_USER}-{p}"),
        None => KEYRING_USER.to_string(),
    };
    keyring::Entry::new(KEYRING_SERVICE, &user).map_err(|e| e.to_string())
}

pub fn stored_refresh_token() -> Option<String> {
    keyring().ok()?.get_password().ok()
}

fn store_refresh_token(token: &str) -> Result<(), String> {
    keyring()?.set_password(token).map_err(|e| format!("could not save the login: {e}"))
}

pub fn forget_refresh_token() {
    if let Ok(k) = keyring() {
        let _ = k.delete_credential();
    }
}

async fn token_request(form: &[(&str, &str)]) -> Result<Tokens, AuthError> {
    let res = reqwest::Client::new()
        .post(format!("{}/token", auth_base()))
        .header("User-Agent", user_agent())
        .form(form)
        .send()
        .await
        .map_err(|e| AuthError::Other(format!("Fleetyards is not reachable: {e}")))?;
    let status = res.status();
    let body = res.bytes().await.map_err(|e| AuthError::Other(e.to_string()))?;
    if !status.is_success() {
        let err = serde_json::from_slice::<OAuthError>(&body).ok();
        let msg = err
            .as_ref()
            .map(|e| e.error_description.clone().unwrap_or_else(|| e.error.clone()))
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(match err.map(|e| e.error) {
            Some(code) if code == "invalid_grant" || code == "invalid_client" => AuthError::Revoked(msg),
            _ => AuthError::Other(msg),
        });
    }
    let t: TokenResponse = serde_json::from_slice(&body).map_err(|e| AuthError::Other(format!("bad token response: {e}")))?;
    if let Some(r) = &t.refresh_token {
        store_refresh_token(r).map_err(AuthError::Other)?;
    }
    Ok(Tokens {
        access: t.access_token,
        expires_at: Utc::now() + chrono::Duration::seconds(t.expires_in.unwrap_or(3600) - 60),
        scopes: t.scope.unwrap_or_default().split_whitespace().map(str::to_string).collect(),
    })
}

/// A new access token from the stored refresh token (refresh tokens rotate).
pub async fn refresh() -> Result<Tokens, AuthError> {
    let client_id = client_id().ok_or_else(|| AuthError::Other("no OAuth client id".into()))?;
    let refresh = stored_refresh_token().ok_or_else(|| AuthError::Revoked("not connected".into()))?;
    let r = token_request(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &client_id)]).await;
    if matches!(r, Err(AuthError::Revoked(_))) {
        forget_refresh_token();
    }
    r
}

/// Revokes the grant on Fleetyards (best effort) and forgets it here.
pub async fn disconnect() {
    if let (Some(client_id), Some(token)) = (client_id(), stored_refresh_token()) {
        let _ = reqwest::Client::new()
            .post(format!("{}/revoke", auth_base()))
            .header("User-Agent", user_agent())
            .form(&[("token", token.as_str()), ("client_id", client_id.as_str())])
            .timeout(Duration::from_secs(10))
            .send()
            .await;
    }
    forget_refresh_token();
}

/// Opens the consent page in the browser and waits for it to redirect back.
pub async fn login(open_url: impl FnOnce(String) -> Result<(), String>) -> Result<Tokens, AuthError> {
    let client_id = client_id().ok_or_else(|| {
        AuthError::Other("This build has no Fleetyards OAuth client id yet (FY_OVERLAY_CLIENT_ID).".into())
    })?;
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| AuthError::Other(format!("could not open the login callback: {e}")))?;
    let port = listener.local_addr().map_err(|e| AuthError::Other(e.to_string()))?.port();
    let redirect = redirect_uri(port);

    let verifier = random_b64(32);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_b64(16);
    let mut url = reqwest::Url::parse(&format!("{}/authorize", auth_base())).map_err(|e| AuthError::Other(e.to_string()))?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &client_id)
        .append_pair("redirect_uri", &redirect)
        .append_pair("scope", &scopes())
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    open_url(url.to_string()).map_err(AuthError::Other)?;

    let code = tokio::time::timeout(LOGIN_TIMEOUT, wait_for_code(listener, &state))
        .await
        .map_err(|_| AuthError::Other("the login timed out".into()))??;

    token_request(&[
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &redirect),
        ("client_id", &client_id),
        ("code_verifier", &verifier),
    ])
    .await
}

async fn wait_for_code(listener: TcpListener, state: &str) -> Result<String, AuthError> {
    loop {
        let (mut sock, _) = listener.accept().await.map_err(|e| AuthError::Other(e.to_string()))?;
        let mut buf = vec![0u8; 8192];
        let n = sock.read(&mut buf).await.unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
        let Ok(url) = reqwest::Url::parse(&format!("http://127.0.0.1{path}")) else { continue };
        if url.path() != "/callback" {
            let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            continue;
        }
        let q = |k: &str| url.query_pairs().find(|(key, _)| key == k).map(|(_, v)| v.into_owned());
        let result = if q("state").as_deref() != Some(state) {
            Err("The login answer did not match this request. Please try again.".to_string())
        } else if let Some(err) = q("error") {
            Err(q("error_description").unwrap_or(err))
        } else {
            q("code").ok_or_else(|| "Fleetyards sent no authorization code.".to_string())
        };
        let (title, text) = match &result {
            Ok(_) => ("Connected", "The overlay is now connected to your Fleetyards account. You can close this tab."),
            Err(e) => ("Not connected", e.as_str()),
        };
        let html = format!(
            "<!doctype html><meta charset=utf-8><title>Fleetyards Overlay</title>\
             <body style=\"font-family:system-ui;background:#0e1013;color:#e6e6e6;display:grid;place-items:center;height:90vh\">\
             <div><h1>{title}</h1><p>{}</p></div>",
            text.replace('<', "&lt;")
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
            html.len()
        );
        let _ = sock.write_all(resp.as_bytes()).await;
        return result.map_err(AuthError::Other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_logins_lack_the_new_scopes() {
        let granted = |s: &str| s.split(' ').map(str::to_string).collect::<Vec<_>>();
        assert!(!lacks(&granted(SCOPES), SCOPES));
        // What 0.1.0 asked for.
        let old = "public profile:read hangar:read game:write game:wallet game:contract";
        assert!(lacks(&granted(old), SCOPES));
        assert!(!lacks(&granted(SCOPES), old));
    }
}
