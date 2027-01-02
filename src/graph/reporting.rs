//! One confirmed operation. Never retry a write, even on an expired grant.
use super::*;
use reqwest::blocking::Request;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Spam,
    Phishing,
    NotJunk,
    Move,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    NotSent,
    Rejected,
    Unknown,
    Accepted { verified: bool },
    Simulation,
}

impl Kind {
    pub(crate) fn allowed(self, folder: Folder) -> bool {
        match folder {
            Folder::Junk => matches!(self, Self::NotJunk | Self::Move),
            Folder::Inbox | Folder::Archive | Folder::Other => self != Self::NotJunk,
            _ => false,
        }
    }

    fn payload(self, folder: Folder) -> serde_json::Value {
        let action = match self {
            Self::Spam => "junk",
            Self::Phishing => "phish",
            Self::NotJunk => "notJunk",
            Self::Move => return serde_json::json!({"destinationId": destination(folder)}),
        };
        serde_json::json!({"ReportAction":action,"IsMessageMoveRequested":true})
    }
}

fn destination(folder: Folder) -> &'static str {
    if folder == Folder::Junk {
        "inbox"
    } else {
        "junkemail"
    }
}

fn submit(
    http: &Client,
    token: &str,
    id: &str,
    folder: Folder,
    kind: Kind,
    verify: impl FnOnce() -> Result<(), GraphError>,
    send: impl FnOnce(Request) -> Result<StatusCode, GraphError>,
) -> Outcome {
    if !kind.allowed(folder) || validate_id(id).is_err() || token.is_empty() || verify().is_err() {
        return Outcome::NotSent;
    }
    let (path, expected) = if kind == Kind::Move {
        ("move", StatusCode::CREATED)
    } else {
        ("reportMessage", StatusCode::OK)
    };
    let Ok(mut url) = endpoint(&["messages", id, path], "id") else {
        return Outcome::NotSent;
    };
    url.set_query(None);
    let Ok(request) = http
        .post(url)
        .bearer_auth(token)
        .header("Prefer", IMMUTABLE)
        .header(header::CONTENT_TYPE, "application/json")
        .body(kind.payload(folder).to_string())
        .build()
    else {
        return Outcome::NotSent;
    };
    match send(request) {
        Ok(code) if code == expected => Outcome::Accepted { verified: false },
        Ok(code) if code.is_client_error() && code != StatusCode::REQUEST_TIMEOUT => {
            Outcome::Rejected
        }
        _ => Outcome::Unknown,
    }
}

