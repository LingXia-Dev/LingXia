//! WebGPU command streams: whatever the bytes, decoding loses the device or succeeds, never
//! panics. Input: a little-endian word count, the words, then the arena.
#![no_main]

use lingxia_view::webgpu::stream::{Ids, KindTable, decode_all, words_of};
use lingxia_view::webgpu::generated::KINDS;

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Some((count, rest)) = data.split_first_chunk::<4>() else {
        return;
    };
    let bytes = (u32::from_le_bytes(*count) as usize).min(rest.len() / 4) * 4;
    let (words, arena) = rest.split_at(bytes);
    let words = words_of(words);
    // A table with a live object of every kind, so commands reach past their id checks.
    let mut ids = KindTable::default();
    for id in 1..=64u32 {
        ids.create(id, (id as usize % KINDS.len()) as u8);
    }
    let _ = decode_all(&words, arena, &mut ids);
});
