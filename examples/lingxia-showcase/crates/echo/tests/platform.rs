//! An extension route reaches its platform side and gets its answer or its refusal back.

use lingxia::extension_platform::{self, PlatformFailure};
use lingxia_example_echo::EchoMessage;

#[tokio::test(flavor = "multi_thread")]
async fn a_route_calls_its_platform_side() {
    let host = lingxia::test_host!(lingxia_example_echo);
    let unsupported = host
        .call::<EchoMessage>("echo.shout", EchoMessage { text: "hi".into() })
        .await
        .unwrap_err();
    assert_eq!(unsupported.code(), "E_NOT_SUPPORTED", "{unsupported:?}");

    // Stands in for the platform module, answering off the calling thread as a UI thread would.
    extension_platform::handle("com.example.echo", |method, payload| async move {
        assert_eq!(method, "shout");
        let message: EchoMessage = serde_json::from_str(&payload).unwrap();
        if message.text == "never" {
            return std::future::pending().await;
        }
        tokio::task::spawn_blocking(move || {
            if message.text.is_empty() {
                return Err(PlatformFailure::new("EMPTY", "nothing to shout"));
            }
            let loud = EchoMessage {
                text: message.text.to_uppercase(),
            };
            Ok(serde_json::to_string(&loud).unwrap())
        })
        .await
        .unwrap()
    });
    let loud: EchoMessage = host
        .call("echo.shout", EchoMessage { text: "hi".into() })
        .await
        .unwrap();
    assert_eq!(loud.text, "HI");
    let refused = host
        .call::<EchoMessage>(
            "echo.shout",
            EchoMessage {
                text: String::new(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(
        (refused.code(), refused.message()),
        ("EMPTY", "nothing to shout")
    );
    let late = host
        .call::<EchoMessage>(
            "echo.hurry",
            EchoMessage {
                text: "never".into(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(
        (late.code(), late.message()),
        (
            "E_TIMEOUT",
            "com.example.echo.shout was not answered within 1s"
        )
    );
}
