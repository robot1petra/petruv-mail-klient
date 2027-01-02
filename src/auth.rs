//! Interactive and silent Microsoft Graph authorization. Call on a worker thread.
//! Only the browser sees sign-in UI. No token, code, redirect URL or provider error is logged.
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use oauth2::basic::{BasicClient, BasicTokenResponse, BasicTokenType};
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, CsrfToken, HttpClientError, PkceCodeChallenge,
    RedirectUrl, RequestTokenError, Scope, SyncHttpClient, TokenResponse, TokenUrl,
};
use url::{Url, form_urlencoded};
use zeroize::Zeroizing;

const AUTHORIZE: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const TOKEN: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const SCOPES: [&str; 3] = ["User.Read", "Mail.Read", "Calendars.Read"];
const DELIVERY: &str = "User.Read Mail.Read Mail.Send Calendars.ReadWrite";
#[cfg(any(windows, test))]
const DRAFTS: &str = "User.Read Mail.ReadWrite";
const PERSISTENT: &str = "User.Read Mail.Read Calendars.Read offline_access";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(180);
const SOCKET_TIMEOUT: Duration = Duration::from_secs(2);
const HEADER_LIMIT: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthError {
    InvalidClientId,
    Browser,
    Cancelled,
    AdminApproval,
    DeviceCompliance,
    OrganizationPolicy,
    Reauthenticate,
    Timeout,
    Network,
    Rejected,
    Exchange,
    DeliveryPermissions,
    DeliveryScope,
    Local,
}

/// A nonzero GUID in the canonical 8-4-4-4-12 form. Format alone does not establish trust.
pub fn valid_client_id(id: &str) -> bool {
    id.len() == 36
        && id != "00000000-0000-0000-0000-000000000000"
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

pub struct Grant {
    pub access: Zeroizing<String>,
    pub refresh: Option<Zeroizing<String>>,
}

fn transport() -> Result<reqwest::blocking::Client, AuthError> {
    reqwest::blocking::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|_| AuthError::Local)
}

pub fn sign_in(client_id: &str, remember: bool) -> Result<Grant, AuthError> {
    if !valid_client_id(client_id) {
        return Err(AuthError::InvalidClientId);
    }
    let http = transport()?;
    // The shellexecute-on-windows feature uses ShellExecuteExW, without a command shell.
    run_flow(
        client_id,
        Flow::Read(remember),
        |url| open::that_detached(url.as_str()).map_err(|_| AuthError::Browser),
        &http,
    )
}

#[cfg(windows)]
pub(crate) fn renew(saved: &str) -> Result<Grant, AuthError> {
    exchange(saved, &transport()?)
}

#[cfg(any(windows, test))]
fn exchange(
    saved: &str,
    http: &impl SyncHttpClient<Error = HttpClientError<reqwest::Error>>,
) -> Result<Grant, AuthError> {
    let client = BasicClient::new(ClientId::new(crate::connection::CLIENT_ID.to_owned()))
        .set_token_uri(TokenUrl::new(TOKEN.into()).map_err(|_| AuthError::Local)?);
    let response = client
        .exchange_refresh_token(&oauth2::RefreshToken::new(saved.to_owned()))
        .add_scopes(SCOPES.map(|s| Scope::new(s.to_owned())))
        .request(http)
        .map_err(|err| match err {
            RequestTokenError::Request(_) => AuthError::Network,
            _ => AuthError::Rejected,
        })?;
    read_only_token(response, true)
}

pub(crate) fn delivery_sign_in() -> Result<Grant, AuthError> {
    run_flow(
        crate::connection::CLIENT_ID,
        Flow::Delivery,
        |url| open::that_detached(url.as_str()).map_err(|_| AuthError::Browser),
        &transport()?,
    )
}

#[cfg(windows)]
pub(crate) fn mail_write_sign_in() -> Result<Grant, AuthError> {
    run_flow(
        crate::connection::CLIENT_ID,
        Flow::Drafts,
        |url| open::that_detached(url.as_str()).map_err(|_| AuthError::Browser),
        &transport()?,
    )
}

