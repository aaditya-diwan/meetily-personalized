//! Google OAuth 2.0 for desktop apps with a loopback redirect and PKCE (Meeting Copilot
//! Phase 6). Pure: building the sign-in URL and token requests, reading the redirect and the
//! token responses. Network and Credential Manager access are in `service.rs`.
//!
//! Checked against developers.google.com/identity/protocols/oauth2/native-app (2026-12-03).

use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
pub const SCOPE: &str = "https://www.googleapis.com/auth/calendar.readonly";

/// URL-safe base64 without padding (RFC 4648 §5), as PKCE requires.
pub fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        // 3 bytes give 4 characters; a shorter last chunk gives one more than its length.
        for i in 0..=chunk.len() {
            out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// PKCE S256 challenge for `verifier` (RFC 7636 §4.2).
pub fn pkce_challenge(verifier: &str) -> String {
    base64url(&Sha256::digest(verifier.as_bytes()))
}

/// A PKCE verifier (64 characters) or `state` value (32 characters) from two random v4 UUIDs.
pub fn random_token(long: bool) -> String {
    // v4 UUIDs come from the OS's secure random source. Hex digits are valid PKCE characters.
    let first = uuid::Uuid::new_v4().simple().to_string();
    if long {
        first + &uuid::Uuid::new_v4().simple().to_string()
    } else {
        first
    }
}

/// The Google sign-in page for this request.
pub fn auth_url(client_id: &str, redirect_uri: &str, challenge: &str, state: &str) -> String {
    let mut url = url::Url::parse(AUTH_URL).expect("valid constant URL");
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state);
    url.to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallbackError {
    /// A request that isn't the sign-in redirect (for example `/favicon.ico`).
    NotCallback,
    /// The user pressed Cancel on Google's page.
    Denied,
    /// Google returned another error code.
    Failed(String),
    /// `state` doesn't match: not our request.
    StateMismatch,
}

/// Read the authorization code from the redirect's request target (`/?state=…&code=…`).
pub fn parse_callback(target: &str, expected_state: &str) -> Result<String, CallbackError> {
    let Ok(url) = url::Url::parse(&format!("http://127.0.0.1{target}")) else {
        return Err(CallbackError::NotCallback);
    };
    if url.path() != "/" {
        return Err(CallbackError::NotCallback);
    }
    let get = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };
    let (code, error) = (get("code"), get("error"));
    if code.is_none() && error.is_none() {
        return Err(CallbackError::NotCallback);
    }
    if get("state").as_deref() != Some(expected_state) {
        return Err(CallbackError::StateMismatch);
    }
    match (code, error) {
        (_, Some(error)) if error == "access_denied" => Err(CallbackError::Denied),
        (_, Some(error)) => Err(CallbackError::Failed(error)),
        (Some(code), None) => Ok(code),
        (None, None) => Err(CallbackError::NotCallback),
    }
}

/// The request target (`/?code=…`) from the first line of an HTTP request to the loopback port.
pub fn request_target(request_head: &str) -> Option<&str> {
    let line = request_head.lines().next()?;
    let mut parts = line.split(' ');
    match (parts.next(), parts.next()) {
        (Some("GET"), Some(target)) if target.starts_with('/') => Some(target),
        _ => None,
    }
}

