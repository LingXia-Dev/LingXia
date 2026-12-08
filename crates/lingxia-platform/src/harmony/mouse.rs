use super::app::Platform;
use crate::traits::mouse::{AppMouse, AppMouseRequest, AppMouseResult};
use async_trait::async_trait;
use lingxia_error::Error;

#[async_trait]
impl AppMouse for Platform {
    async fn perform_app_mouse(&self, _request: AppMouseRequest) -> Result<AppMouseResult, Error> {
        Err(Error::not_supported(
            "app mouse input on HarmonyOS".to_string(),
        ))
    }
}