#[derive(Clone, Copy)]
enum Flow {
    Read(bool),
    Delivery,
    #[cfg(windows)]
    Drafts,
}

// Inject the two external operations so tests need neither accounts nor a browser.
fn run_flow(
    client_id: &str,
    flow: Flow,
    launch: impl FnOnce(&Url) -> Result<(), AuthError>,
    http: &impl SyncHttpClient<Error = HttpClientError<reqwest::Error>>,
) -> Result<Grant, AuthError> {
    let scope = match flow {
        Flow::Delivery => DELIVERY.to_owned(),
        Flow::Read(true) => PERSISTENT.to_owned(),
        Flow::Read(false) => SCOPES.join(" "),
        #[cfg(windows)]
        Flow::Drafts => format!("openid {DRAFTS}"),
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| AuthError::Local)?;
    let port = listener.local_addr().map_err(|_| AuthError::Local)?.port();
    let redirect =
        RedirectUrl::new(format!("http://localhost:{port}/")).map_err(|_| AuthError::Local)?;
    let client = BasicClient::new(ClientId::new(client_id.to_owned()))
        .set_auth_uri(AuthUrl::new(AUTHORIZE.into()).map_err(|_| AuthError::Local)?)
        .set_token_uri(TokenUrl::new(TOKEN.into()).map_err(|_| AuthError::Local)?)
        .set_redirect_uri(redirect);
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, state) = client
        .authorize_url(CsrfToken::new_random)
        .add_scopes(scope.split_whitespace().map(|s| Scope::new(s.to_owned())))
        .set_pkce_challenge(challenge)
        .add_extra_param(
            "prompt",
            if matches!(flow, Flow::Delivery) {
                "consent"
            } else {
                "select_account"
            },
        )
        .add_extra_param("response_mode", "query")
        .url();
    launch(&url)?;
    let (code, browser) = wait_for_code(listener, &state, Instant::now() + LOGIN_TIMEOUT)?;
    let result = client
        .exchange_code(code)
        .set_pkce_verifier(verifier)
        .add_extra_param("scope", scope)
        .request(http)
        .map_err(|err| match err {
            RequestTokenError::Request(HttpClientError::Reqwest(e)) if e.is_timeout() => {
                AuthError::Timeout
            }
            RequestTokenError::Request(_) => AuthError::Network,
            _ => AuthError::Exchange,
        })
        .and_then(|response| match flow {
            Flow::Delivery => delivery_grant(response),
            Flow::Read(remember) => read_only_token(response, remember),
            #[cfg(windows)]
            Flow::Drafts => draft_grant(response),
        });
    reply(browser, result.is_ok());
    result
}

// A personal account may report the previously granted read scope as well.
// Never keep or use a renewal credential for the interactive delivery test.
fn delivery_grant(response: BasicTokenResponse) -> Result<Grant, AuthError> {
    interactive_grant(
        response,
        DELIVERY,
        "User.Read Mail.Read Mail.Send Calendars.Read Calendars.ReadWrite offline_access",
    )
}

#[cfg(any(test, windows))]
fn draft_grant(response: BasicTokenResponse) -> Result<Grant, AuthError> {
    interactive_grant(
        response,
        DRAFTS,
        "User.Read Mail.Read Calendars.Read Mail.ReadWrite offline_access",
    )
    .map_err(|_| AuthError::Rejected)
}

fn interactive_grant(
    mut response: BasicTokenResponse,
    required: &str,
    known: &str,
) -> Result<Grant, AuthError> {
    response.set_refresh_token(None);
    let reported = response.scopes().ok_or(AuthError::DeliveryScope)?;
    if !required.split_whitespace().all(|required| {
        reported.iter().any(|scope| {
            scope
                .strip_prefix("https://graph.microsoft.com/")
                .or_else(|| scope.strip_prefix("https%3A%2F%2Fgraph.microsoft.com%2F"))
                .unwrap_or(scope)
                .eq_ignore_ascii_case(required)
        })
    }) {
        return Err(AuthError::DeliveryScope);
    }
    checked_token(response, false, known).map_err(|_| AuthError::DeliveryPermissions)
}

