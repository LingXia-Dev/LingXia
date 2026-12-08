use super::app::Platform;
use crate::traits::keyboard::{AppKeyboard, AppKeyboardRequest, AppKeyboardResult};
use async_trait::async_trait;
use lingxia_error::Error;

#[async_trait]
impl AppKeyboard for Platform {
    async fn perform_app_keyboard(
        &self,
        _request: AppKeyboardRequest,
    ) -> Result<AppKeyboardResult, Error> {
        Err(Error::not_supported(
            "app keyboard input on HarmonyOS".to_string(),
        ))
    }
}
