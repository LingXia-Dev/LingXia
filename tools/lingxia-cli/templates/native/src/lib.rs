//! The app's native library: its host addon and `#[lingxia::native]` routes.
//!
//! Write routes in any module; `lingxia::host!` registers them all, starts the dev
//! session under `lingxia dev`, and exports the entrypoint each platform SDK calls.

lingxia::host!(AppHostAddon);

struct AppHostAddon;

impl lingxia::HostAddon for AppHostAddon {}

lingxia::route_defaults!(prefix = "hello");

#[derive(serde::Deserialize)]
struct Greeting {
    name: String,
    count: u32,
}

/// The home page calls this as `native.hello.greet({ name, count })`.
#[lingxia::native]
fn greet(input: Greeting) -> String {
    format!("Hello, {}! Greeting number {}.", input.name, input.count)
}

#[cfg(test)]
mod tests {
    #[tokio::test(flavor = "multi_thread")]
    async fn greets_by_name() {
        let host = lingxia::test_host!();
        let text: String = host
            .call("hello.greet", serde_json::json!({ "name": "Ada", "count": 2 }))
            .await
            .unwrap();
        assert_eq!(text, "Hello, Ada! Greeting number 2.");
    }
}