fn read_only_token(response: BasicTokenResponse, remember: bool) -> Result<Grant, AuthError> {
    checked_token(response, remember, "User.Read Mail.Read Calendars.Read")
}

fn checked_token(
    response: BasicTokenResponse,
    remember: bool,
    allowed: &str,
) -> Result<Grant, AuthError> {
    // Reusing a registration with wider existing consent may grant more than we requested.
    // Check reported scopes, never parse the opaque Graph access token.
    if response.token_type() != &BasicTokenType::Bearer
        || (!remember && response.refresh_token().is_some())
        || response.access_token().secret().is_empty()
        || response.scopes().is_some_and(|granted| {
            granted.iter().any(|scope| {
                let name = scope
                    .strip_prefix("https://graph.microsoft.com/")
                    .or_else(|| scope.strip_prefix("https%3A%2F%2Fgraph.microsoft.com%2F"))
                    .unwrap_or(scope);
                if remember && name.eq_ignore_ascii_case("offline_access") {
                    return false;
                }
                if ["openid", "profile", "email"]
                    .iter()
                    .any(|id| scope.as_str().eq_ignore_ascii_case(id))
                {
                    return false;
                }
                !allowed
                    .split_whitespace()
                    .any(|allowed| name.eq_ignore_ascii_case(allowed))
            })
        })
    {
        return Err(AuthError::Rejected);
    }
    Ok(Grant {
        access: Zeroizing::new(response.access_token().secret().clone()),
        refresh: response
            .refresh_token()
            .filter(|t| !t.secret().is_empty())
            .map(|t| Zeroizing::new(t.secret().clone())),
    })
}

fn wait_for_code(
    listener: TcpListener,
    state: &CsrfToken,
    deadline: Instant,
) -> Result<(AuthorizationCode, TcpStream), AuthError> {
    let host = format!(
        "localhost:{}",
        listener.local_addr().map_err(|_| AuthError::Local)?.port()
    );
    listener
        .set_nonblocking(true)
        .map_err(|_| AuthError::Local)?;
    while Instant::now() < deadline {
        let (mut socket, peer) = match listener.accept() {
            Ok(connection) => connection,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(40));
                continue;
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err(AuthError::Local),
        };
        if peer.ip() != Ipv4Addr::LOCALHOST || socket.set_nonblocking(false).is_err() {
            continue;
        }
        let until = deadline.min(Instant::now() + SOCKET_TIMEOUT);
        match read_callback(&mut socket, &host, state, until) {
            Some(Ok(code)) => return Ok((code, socket)),
            Some(Err(error)) => {
                reply(socket, false);
                return Err(error);
            }
            // Ignore speculative connections, favicon requests and unrelated callbacks.
            None => reply(socket, false),
        }
    }
    Err(AuthError::Timeout)
}

type Callback = Option<Result<AuthorizationCode, AuthError>>;

fn read_callback(
    socket: &mut TcpStream,
    host: &str,
    state: &CsrfToken,
    until: Instant,
) -> Callback {
    let mut buffer = Zeroizing::new([0u8; HEADER_LIMIT]);
    let mut size: usize = 0;
    while size < buffer.len() {
        socket
            .set_read_timeout(Some(until.checked_duration_since(Instant::now())?))
            .ok()?;
        let n = socket.read(&mut buffer[size..]).ok()?;
        if n == 0 {
            return None;
        }
        let start = size.saturating_sub(3);
        size += n;
        if buffer[start..size].windows(4).any(|w| w == b"\r\n\r\n") {
            return parse_callback(std::str::from_utf8(&buffer[..size]).ok()?, host, state);
        }
    }
    None
}

