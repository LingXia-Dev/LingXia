use crate::traits::stream_decoder::{NativeStreamDecoders, VideoStreamDecoderHandle};

use super::Platform;

use lingxia_error::Error;

// Only Harmony hands pushed streams to a platform decoder.
impl NativeStreamDecoders for Platform {
    fn create_stream_decoder(
        &self,
        _component_id: &str,
    ) -> Result<Box<dyn VideoStreamDecoderHandle>, Error> {
        Err(Error::not_supported(
            "create_stream_decoder is not supported on this platform",
        ))
    }
}
