//! The echo extension's Windows side, in the host crate. Register it on the UI thread before
//! the runtime starts: `register_native_extension(EchoModule::default())?` ahead of
//! `start_default_host`.

use lingxia_windows_sdk::{NativeExtensionModule, NativeExtensionReply};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct EchoModule {
    kept: Arc<Mutex<HashMap<u64, NativeExtensionReply>>>,
    next: Cell<u64>,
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
            "never" => {
                let key = self.next.replace(self.next.get() + 1);
                // The Rust side gave up: forget the reply, as a screen would dismiss itself.
                let kept = Arc::clone(&self.kept);
                reply.on_cancel(move || drop(kept.lock().unwrap().remove(&key)));
                self.kept.lock().unwrap().insert(key, reply);
            }
            "later" => {
                std::thread::spawn(move || reply.resolve(message("LATER".into())));
            }
            _ => reply.resolve(message(format!("{} method={method}", text.to_uppercase()))),
        }
    }
}
