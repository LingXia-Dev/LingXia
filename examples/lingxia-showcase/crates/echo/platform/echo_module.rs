//! The echo extension's Windows side, in the host crate. Register it on the UI thread before
//! the runtime starts: `register_native_extension(EchoModule::default())?` ahead of
//! `start_default_host`.

use lingxia_windows_sdk::{NativeExtensionModule, NativeExtensionReply};
use std::cell::RefCell;

#[derive(Default)]
pub struct EchoModule {
    kept: RefCell<Vec<NativeExtensionReply>>,
}

impl NativeExtensionModule for EchoModule {
    fn id(&self) -> &str {
        "com.example.echo"
    }

    fn call(&self, method: &str, payload: &str, reply: NativeExtensionReply) {
        let text = serde_json::from_str::<serde_json::Value>(payload)
            .ok()
            .and_then(|value| value["text"].as_str().map(str::to_string))
            .unwrap_or_default();
        let message = |text: String| serde_json::json!({ "text": text }).to_string();
        match text.as_str() {
            "" => reply.reject("EMPTY", "nothing to shout"),
            "throw" => panic!("module failed"),
            "bad" => reply.resolve("not json"),
            "drop" => drop(reply),
            "never" => self.kept.borrow_mut().push(reply),
            "later" => {
                std::thread::spawn(move || reply.resolve(message("LATER".into())));
            }
            _ => reply.resolve(message(format!("{} method={method}", text.to_uppercase()))),
        }
    }
}
