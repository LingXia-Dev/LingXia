//! The Rust -> ArkTS callback channel: one ThreadSafe Function every HarmonyOS
//! layer calls through, set up by the N-API init before the runtime boots.

/// A call into ArkTS that could not be queued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArkTsCallError(pub String);

impl std::fmt::Display for ArkTsCallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ArkTsCallError {}

fn encode_string_callback(name: &str, args: &[&str]) -> Result<String, serde_json::Error> {
    let mut payload = Vec::with_capacity(args.len() + 1);
    payload.push(name);
    payload.extend_from_slice(args);
    serde_json::to_string(&payload)
}

#[cfg(all(target_os = "linux", target_env = "ohos"))]
mod channel {
    use super::{ArkTsCallError, encode_string_callback};
    use napi_ohos::Status;
    use napi_ohos::bindgen_prelude::Function;
    use napi_ohos::threadsafe_function::{ThreadsafeCallContext, ThreadsafeFunctionPriority};
    use std::sync::OnceLock;

    // Global ThreadSafe Function storage
    //
    // Node-API ThreadSafe Function limitation: napi_call_threadsafe_function() can only
    // pass a single void* data pointer. Encode the function name and arguments as one
    // JSON string array so arbitrary user strings cannot alter argument boundaries.
    // Store the actual ThreadsafeFunction type with correct parameters
    type TsfnType = napi_ohos::threadsafe_function::ThreadsafeFunction<
        String,
        napi_ohos::Unknown<'static>,
        String,
        napi_ohos::Status,
        false,
        false,
        200,
    >;
    static CALLBACK_TSFN: OnceLock<TsfnType> = OnceLock::new();

    /// Initialize the ThreadSafe Function for TSFN calls
    pub fn init(callback_function: Function<'static>) -> Result<(), String> {
        // Create ThreadSafe Function for the encoded callback payload.
        let tsfn = callback_function
            .build_threadsafe_function::<String>()
            .callee_handled::<false>()
            .max_queue_size::<200>()
            .build_callback(|ctx: ThreadsafeCallContext<String>| {
                let data = ctx.value;
                // Payloads can contain page HTML and bridge credentials.

                // Return the data string to ArkTS
                Ok(data)
            });

        let tsfn = match tsfn {
            Ok(tsfn) => {
                log::info!("ThreadSafe Function created successfully");
                tsfn
            }
            Err(e) => {
                log::error!("Failed to create threadsafe function: {:?}", e);
                return Err(format!("Failed to create threadsafe function: {:?}", e));
            }
        };

        // Store the ThreadSafe Function globally
        if CALLBACK_TSFN.set(tsfn).is_err() {
            log::error!("ThreadSafe Function already set");
            return Err("ThreadSafe Function already set".to_string());
        }

        Ok(())
    }

    /// Calls the ArkTS function `name` through the callback channel.
    pub fn call_arkts(name: &str, args: &[&str]) -> Result<(), ArkTsCallError> {
        let tsfn = CALLBACK_TSFN.get().ok_or_else(|| {
            log::error!("TSFN not initialized");
            ArkTsCallError("No callback".to_string())
        })?;

        let data = encode_string_callback(name, args).map_err(|err| {
            ArkTsCallError(format!("Failed to encode ArkTS callback payload: {err}"))
        })?;

        // Match `lingxia_view_harmony::post_main` (`napi_priority_immediate`) so ArkTS callbacks
        // such as `overlayOpen` do not starve behind native main-thread tasks while staying FIFO.
        match tsfn.call_with_priority(data, ThreadsafeFunctionPriority::Immediate) {
            Status::Ok => Ok(()),
            status => {
                log::error!("TSFN call failed for {}: {:?}", name, status);
                Err(ArkTsCallError("TSFN call failed".to_string()))
            }
        }
    }
}
#[cfg(all(target_os = "linux", target_env = "ohos"))]
pub use channel::{call_arkts, init};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_payload_preserves_arbitrary_argument_boundaries() {
        let encoded = encode_string_callback(
            "showModal",
            &["Delete a|b?", "100%7C", "quote: \" and newline:\n", "42"],
        )
        .expect("callback payload should serialize");
        let decoded: Vec<String> =
            serde_json::from_str(&encoded).expect("callback payload should deserialize");

        assert_eq!(
            decoded,
            [
                "showModal",
                "Delete a|b?",
                "100%7C",
                "quote: \" and newline:\n",
                "42",
            ]
        );
    }

    #[test]
    fn callback_payload_without_arguments_has_only_the_function_name() {
        let encoded =
            encode_string_callback("exitApp", &[]).expect("callback payload should serialize");
        assert_eq!(encoded, r#"["exitApp"]"#);
    }
}
