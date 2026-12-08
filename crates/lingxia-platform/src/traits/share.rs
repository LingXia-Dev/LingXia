use lingxia_error::Error;
use std::future::Future;

#[derive(Debug, Clone)]
pub struct ShareRequest {
    pub title: Option<String>,
    pub text: Option<String>,
    pub url: Option<String>,
    pub files: Vec<String>,
}

/// What the share sheet reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareOutcome {
    Completed,
    Dismissed,
    /// The OS does not say.
    Unknown,
}

impl ShareOutcome {
    pub(crate) fn from_completed(completed: Option<bool>) -> Self {
        match completed {
            Some(true) => Self::Completed,
            Some(false) => Self::Dismissed,
            None => Self::Unknown,
        }
    }

    /// The SDKs' `{"completed": bool | null}` reply.
    #[allow(dead_code)]
    pub(crate) fn from_native(payload: &str) -> Result<Self, serde_json::Error> {
        #[derive(serde::Deserialize)]
        struct Reply {
            completed: Option<bool>,
        }
        serde_json::from_str::<Reply>(payload).map(|reply| Self::from_completed(reply.completed))
    }
}

pub trait Share: Send + Sync + 'static {
    fn share(
        &self,
        request: ShareRequest,
    ) -> impl Future<Output = Result<ShareOutcome, Error>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_native_reply_maps_to_three_outcomes() {
        for (payload, outcome) in [
            (r#"{"completed":true}"#, ShareOutcome::Completed),
            (r#"{"completed":false}"#, ShareOutcome::Dismissed),
            (r#"{"completed":null}"#, ShareOutcome::Unknown),
            (r#"{}"#, ShareOutcome::Unknown),
        ] {
            assert_eq!(ShareOutcome::from_native(payload).unwrap(), outcome);
        }
        assert!(ShareOutcome::from_native("").is_err());
    }
}
