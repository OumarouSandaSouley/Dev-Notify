//! Small, bounded local control protocol. Payloads never enter diagnostics.

use serde::{Deserialize, Serialize};

pub const MAX_FRAME: usize = 4096;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u8,
    pub action: Action,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Status,
    Stop,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    pub version: u8,
    pub ok: bool,
}

pub fn parse(bytes: &[u8]) -> Option<Request> {
    if bytes.len() > MAX_FRAME {
        return None;
    }
    let request: Request = serde_json::from_slice(bytes).ok()?;
    (request.version == 1).then_some(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_version_action_and_size() {
        assert_eq!(
            parse(br#"{"version":1,"action":"stop"}"#).unwrap().action,
            Action::Stop
        );
        assert!(parse(br#"{"version":2,"action":"status"}"#).is_none());
        assert!(parse(br#"{"version":1,"action":"execute"}"#).is_none());
        assert!(parse(br#"{"version":1,"action":"status","extra":1}"#).is_none());
        assert!(parse(&vec![b' '; MAX_FRAME + 1]).is_none());
    }
}
