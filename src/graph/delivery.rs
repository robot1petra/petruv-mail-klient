//! Explicit live test. No recipient field, external resources, invitation or write retries.
use super::{GraphError, Profile, client, endpoint, get};
use chrono::{DateTime, Days, Local, TimeZone, Utc};
use reqwest::{StatusCode, header};
use serde_json::{Value, json};

#[derive(Clone)]
pub(crate) struct Report {
    pub tag: String,
    pub accepted: [bool; 3],
}

fn examples(address: &str, tag: &str, start: DateTime<Utc>) -> [Value; 3] {
    let mail = |label: &str, kind: &str, content: &str| {
        json!({
            "message": {
                "subject": format!("Petr Mail · {tag} · {label}"),
                "body": {"contentType": kind, "content": content},
                "toRecipients": [{"emailAddress":{"address":address}}]
            },
            "saveToSentItems":true
        })
    };
    let time = |value: DateTime<Utc>| json!({"dateTime":value.format("%Y-%m-%dT%H:%M:%S").to_string(),"timeZone":"UTC"});
    [
        mail(
            "Text",
            "Text",
            "Příliš žluťoučký kůň úpěl ďábelské ódy.\r\n\r\nČástka 1 234,50 Kč · 50 % · ✓ 📬\r\nDlouhý řádek pro ověření zalamování ve čtečce na úzké i široké obrazovce. Za posledním slovem musí zůstat viditelná tečka.\r\nKONEC-TEXT",
        ),
        mail(
            "HTML",
            "HTML",
            concat!(
                "<h2>Přehled zásilky</h2><p>Test <strong>tučného</strong> a <em>kurzivního</em> textu.</p><table border=\"1\"><tr><th>Položka</th><th>Počet</th></tr><tr><td>Šálek</td><td>2</td></tr><tr><td>Lžička</td><td>4</td></tr></table>",
                include_str!("../../fixtures/white-links.html"),
                "<p>KONEC-HTML</p>"
            ),
        ),
        json!({
            "subject":format!("Petr Mail · {tag} · Kalendář"),
            "start":time(start),
            "end":time(start + chrono::Duration::minutes(20)),
            "location":{"displayName":"Testovací místnost č. 2"},
            "showAs":"free", "isReminderOn":false, "attendees":[],
            "transactionId":format!("PetrMail-{tag}")
        }),
    ]
}

pub(crate) fn send(token: &str, expected: &str) -> Result<Report, GraphError> {
    let client = client()?;
    let profile: Profile = get(
        &client,
        token,
        endpoint(&[], "id,mail,userPrincipalName")?,
        None,
        64 * 1024,
    )?;
    let own = profile.verify(super::Identity::Primary(expected, None))?;
    if !crate::connection::valid_delivery_address(&own) {
        return Err(GraphError::WrongAccount);
    }
    let now = Local::now();
    let tomorrow = now
        .date_naive()
        .checked_add_days(Days::new(1))
        .ok_or(GraphError::InvalidData)?;
    let slot = tomorrow
        .and_hms_opt(10, 15, 0)
        .ok_or(GraphError::InvalidData)?;
    let start = Local
        .from_local_datetime(&slot)
        .single()
        .ok_or(GraphError::InvalidData)?;
    let tag = now.format("%Y%m%d-%H%M%S-%3f").to_string();
    let mut accepted = [false; 3];
    for (i, payload) in examples(&own, &tag, start.with_timezone(&Utc))
        .into_iter()
        .enumerate()
    {
        let (url, status) = if i == 2 {
            (
                "https://graph.microsoft.com/v1.0/me/events",
                StatusCode::CREATED,
            )
        } else {
            (
                "https://graph.microsoft.com/v1.0/me/sendMail",
                StatusCode::ACCEPTED,
            )
        };
        accepted[i] = client
            .post(url)
            .bearer_auth(token)
            .header(header::CONTENT_TYPE, "application/json")
            .body(payload.to_string())
            .send()
            .is_ok_and(|r| r.status() == status);
    }
    Ok(Report { tag, accepted })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_self_and_no_calendar_guests() {
        let address = "fixture@outlook.com";
        let [text, html, event] = examples(address, "sample", Utc::now());
        for mail in [text, html] {
            let message = &mail["message"];
            assert_eq!(
                message["toRecipients"],
                json!([{"emailAddress":{"address":address}}])
            );
            assert!(message.get("ccRecipients").is_none());
            assert!(message.get("bccRecipients").is_none());
        }
        assert_eq!(event["attendees"], json!([]));
        assert_eq!(event["isReminderOn"], false);
        assert_eq!(event["showAs"], "free");
    }
}