#[derive(Deserialize)]
struct FolderId {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Location {
    id: String,
    parent_folder_id: String,
}

fn folder_id(http: &Client, token: &str, key: &str) -> Result<String, GraphError> {
    validate_id(key)?;
    let value: FolderId = get(
        http,
        token,
        endpoint(&["mailFolders", key], "id")?,
        None,
        65536,
    )?;
    validate_id(&value.id)?;
    Ok(value.id)
}

fn check_location(http: &Client, token: &str, id: &str, expected: &str) -> Result<(), GraphError> {
    let value: Location = get(
        http,
        token,
        endpoint(&["messages", id], "id,parentFolderId")?,
        Some(IMMUTABLE),
        65536,
    )?;
    if value.id != id || value.parent_folder_id != expected {
        return Err(InvalidData);
    }
    Ok(())
}

pub(crate) fn perform(
    account: &Snapshot,
    id: &str,
    folder: Folder,
    other: Option<&str>,
    kind: Kind,
    session: &std::sync::Weak<()>,
) -> Outcome {
    if session.upgrade().is_none()
        || !kind.allowed(folder)
        || validate_id(id).is_err()
        || !account.messages.iter().any(|m| m.id == id)
    {
        return Outcome::NotSent;
    }
    let Ok(key) = folder_key(folder, other) else {
        return Outcome::NotSent;
    };
    let Ok(grant) = crate::auth::mail_write_sign_in() else {
        return Outcome::NotSent;
    };
    let Ok(http) = client() else {
        return Outcome::NotSent;
    };
    let token = grant.access.as_str();
    let result = submit(
        &http,
        token,
        id,
        folder,
        kind,
        || {
            verify_renewed(token, &account.address, &account.id)?;
            let current = folder_id(&http, token, key)?;
            check_location(&http, token, id, &current)?;
            // Consent can outlive a disconnected mailbox. Recheck before dispatch.
            session
                .upgrade()
                .map(|_| ())
                .ok_or(GraphError::WrongAccount)
        },
        |req| {
            http.execute(req)
                .map(|r| r.status())
                .map_err(|_| GraphError::Network)
        },
    );
    if matches!(result, Outcome::Accepted { .. }) {
        let verified = folder_id(&http, token, destination(folder))
            .and_then(|expected| check_location(&http, token, id, &expected))
            .is_ok();
        Outcome::Accepted { verified }
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn exact_requests_and_immutable_ids() {
        use Kind::*;
        let http = client().unwrap();
        for (kind, folder, value) in [
            (Spam, Folder::Inbox, "junk"),
            (Phishing, Folder::Archive, "phish"),
            (NotJunk, Folder::Junk, "notJunk"),
            (Move, Folder::Junk, "inbox"),
            (Move, Folder::Inbox, "junkemail"),
        ] {
            let result = submit(
                &http,
                "synthetic",
                "A/b=",
                folder,
                kind,
                || Ok(()),
                |req| {
                    assert_eq!(req.method(), reqwest::Method::POST);
                    assert_eq!(req.headers()["Prefer"], IMMUTABLE);
                    let path = if kind == Move {
                        "move"
                    } else {
                        "reportMessage"
                    };
                    assert_eq!(
                        req.url().as_str(),
                        format!("https://graph.microsoft.com/v1.0/me/messages/A%2Fb=/{path}")
                    );
                    let body: serde_json::Value =
                        serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
                    if kind == Move {
                        assert_eq!(body, serde_json::json!({"destinationId": value}));
                        Ok(StatusCode::CREATED)
                    } else {
                        assert_eq!(
                            body,
                            serde_json::json!({"ReportAction": value, "IsMessageMoveRequested": true})
                        );
                        Ok(StatusCode::OK)
                    }
                },
            );
            assert_eq!(result, Outcome::Accepted { verified: false });
        }
    }

    #[test]
    fn no_transport_on_wrong_account_invalid_message_or_folder() {
        let http = client().unwrap();
        for (id, folder, kind, check) in [
            (
                "id",
                Folder::Inbox,
                Kind::Spam,
                Err(GraphError::WrongAccount),
            ),
            ("id", Folder::Inbox, Kind::Phishing, Err(InvalidData)),
            ("..", Folder::Inbox, Kind::Phishing, Ok(())),
            ("id", Folder::Junk, Kind::Spam, Ok(())),
            ("id", Folder::Sent, Kind::Move, Ok(())),
            ("id", Folder::Drafts, Kind::Move, Ok(())),
            ("id", Folder::Inbox, Kind::NotJunk, Ok(())),
        ] {
            assert_eq!(
                submit(&http, "synthetic", id, folder, kind, || check, |_| panic!()),
                Outcome::NotSent
            );
        }
    }

    #[test]
    fn failed_writes_are_never_retried_or_confirmed() {
        let http = client().unwrap();
        for (result, expected) in [
            (Err(GraphError::Network), Outcome::Unknown),
            (Ok(StatusCode::REQUEST_TIMEOUT), Outcome::Unknown),
            (Ok(StatusCode::SERVICE_UNAVAILABLE), Outcome::Unknown),
            (Ok(StatusCode::CREATED), Outcome::Unknown),
            (Ok(StatusCode::FORBIDDEN), Outcome::Rejected),
            (Ok(StatusCode::TOO_MANY_REQUESTS), Outcome::Rejected),
        ] {
            let calls = Cell::new(0);
            let actual = submit(
                &http,
                "synthetic",
                "id",
                Folder::Inbox,
                Kind::Phishing,
                || Ok(()),
                |_| {
                    calls.set(calls.get() + 1);
                    result
                },
            );
            assert_eq!(calls.get(), 1);
            assert_eq!(actual, expected);
        }
    }
}
