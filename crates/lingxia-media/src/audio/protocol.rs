//! Wire contract between the coordinator and each platform backend; the
//! types live with the backend trait.

pub use lingxia_platform::traits::audio::{
    AudioCommand as Command, AudioEvent as NativeEvent, SessionOutput,
};
