//! ITU-T G.711 A-law and u-law to 16-bit signed little-endian PCM decoding.
//!
//! Decoding G.711 once in Rust lets every platform video backend accept only PCM and AAC.

const ALAW_TABLE: [i16; 256] = build_alaw_table();
const ULAW_TABLE: [i16; 256] = build_ulaw_table();

const fn build_alaw_table() -> [i16; 256] {
    let mut table = [0i16; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut a = (i as u8) ^ 0x55;
        let mut t = ((a & 0x0f) as i32) << 4;
        let seg = ((a & 0x70) >> 4) as i32;
        if seg == 0 {
            t += 8;
        } else if seg == 1 {
            t += 0x108;
        } else {
            t += 0x108;
            t <<= seg - 1;
        }
        a &= 0x80;
        table[i] = if a != 0 { t as i16 } else { -(t as i16) };
        i += 1;
    }
    table
}

const fn build_ulaw_table() -> [i16; 256] {
    let mut table = [0i16; 256];
    let mut i = 0usize;
    while i < 256 {
        let u = !(i as u8);
        let mut t = (((u & 0x0f) as i32) << 3) + 0x84;
        t <<= ((u & 0x70) >> 4) as i32;
        table[i] = if (u & 0x80) != 0 {
            (0x84 - t) as i16
        } else {
            (t - 0x84) as i16
        };
        i += 1;
    }
    table
}

/// Decodes G.711 A-law bytes into 16-bit signed little-endian PCM bytes (`2 * input.len()`).
pub fn decode_alaw_to_pcm_s16le(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 2);
    for &byte in input {
        out.extend_from_slice(&ALAW_TABLE[byte as usize].to_le_bytes());
    }
    out
}

/// Decodes G.711 u-law bytes into 16-bit signed little-endian PCM bytes (`2 * input.len()`).
pub fn decode_ulaw_to_pcm_s16le(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 2);
    for &byte in input {
        out.extend_from_slice(&ULAW_TABLE[byte as usize].to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g711_silence_and_polarity_decode_cleanly() {
        // A-law silence is 0xD5 / 0x55; u-law silence is 0xFF / 0x7F.
        let alaw_pos = i16::from_le_bytes(decode_alaw_to_pcm_s16le(&[0xD5]).try_into().unwrap());
        let alaw_neg = i16::from_le_bytes(decode_alaw_to_pcm_s16le(&[0x55]).try_into().unwrap());
        assert_eq!(alaw_pos, 8);
        assert_eq!(alaw_neg, -8);

        let ulaw_pos = i16::from_le_bytes(decode_ulaw_to_pcm_s16le(&[0xFF]).try_into().unwrap());
        let ulaw_neg = i16::from_le_bytes(decode_ulaw_to_pcm_s16le(&[0x7F]).try_into().unwrap());
        assert_eq!(ulaw_pos, 0);
        assert_eq!(ulaw_neg, 0);

        let ulaw_peak = i16::from_le_bytes(decode_ulaw_to_pcm_s16le(&[0x00]).try_into().unwrap());
        assert_eq!(ulaw_peak, -32124);
    }
}
