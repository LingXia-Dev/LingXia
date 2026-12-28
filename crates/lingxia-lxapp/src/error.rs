#[cfg(feature = "js-appservice")]
use rong::RongJSError;
#[cfg(feature = "js-appservice")]
use rong::error::{ErrorData, ErrorNumber};
use serde_json::Value;

/// A Rong host error at the boundary: a numeric code becomes its code and reason, and
/// `reason` and `detail` in its data move to their own fields.
pub(crate) fn host_error(
    code: String,
    message: String,
    data: Option<Value>,
) -> lingxia_error::Error {
    let mut data = data;
    let (mut reason, mut detail) = (None, None);
    if let Some(fields) = data.as_mut().and_then(Value::as_object_mut) {
        if let Some(Value::String(raised)) = fields.remove("reason") {
            reason = Some(raised);
        }
        if let Some(Value::String(text)) = fields.remove("detail") {
            detail = Some(text);
        }
    }
    let message = detail.unwrap_or(message);
    let mut error = match code.parse::<u32>() {
        Ok(number) => lingxia_error::Error::business(number, message),
        Err(_) => lingxia_error::Error::new(code, message),
    };
    if let Some(reason) = reason {
        error = error.with_reason(reason);
    }
    match data {
        Some(Value::Object(fields)) if fields.is_empty() => error,
        Some(data) => error.with_data(data),
        None => error,
    }
}

/// Why a Logic evaluation produced no value.
#[derive(Debug, Clone)]
pub enum EvalError {
    /// The script threw: a coded throw keeps its code, anything else is `E_INTERNAL`.
    Thrown(lingxia_error::Error),
    /// The Logic runtime could not run the script.
    Unavailable(lingxia_error::Error),
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Thrown(error) | Self::Unavailable(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for EvalError {}

impl From<EvalError> for lingxia_error::Error {
    fn from(error: EvalError) -> Self {
        match error {
            EvalError::Thrown(error) | EvalError::Unavailable(error) => error,
        }
    }
}

/// A Logic runtime error: a host error keeps its code, anything else is `E_INTERNAL`.
#[cfg(feature = "js-appservice")]
pub fn rong_error(error: RongJSError) -> lingxia_error::Error {
    if let Some(host) = error.as_host_error() {
        let data = host.data.as_ref().map(error_data_to_json);
        let built = host_error(host.code.to_string(), host.message.clone(), data);
        return match host.reason() {
            Some(reason) => built.with_reason(reason.to_string()),
            None => built,
        };
    }
    lingxia_error::Error::internal(error.to_string())
}

#[cfg(feature = "js-appservice")]
fn error_data_to_json(data: &ErrorData) -> Value {
    match data {
        ErrorData::Null => Value::Null,
        ErrorData::Bool(v) => Value::Bool(*v),
        ErrorData::String(v) => Value::String(v.clone()),
        ErrorData::Number(n) => match n {
            ErrorNumber::I64(v) => Value::Number(serde_json::Number::from(*v)),
            ErrorNumber::U64(v) => Value::Number(serde_json::Number::from(*v)),
            ErrorNumber::F64(bits) => {
                let num = f64::from_bits(*bits);
                match serde_json::Number::from_f64(num) {
                    Some(value) => Value::Number(value),
                    None => Value::String(num.to_string()),
                }
            }
        },
        ErrorData::Array(items) => Value::Array(items.iter().map(error_data_to_json).collect()),
        ErrorData::Object(obj) => Value::Object(
            obj.iter()
                .map(|(k, v)| (k.clone(), error_data_to_json(v)))
                .collect(),
        ),
    }
}

/// An error's `data` as Rong carries it to JS.
#[cfg(feature = "js-appservice")]
pub fn error_data_from_json(value: &Value) -> ErrorData {
    match value {
        Value::Null => ErrorData::Null,
        Value::Bool(value) => ErrorData::Bool(*value),
        Value::Number(value) => {
            if let Some(value) = value.as_i64() {
                ErrorData::from(value)
            } else if let Some(value) = value.as_u64() {
                ErrorData::from(value)
            } else {
                ErrorData::from(value.as_f64().unwrap_or_default())
            }
        }
        Value::String(value) => ErrorData::String(value.clone()),
        Value::Array(values) => ErrorData::Array(values.iter().map(error_data_from_json).collect()),
        Value::Object(values) => ErrorData::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), error_data_from_json(value)))
                .collect(),
        ),
    }
}

const REQUIRES_RUNTIME_UPGRADE_CODE: u32 = 6002;

/// This host's runtime is below the package's `minRuntime`.
pub fn requires_runtime_upgrade(detail: impl Into<String>) -> lingxia_error::Error {
    lingxia_error::Error::business(REQUIRES_RUNTIME_UPGRADE_CODE, detail)
}

pub fn is_requires_runtime_upgrade(error: &lingxia_error::Error) -> bool {
    error.reason() == Some("hostUpgradeRequired")
}

/// A downloaded package this runtime cannot read: built for an older line, or a manifest it refuses.
pub fn app_incompatible(detail: impl Into<String>) -> lingxia_error::Error {
    lingxia_error::Error::not_supported(detail).with_reason(lingxia_update::APP_INCOMPATIBLE_REASON)
}

pub fn is_app_incompatible(error: &lingxia_error::Error) -> bool {
    error.reason() == Some(lingxia_update::APP_INCOMPATIBLE_REASON)
}

#[cfg(test)]
mod tests {
    use super::{host_error, is_requires_runtime_upgrade, requires_runtime_upgrade};

    #[cfg(feature = "js-appservice")]
    #[test]
    fn error_data_survives_the_way_to_js_and_back() {
        let data = serde_json::json!({
            "id": 7, "big": u64::MAX, "ratio": 0.5, "none": null,
            "owners": [{ "name": "Ada", "locked": true }]
        });
        assert_eq!(
            super::error_data_to_json(&super::error_data_from_json(&data)),
            data
        );
    }

    #[test]
    fn a_host_error_number_becomes_its_code_and_an_e_code_keeps_its_own() {
        let numeric = requires_runtime_upgrade("old");
        assert_eq!(numeric.code(), "E_NOT_SUPPORTED");
        assert!(is_requires_runtime_upgrade(&numeric));
        let coded = host_error(
            "E_INVALID_STATE".to_string(),
            "localized".to_string(),
            Some(serde_json::json!({
                "detail": "duplicate route",
                "reason": "tabAlreadyOpen",
                "target": "pages/home",
            })),
        );
        assert_eq!(coded.code(), "E_INVALID_STATE");
        assert_eq!(coded.message(), "duplicate route");
        assert_eq!(coded.reason(), Some("tabAlreadyOpen"));
        assert_eq!(
            coded.data(),
            Some(&serde_json::json!({ "target": "pages/home" }))
        );
    }
}