fn parse_callback(request: &str, host: &str, expected: &CsrfToken) -> Callback {
    let mut lines = request.strip_suffix("\r\n\r\n")?.split("\r\n");
    let query = lines
        .next()?
        .strip_prefix("GET /?")?
        .strip_suffix(" HTTP/1.1")?;
    if !query.bytes().all(|b| b.is_ascii_graphic() && b != b'#')
        || query
            .split('%')
            .skip(1)
            .any(|s| s.len() < 2 || !s.as_bytes()[..2].iter().all(u8::is_ascii_hexdigit))
    {
        return None;
    }
    let mut has_host = false;
    for header in lines {
        let (name, value) = header.split_once(':')?;
        if name.is_empty()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || value.bytes().any(|b| b.is_ascii_control() && b != b'\t')
        {
            return None;
        }
        if name.eq_ignore_ascii_case("host") {
            if has_host || !value.trim_ascii().eq_ignore_ascii_case(host) {
                return None;
            }
            has_host = true;
        } else if name.eq_ignore_ascii_case("transfer-encoding")
            || name.eq_ignore_ascii_case("content-length")
        {
            return None;
        }
    }
    if !has_host {
        return None;
    }
    let mut state = None;
    let mut code = None;
    let mut error = None;
    let mut hint = None;
    for (name, value) in form_urlencoded::parse(query.as_bytes()) {
        match name.as_ref() {
            "state" if state.is_none() => state = Some(CsrfToken::new(value.into_owned())),
            "code" if code.is_none() => code = Some(value),
            "error" if error.is_none() => error = Some(value),
            "error_description" => {
                if hint.is_some() {
                    return None;
                }
                // This optional prefix only selects a local error message.
                // It never changes authentication or authorizes a retry.
                hint = Some(match value.split_once(':').map(|(code, _)| code) {
                    Some("AADSTS90094" | "AADSTS90095") => Some(AuthError::AdminApproval),
                    Some("AADSTS53000" | "AADSTS53001") => Some(AuthError::DeviceCompliance),
                    Some("AADSTS53002" | "AADSTS53003") => Some(AuthError::OrganizationPolicy),
                    _ => None,
                });
            }
            "code" | "state" | "error" | "access_token" | "id_token" | "refresh_token" => {
                return None;
            }
            _ => {} // Ignore other optional provider metadata.
        }
    }
    if &state? != expected {
        return None;
    }
    match (code, error.as_deref()) {
        (Some(code), None) if !code.is_empty() && code.bytes().all(|b| b.is_ascii_graphic()) => {
            Some(Ok(AuthorizationCode::new(code.into_owned())))
        }
        (None, Some(_)) if hint.flatten().is_some() => Some(Err(hint.flatten()?)),
        (None, Some("login_required" | "interaction_required")) => {
            Some(Err(AuthError::Reauthenticate))
        }
        (None, Some("access_denied")) => Some(Err(AuthError::Cancelled)),
        (None, Some(_)) => Some(Err(AuthError::Rejected)),
        _ => None,
    }
}