/// Form fields to exchange the code for tokens. The secret is sent only when configured.
pub fn code_exchange_form(
    client_id: &str,
    client_secret: Option<&str>,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Vec<(&'static str, String)> {
    let mut form = vec![
        ("client_id", client_id.to_string()),
        ("code", code.to_string()),
        ("code_verifier", verifier.to_string()),
        ("grant_type", "authorization_code".to_string()),
        ("redirect_uri", redirect_uri.to_string()),
    ];
    if let Some(secret) = client_secret.filter(|s| !s.is_empty()) {
        form.push(("client_secret", secret.to_string()));
    }
    form
}

/// Form fields to get a new access token.
pub fn refresh_form(
    client_id: &str,
    client_secret: Option<&str>,
    refresh_token: &str,
) -> Vec<(&'static str, String)> {
    let mut form = vec![
        ("client_id", client_id.to_string()),
        ("grant_type", "refresh_token".to_string()),
        ("refresh_token", refresh_token.to_string()),
    ];
    if let Some(secret) = client_secret.filter(|s| !s.is_empty()) {
        form.push(("client_secret", secret.to_string()));
    }
    form
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    #[serde(default)]
    pub expires_in: u64,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenError {
    /// `invalid_grant`: the refresh token was revoked or expired. The user must reconnect.
    Revoked,
    /// The calendar scope wasn't granted (the user unticked it).
    ScopeNotGranted,
    /// Another OAuth error, by code (`invalid_client`, …).
    Rejected(String),
    /// Not a token response at all.
    Malformed,
}

/// Read a token endpoint response.
pub fn parse_token_response(status: u16, body: &str) -> Result<Tokens, TokenError> {
    #[derive(Deserialize)]
    struct OAuthError {
        error: String,
    }
    if (200..300).contains(&status) {
        let tokens: Tokens = serde_json::from_str(body).map_err(|_| TokenError::Malformed)?;
        // Refresh responses may leave `scope` out; when present it must include ours.
        if !tokens.scope.is_empty() && !tokens.scope.split(' ').any(|s| s == SCOPE) {
            return Err(TokenError::ScopeNotGranted);
        }
        return Ok(tokens);
    }
    match serde_json::from_str::<OAuthError>(body) {
        Ok(error) if error.error == "invalid_grant" => Err(TokenError::Revoked),
        Ok(error) => Err(TokenError::Rejected(error.error)),
        Err(_) => Err(TokenError::Malformed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_the_rfc_7636_example() {
        // RFC 7636 Appendix B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(base64url(b""), "");
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
    }

    #[test]
    fn random_tokens_are_valid_pkce_verifiers_and_differ() {
        let verifier = random_token(true);
        assert_eq!(verifier.len(), 64);
        assert!(verifier.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(random_token(false).len(), 32);
        assert_ne!(random_token(true), random_token(true));
    }

    #[test]
    fn the_sign_in_url_asks_for_read_only_calendar_access_with_pkce() {
        let url = url::Url::parse(&auth_url(
            "client 1.apps.googleusercontent.com",
            "http://127.0.0.1:53682",
            "challenge-x",
            "state-y",
        ))
        .unwrap();
        assert_eq!(url.as_str().split('?').next(), Some(AUTH_URL));
        let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        let get = |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(
            get("client_id"),
            Some("client 1.apps.googleusercontent.com")
        );
        assert_eq!(get("redirect_uri"), Some("http://127.0.0.1:53682"));
        assert_eq!(get("response_type"), Some("code"));
        assert_eq!(get("scope"), Some(SCOPE));
        assert_eq!(get("code_challenge"), Some("challenge-x"));
        assert_eq!(get("code_challenge_method"), Some("S256"));
        assert_eq!(get("state"), Some("state-y"));
    }

    #[test]
    fn the_redirect_gives_the_code_only_for_our_request() {
        assert_eq!(
            parse_callback("/?state=abc&code=4%2F0Ab-x&scope=x", "abc"),
            Ok("4/0Ab-x".to_string())
        );
        assert_eq!(
            parse_callback("/?error=access_denied&state=abc", "abc"),
            Err(CallbackError::Denied)
        );
        assert_eq!(
            parse_callback("/?error=admin_policy_enforced&state=abc", "abc"),
            Err(CallbackError::Failed("admin_policy_enforced".to_string()))
        );
        assert_eq!(
            parse_callback("/?state=other&code=x", "abc"),
            Err(CallbackError::StateMismatch)
        );
        assert_eq!(
            parse_callback("/favicon.ico", "abc"),
            Err(CallbackError::NotCallback)
        );
        assert_eq!(
            parse_callback("/?state=abc", "abc"),
            Err(CallbackError::NotCallback)
        );
    }

    #[test]
    fn the_loopback_request_line_gives_the_target() {
        assert_eq!(
            request_target(
                "GET /?state=a&code=b HTTP/1.1
Host: 127.0.0.1:5000

"
            ),
            Some("/?state=a&code=b")
        );
        assert_eq!(
            request_target(
                "GET /favicon.ico HTTP/1.1
"
            ),
            Some("/favicon.ico")
        );
        assert_eq!(
            request_target(
                "POST / HTTP/1.1
"
            ),
            None
        );
        assert_eq!(request_target(""), None);
        assert_eq!(request_target("GET"), None);
    }

    #[test]
    fn token_requests_carry_the_right_fields() {
        let form = code_exchange_form("id", None, "code-1", "verifier-1", "http://127.0.0.1:1");
        assert_eq!(
            form,
            vec![
                ("client_id", "id".to_string()),
                ("code", "code-1".to_string()),
                ("code_verifier", "verifier-1".to_string()),
                ("grant_type", "authorization_code".to_string()),
                ("redirect_uri", "http://127.0.0.1:1".to_string()),
            ]
        );
        let refresh = refresh_form("id", Some("secret"), "refresh-1");
        assert_eq!(
            refresh,
            vec![
                ("client_id", "id".to_string()),
                ("grant_type", "refresh_token".to_string()),
                ("refresh_token", "refresh-1".to_string()),
                ("client_secret", "secret".to_string()),
            ]
        );
        assert!(code_exchange_form("id", Some("s"), "c", "v", "r")
            .contains(&("client_secret", "s".to_string())));
    }

    #[test]
    fn token_responses_are_read_and_failures_classified() {
        let ok = r#"{"access_token":"ya29.x","expires_in":3599,"refresh_token":"1//r","scope":"https://www.googleapis.com/auth/calendar.readonly","token_type":"Bearer"}"#;
        assert_eq!(
            parse_token_response(200, ok),
            Ok(Tokens {
                access_token: "ya29.x".to_string(),
                expires_in: 3599,
                refresh_token: Some("1//r".to_string()),
                scope: SCOPE.to_string(),
            })
        );
        // Refresh responses have no refresh_token and may omit scope.
        let refreshed = parse_token_response(200, r#"{"access_token":"a","expires_in":10}"#);
        assert_eq!(refreshed.map(|t| t.refresh_token), Ok(None));
        assert_eq!(
            parse_token_response(
                200,
                r#"{"access_token":"a","expires_in":10,"scope":"openid email"}"#
            ),
            Err(TokenError::ScopeNotGranted)
        );
        assert_eq!(
            parse_token_response(
                400,
                r#"{"error":"invalid_grant","error_description":"Token has been expired or revoked."}"#
            ),
            Err(TokenError::Revoked)
        );
        // The status isn't documented for invalid_grant, so the code alone decides.
        assert_eq!(
            parse_token_response(401, r#"{"error":"invalid_grant"}"#),
            Err(TokenError::Revoked)
        );
        assert_eq!(
            parse_token_response(401, r#"{"error":"invalid_client"}"#),
            Err(TokenError::Rejected("invalid_client".to_string()))
        );
        assert_eq!(
            parse_token_response(502, "<html>Bad gateway</html>"),
            Err(TokenError::Malformed)
        );
    }
}
