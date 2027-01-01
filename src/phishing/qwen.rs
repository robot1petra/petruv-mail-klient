//! Validate the untrusted inference response again at the client boundary.
use super::{AnalysisError, Category, Risk};
use serde::Deserialize;

#[cfg(windows)]
mod bridge;
#[cfg(windows)]
pub use bridge::probe;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    None,
    Reply,
    OpenLink,
    OpenAttachment,
    SignIn,
    Payment,
    ShareData,
    Unknown,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub risk: Risk,
    pub categories: Vec<Category>,
    pub requested_action: Action,
}

pub fn validate(bytes: &[u8]) -> Result<Decision, AnalysisError> {
    if bytes.len() > 4096 {
        return Err(AnalysisError::Invalid);
    }
    // Serde also accepts positional arrays for structs and tagged objects
    // for enums. The wire protocol permits neither. Parse the original
    // bytes again below so duplicate keys cannot disappear in a map.
    let wire: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| AnalysisError::Invalid)?;
    if !wire["risk"].is_string()
        || !wire["requested_action"].is_string()
        || !wire["categories"]
            .as_array()
            .is_some_and(|tags| tags.iter().all(serde_json::Value::is_string))
    {
        return Err(AnalysisError::Invalid);
    }
    let value: Decision = serde_json::from_slice(bytes).map_err(|_| AnalysisError::Invalid)?;
    let tags = &value.categories;
    if tags.len() > 5 || tags.iter().enumerate().any(|(i, v)| tags[..i].contains(v)) {
        return Err(AnalysisError::Invalid);
    }
    if value.risk == Risk::Unknown {
        return Err(AnalysisError::Unavailable);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str =
        r#"{"risk":"High","categories":["account_change","mfa"],"requested_action":"sign_in"}"#;

    #[test]
    fn only_a_closed_decision_crosses_the_boundary() {
        let v = validate(VALID.as_bytes()).unwrap();
        assert_eq!(v.risk, Risk::High);
        assert_eq!(v.categories, [Category::AccountChange, Category::Mfa]);
        assert_eq!(v.requested_action, Action::SignIn);
        for bad in [
            VALID.replace("High", "Safe"),
            VALID.replace("account_change", "mfa"),
            VALID.replace("mfa", "other"),
            VALID.replace("sign_in", "execute"),
            VALID.replace('}', r#","text":"extra"}"#),
            VALID.replace('}', r#","risk":"Low"}"#),
            VALID.replace("mfa", r#"mfa","login","voucher","qr","support"#),
            VALID.repeat(2),
            r#"["High",[],"sign_in"]"#.to_owned(),
            VALID.replace(r#""High""#, r#"{"High":null}"#),
            format!("{VALID}{}", " ".repeat(4096)),
        ] {
            assert_eq!(
                validate(bad.as_bytes()).unwrap_err(),
                AnalysisError::Invalid
            );
        }
        assert_eq!(
            validate(VALID.replace("High", "Unknown").as_bytes()).unwrap_err(),
            AnalysisError::Unavailable
        );
    }
}
