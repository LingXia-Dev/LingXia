use crate::WebViewError;

pub(crate) fn call_arkts(name: &str, args: &[&str]) -> Result<(), WebViewError> {
    lingxia_messaging::arkts::call_arkts(name, args)
        .map_err(|error| WebViewError::WebView(error.to_string()))
}
