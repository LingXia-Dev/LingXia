use super::app::Platform;
use crate::traits::audio::{AudioDeviceCapabilities, NativeAudio};
use lingxia_error::Error;

fn call(name: &str, args: &[&str]) -> Result<(), Error> {
    lingxia_messaging::arkts::call_arkts(name, args)
        .map_err(|e| Error::internal(format!("{name} failed: {e}")))
}

impl NativeAudio for Platform {
    fn audio_capabilities(&self) -> AudioDeviceCapabilities {
        // Phones have a receiver and a proximity sensor; tablets and 2-in-1s do not.
        let phone = super::device::device_type().is_some_and(|kind| kind == "phone");
        AudioDeviceCapabilities {
            earpiece: phone,
            proximity: phone,
        }
    }

    fn audio_attach(&self, event_callback_id: u64) -> Result<(), Error> {
        call("audioAttach", &[&event_callback_id.to_string()])
    }

    fn audio_send(&self, command_json: &str) -> Result<(), Error> {
        // Preview video plays in Rust (OH_AVPlayer), so its pause never visits ArkTS.
        if let Ok(command) = serde_json::from_str::<serde_json::Value>(command_json)
            && command["op"] == "video.pause"
        {
            let component_id = command["componentId"].as_str().unwrap_or_default();
            return super::video_player::pause_player(component_id);
        }
        call("audioSend", &[command_json])
    }
}