// Plain text, with no callbacks, scripts, reflected data or third-party resources.
fn reply(mut socket: TcpStream, success: bool) {
    let (status, body) = if success {
        (
            "200 OK",
            "Přihlášení proběhlo. Zavřete tuto kartu a vraťte se do aplikace.\n\nSigned in. Close this tab and return to the app.",
        )
    } else {
        (
            "400 Bad Request",
            "Přihlášení se nepodařilo. Vraťte se do aplikace.\n\nSign-in failed. Return to the app.",
        )
    };
    if socket.set_write_timeout(Some(SOCKET_TIMEOUT)).is_ok() {
        let message = format!(
            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: text/plain; charset=utf-8\r\n\
             Content-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
             X-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\n\r\n{body}",
            body.len()
        );
        let _ = socket.write_all(message.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oauth2::{AccessToken, EmptyExtraTokenFields, HttpRequest, RefreshToken};
    use std::collections::HashMap;

    const TEST_ID: &str = "12345678-9abc-4def-8123-456789ABCDEF";
    const HOST: &str = "localhost:43001";

    #[test]
    fn only_a_nonzero_guid_can_start_sign_in() {
        assert!(valid_client_id(TEST_ID));
        for id in [
            "",
            "00000000-0000-0000-0000-000000000000",
            "123456789-abc-4def-8123-456789abcdef",
            "12345678-9abc-4def-8123-456789abcdeg",
            "12345678-9abc-4def-8123-456789abcdef&scope=Mail.Send",
        ] {
            assert_eq!(sign_in(id, false).err(), Some(AuthError::InvalidClientId));
        }
    }

    fn callback(query: &str) -> Callback {
        let request = format!("GET /?{query} HTTP/1.1\r\nHost: {HOST}\r\n\r\n");
        parse_callback(&request, HOST, &CsrfToken::new("one".into()))
    }

    #[test]
    fn managed_sign_in_only_reports_local_error_categories() {
        for (number, expected) in [
            ("90094", AuthError::AdminApproval),
            ("90095", AuthError::AdminApproval),
            ("53000", AuthError::DeviceCompliance),
            ("53001", AuthError::DeviceCompliance),
            ("53002", AuthError::OrganizationPolicy),
            ("53003", AuthError::OrganizationPolicy),
            ("530035", AuthError::Rejected),
        ] {
            let query = format!(
                "state=one&error=invalid_request&error_description=AADSTS{number}%3A+ignored"
            );
            assert_eq!(callback(&query).unwrap().err(), Some(expected));
            assert!(callback(&query.replace("state=one", "state=other")).is_none());
            assert!(callback(&format!("{query}&code=abc")).is_none());
        }
        assert_eq!(
            callback("state=one&error=login_required").unwrap().err(),
            Some(AuthError::Reauthenticate)
        );
    }

    #[test]
    fn only_unambiguous_callbacks_can_complete_the_flow() {
        for query in [
            "code=x",
            "state=two&code=x",
            "state=one&code=x&%73tate=one",
            "code=x&state=one&code=y",
            "code=&state=one",
            "state=one&code=%zz",
            "state=one&code=x%0d%0a",
            "error=access_denied&state=two",
            "error=access_denied&state=one&code=x",
            "state=one&code=x&access_token=y",
        ] {
            assert!(callback(query).is_none());
        }
        let code = callback("state=one&code=a%2Bb%2Fc&session_state=x")
            .unwrap()
            .unwrap();
        assert_eq!(code.secret(), "a+b/c");
        assert!(matches!(
            callback("error=access_denied&state=one"),
            Some(Err(AuthError::Cancelled))
        ));
        assert!(matches!(
            callback("state=one&error=invalid_scope"),
            Some(Err(AuthError::Rejected))
        ));
    }

    #[test]
    fn callback_is_bound_to_the_exact_origin_and_path() {
        let state = CsrfToken::new("one".into());
        let valid = format!("GET /?state=one&code=x HTTP/1.1\r\nHost: {HOST}\r\n\r\n");
        for bad in [
            valid.replace("GET", "POST"),
            valid.replace("/?", "/other?"),
            valid.replace(HOST, "localhost:43002"),
            valid.replace(HOST, "example.org:43001"),
            valid.replace(HOST, &format!("{HOST}\r\nHost: {HOST}")),
            valid.replace(HOST, &format!("{HOST}\r\nContent-Length: 1")),
            valid.replace(HOST, &format!("{HOST}\r\nTransfer-Encoding: chunked")),
        ] {
            assert!(parse_callback(&bad, HOST, &state).is_none());
        }
    }

    #[test]
    fn closed_browser_cannot_leave_the_listener_open_indefinitely() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let state = CsrfToken::new_random();
        assert!(matches!(
            wait_for_code(listener, &state, Instant::now()),
            Err(AuthError::Timeout)
        ));
    }

    #[test]
    fn identity_scopes_do_not_authorize_additional_graph_access() {
        let mut response = BasicTokenResponse::new(
            AccessToken::new("fixture".into()),
            BasicTokenType::Bearer,
            EmptyExtraTokenFields {},
        );
        let mut scopes: Vec<_> = "User.Read Mail.Read Calendars.Read openid profile email"
            .split_whitespace()
            .map(|s| Scope::new(s.to_owned()))
            .collect();
        response.set_scopes(Some(scopes.clone()));
        assert!(read_only_token(response.clone(), false).is_ok());
        for extra in [
            "Mail.ReadWrite",
            "Mail.Send",
            "Files.Read",
            "Calendars.ReadWrite",
        ] {
            scopes.push(Scope::new(extra.into()));
            response.set_scopes(Some(scopes.clone()));
            assert!(read_only_token(response.clone(), false).is_err());
            scopes.pop();
        }
    }

    #[test]
    fn draft_grant_is_separate_from_reading_and_sending() {
        let mut response = BasicTokenResponse::new(
            AccessToken::new("fixture".into()),
            BasicTokenType::Bearer,
            EmptyExtraTokenFields {},
        );
        for (scopes, ok) in [
            (DRAFTS, true),
            ("Mail.ReadWrite", false),
            ("User.Read Mail.Read", false),
            ("User.Read Mail.ReadWrite Mail.Send", false),
        ] {
            response.set_scopes(Some(
                scopes
                    .split_whitespace()
                    .map(|s| Scope::new(s.to_owned()))
                    .collect(),
            ));
            assert_eq!(draft_grant(response.clone()).is_ok(), ok);
            if ok {
                assert!(read_only_token(response.clone(), false).is_err());
            }
        }
    }

    #[test]
    fn delivery_permissions_do_not_enable_normal_or_persistent_writes() {
        let mut response = BasicTokenResponse::new(
            AccessToken::new("fixture".into()),
            BasicTokenType::Bearer,
            EmptyExtraTokenFields {},
        );
        response.set_scopes(Some(
            DELIVERY
                .split_whitespace()
                .map(|s| Scope::new(s.to_owned()))
                .collect(),
        ));
        assert!(read_only_token(response.clone(), true).is_err());
        assert!(checked_token(response.clone(), false, DELIVERY).is_ok());
        response.set_refresh_token(Some(RefreshToken::new("fixture".into())));
        assert!(checked_token(response.clone(), false, DELIVERY).is_err());
        assert!(delivery_grant(response.clone()).unwrap().refresh.is_none());
        let mut scopes = response.scopes().unwrap().clone();
        scopes.push(Scope::new("Calendars.Read".to_string()));
        response.set_scopes(Some(scopes.clone()));
        assert!(delivery_grant(response.clone()).is_ok());
        scopes.push(Scope::new("Mail.ReadWrite".to_string()));
        response.set_scopes(Some(scopes));
        assert!(matches!(
            delivery_grant(response.clone()),
            Err(AuthError::DeliveryPermissions)
        ));
        response.set_scopes(None);
        assert!(matches!(
            delivery_grant(response),
            Err(AuthError::DeliveryScope)
        ));
    }

    #[test]
    fn unexpected_grants_are_not_retained() {
        let mut response = BasicTokenResponse::new(
            AccessToken::new("fixture".into()),
            BasicTokenType::Bearer,
            EmptyExtraTokenFields {},
        );
        let prefix = "https%3A%2F%2Fgraph.microsoft.com%2F";
        response.set_scopes(Some(vec![Scope::new(format!("{prefix}Mail.Read"))]));
        assert!(read_only_token(response.clone(), false).is_ok());
        response.set_scopes(Some(vec![Scope::new(format!("{prefix}Mail.Send"))]));
        assert!(read_only_token(response.clone(), false).is_err());
        response.set_scopes(Some(vec![Scope::new("Mail.Send".into())]));
        assert_eq!(
            read_only_token(response.clone(), false).err(),
            Some(AuthError::Rejected)
        );
        response.set_scopes(None);
        response.set_refresh_token(Some(RefreshToken::new("fixture".into())));
        assert_eq!(
            read_only_token(response, false).err(),
            Some(AuthError::Rejected)
        );
    }

    #[test]
    fn silent_exchange_is_read_only_and_accepts_rotation() {
        let http = |request: HttpRequest| {
            assert_eq!(request.uri().to_string(), TOKEN);
            let form = form_urlencoded::parse(request.body()).collect::<HashMap<_, _>>();
            assert_eq!(form["grant_type"], "refresh_token");
            assert_eq!(form["scope"], SCOPES.join(" "));
            assert!(!form.contains_key("client_secret"));
            Ok(oauth2::http::Response::builder()
                .header("Content-Type", "application/json")
                .body(br#"{"access_token":"sample","refresh_token":"rotated","token_type":"Bearer","scope":"Mail.Read"}"#.to_vec()).unwrap())
        };
        let grant = exchange("sample", &http).unwrap();
        assert!(grant.refresh.is_some_and(|s| s.as_str() == "rotated"));
    }

    #[test]
    fn loopback_flow_uses_pkce_and_only_delegated_read_permissions() {
        check_flow(false, "User.Read Mail.Read Calendars.Read");
    }

    #[test]
    fn remembered_sign_in_requests_offline_access_without_write_scopes() {
        check_flow(true, "User.Read Mail.Read Calendars.Read offline_access");
    }

    fn check_flow(remember: bool, scopes: &str) {
        // Only a local TCP connection. The HTTPS exchange is a deterministic test double.
        let mut browser = None;
        let launch = |url: &Url| {
            assert_eq!(url.as_str().split_once('?').unwrap().0, AUTHORIZE);
            let args = url.query_pairs().collect::<HashMap<_, _>>();
            assert_eq!(args["client_id"], TEST_ID);
            assert_eq!(args["response_type"], "code");
            assert_eq!(args["response_mode"], "query");
            assert_eq!(args["scope"], scopes);
            assert_eq!(args["prompt"], "select_account");
            assert_eq!(args["code_challenge_method"], "S256");
            assert!(!args["code_challenge"].is_empty());
            assert!(!args["state"].is_empty());
            assert!(!args.contains_key("code_verifier"));
            let redirect = Url::parse(&args["redirect_uri"]).unwrap();
            let port = redirect.port().unwrap();
            assert_eq!(redirect.as_str(), format!("http://localhost:{port}/"));
            let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            socket.set_read_timeout(Some(SOCKET_TIMEOUT)).unwrap();
            write!(
                socket,
                "GET /?code=fixture-code&state={} HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n",
                args["state"]
            )
            .unwrap();
            browser = Some(socket);
            Ok(())
        };
        let exchange = |request: HttpRequest| {
            assert_eq!(request.uri().to_string(), TOKEN);
            assert_eq!(request.method(), "POST");
            assert!(!request.headers().contains_key("Authorization"));
            let form = form_urlencoded::parse(request.body()).collect::<HashMap<_, _>>();
            assert_eq!(form["client_id"], TEST_ID);
            assert_eq!(form["grant_type"], "authorization_code");
            assert_eq!(form["code"], "fixture-code");
            assert_eq!(form["scope"], scopes);
            assert!(form["code_verifier"].len() >= 43);
            assert!(!form.contains_key("client_secret"));
            Ok(oauth2::http::Response::builder()
                .header("Content-Type", "application/json")
                .body(br#"{"access_token":"fixture-token","token_type":"Bearer","scope":"User.Read Mail.Read Calendars.Read"}"#.to_vec()).unwrap())
        };
        let token = run_flow(TEST_ID, Flow::Read(remember), launch, &exchange).unwrap();
        assert_eq!(token.access.as_str(), "fixture-token");
        let mut reply = String::new();
        browser.unwrap().read_to_string(&mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 200 OK"));
        assert!(reply.contains("Cache-Control: no-store"));
        assert!(!reply.contains("fixture"));
    }
}
