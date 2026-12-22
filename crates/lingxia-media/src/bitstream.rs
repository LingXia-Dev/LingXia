//! Picture size from an H.264 / H.265 sequence parameter set, and the sample rate and channels
//! of an AAC stream, for decoders whose output does not report them.

use lingxia_platform::traits::stream_decoder::{VideoCodec, VideoFormat, VideoStreamConfig};

/// How a stream's video packets are framed, as its `configure_video` said.
#[derive(Clone, Copy)]
pub struct Bitstream {
    codec: VideoCodec,
    format: VideoFormat,
    nal_length_size: usize,
}

impl Default for Bitstream {
    fn default() -> Self {
        Self {
            codec: VideoCodec::H264,
            format: VideoFormat::AnnexB,
            nal_length_size: 4,
        }
    }
}

impl Bitstream {
    pub fn of(config: &VideoStreamConfig) -> Self {
        Self {
            codec: config.codec,
            format: config.format,
            nal_length_size: usize::from(config.nal_length_size.unwrap_or(4).clamp(1, 4)),
        }
    }

    /// Picture size from the last in-band SPS of `data`, if it carries one.
    pub fn picture_size(&self, data: &[u8]) -> Option<[u16; 2]> {
        let mut size = None;
        let mut visit = |nal: &[u8]| {
            let is_sps = match self.codec {
                VideoCodec::H264 => nal.first().is_some_and(|&b| b & 0x1F == 7),
                VideoCodec::H265 => nal.first().is_some_and(|&b| (b >> 1) & 0x3F == 33),
            };
            if is_sps && let Some(parsed) = sps_picture_size(self.codec, nal) {
                size = Some(parsed);
            }
        };
        match self.format {
            VideoFormat::AnnexB => for_each_annex_b_nal(data, &mut visit),
            VideoFormat::Avcc => {
                let mut rest = data;
                while rest.len() > self.nal_length_size {
                    let (len_bytes, tail) = rest.split_at(self.nal_length_size);
                    let len = len_bytes
                        .iter()
                        .fold(0usize, |acc, b| (acc << 8) | usize::from(*b));
                    if len > tail.len() {
                        break;
                    }
                    visit(&tail[..len]);
                    rest = &tail[len..];
                }
            }
        }
        size
    }
}

fn for_each_annex_b_nal(data: &[u8], visit: &mut impl FnMut(&[u8])) {
    let mut start = None;
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            if let Some(s) = start {
                let mut end = i;
                while end > s && data[end - 1] == 0 {
                    end -= 1;
                }
                visit(&data[s..end]);
            }
            i += 3;
            start = Some(i);
        } else {
            i += 1;
        }
    }
    if let Some(s) = start
        && s < data.len()
    {
        visit(&data[s..]);
    }
}

pub fn strip_start_code(raw: &[u8]) -> &[u8] {
    raw.strip_prefix(&[0, 0, 0, 1])
        .or_else(|| raw.strip_prefix(&[0, 0, 1]))
        .unwrap_or(raw)
}

/// Cropped picture size of an SPS NAL unit (header included).
pub fn sps_picture_size(codec: VideoCodec, nal: &[u8]) -> Option<[u16; 2]> {
    let header = match codec {
        VideoCodec::H264 => 1,
        VideoCodec::H265 => 2,
    };
    let rbsp: Vec<u8> = {
        let mut out = Vec::with_capacity(nal.len());
        let mut zeros = 0;
        for &b in nal.get(header..)? {
            if zeros >= 2 && b == 3 {
                zeros = 0;
                continue;
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
            out.push(b);
        }
        out
    };
    let mut r = BitReader {
        data: &rbsp,
        pos: 0,
    };
    let (width, height) = match codec {
        VideoCodec::H264 => h264_sps_size(&mut r)?,
        VideoCodec::H265 => h265_sps_size(&mut r)?,
    };
    let width = u16::try_from(width).ok().filter(|w| *w > 0)?;
    let height = u16::try_from(height).ok().filter(|h| *h > 0)?;
    Some([width, height])
}

fn h264_sps_size(r: &mut BitReader) -> Option<(u64, u64)> {
    let profile_idc = r.bits(8)?;
    r.skip(16)?; // constraint flags, level_idc
    r.ue()?; // seq_parameter_set_id
    let mut chroma_format_idc = 1;
    let mut separate_colour_plane = false;
    if matches!(
        profile_idc,
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135
    ) {
        chroma_format_idc = r.ue()?;
        if chroma_format_idc == 3 {
            separate_colour_plane = r.bit()?;
        }
        r.ue()?; // bit_depth_luma_minus8
        r.ue()?; // bit_depth_chroma_minus8
        r.skip(1)?; // qpprime_y_zero_transform_bypass_flag
        if r.bit()? {
            let lists = if chroma_format_idc == 3 { 12 } else { 8 };
            for i in 0..lists {
                if r.bit()? {
                    r.skip_scaling_list(if i < 6 { 16 } else { 64 })?;
                }
            }
        }
    }
    r.ue()?; // log2_max_frame_num_minus4
    match r.ue()? {
        0 => {
            r.ue()?; // log2_max_pic_order_cnt_lsb_minus4
        }
        1 => {
            r.skip(1)?; // delta_pic_order_always_zero_flag
            r.se()?; // offset_for_non_ref_pic
            r.se()?; // offset_for_top_to_bottom_field
            for _ in 0..r.ue()? {
                r.se()?;
            }
        }
        _ => {}
    }
    r.ue()?; // max_num_ref_frames
    r.skip(1)?; // gaps_in_frame_num_value_allowed_flag
    let width_mbs = u64::from(r.ue()?) + 1;
    let height_map_units = u64::from(r.ue()?) + 1;
    let frame_mbs_only = r.bit()?;
    if !frame_mbs_only {
        r.skip(1)?; // mb_adaptive_frame_field_flag
    }
    r.skip(1)?; // direct_8x8_inference_flag
    let field_factor = if frame_mbs_only { 1 } else { 2 };
    let width = width_mbs * 16;
    let height = field_factor * height_map_units * 16;
    if !r.bit()? {
        return Some((width, height));
    }
    let [left, right, top, bottom] = [r.ue()?, r.ue()?, r.ue()?, r.ue()?].map(u64::from);
    let (unit_x, unit_y) = if separate_colour_plane || chroma_format_idc == 0 {
        (1, field_factor)
    } else {
        let sub_width = if chroma_format_idc == 3 { 1 } else { 2 };
        let sub_height = if chroma_format_idc == 1 { 2 } else { 1 };
        (sub_width, sub_height * field_factor)
    };
    Some((
        width.checked_sub(unit_x * (left + right))?,
        height.checked_sub(unit_y * (top + bottom))?,
    ))
}

fn h265_sps_size(r: &mut BitReader) -> Option<(u64, u64)> {
    r.skip(4)?; // sps_video_parameter_set_id
    let max_sub_layers_minus1 = r.bits(3)?;
    r.skip(1)?; // sps_temporal_id_nesting_flag
    // profile_tier_level: general profile (88 bits) + general_level_idc.
    r.skip(96)?;
    let mut sub_layers = Vec::with_capacity(max_sub_layers_minus1 as usize);
    for _ in 0..max_sub_layers_minus1 {
        sub_layers.push((r.bit()?, r.bit()?));
    }
    if max_sub_layers_minus1 > 0 {
        r.skip(2 * (8 - max_sub_layers_minus1))?;
    }
    for (profile_present, level_present) in sub_layers {
        if profile_present {
            r.skip(88)?;
        }
        if level_present {
            r.skip(8)?;
        }
    }
    r.ue()?; // sps_seq_parameter_set_id
    let chroma_format_idc = r.ue()?;
    let separate_colour_plane = chroma_format_idc == 3 && r.bit()?;
    let width = u64::from(r.ue()?);
    let height = u64::from(r.ue()?);
    if !r.bit()? {
        return Some((width, height));
    }
    let [left, right, top, bottom] = [r.ue()?, r.ue()?, r.ue()?, r.ue()?].map(u64::from);
    let (sub_width, sub_height) = match (separate_colour_plane, chroma_format_idc) {
        (false, 1) => (2, 2),
        (false, 2) => (2, 1),
        _ => (1, 1),
    };
    Some((
        width.checked_sub(sub_width * (left + right))?,
        height.checked_sub(sub_height * (top + bottom))?,
    ))
}

/// The sample rate and channel count an AAC stream's own headers declare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AacFormat {
    pub sample_rate: u32,
    pub channels: u8,
}

const AAC_SAMPLE_RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

/// Channels of an MPEG-4 channel configuration; 0 (layout in a program config element) is unknown.
fn aac_channels(config: u32) -> Option<u8> {
    match config {
        1..=6 => Some(config as u8),
        7 => Some(8),
        _ => None,
    }
}

impl AacFormat {
    /// From an ISO 14496-3 `AudioSpecificConfig`.
    pub fn from_asc(asc: &[u8]) -> Option<Self> {
        let mut reader = BitReader { data: asc, pos: 0 };
        if reader.bits(5)? == 31 {
            reader.skip(6)?;
        }
        let index = reader.bits(4)?;
        let sample_rate = if index == 15 {
            reader.bits(24)?
        } else {
            *AAC_SAMPLE_RATES.get(index as usize)?
        };
        let channels = aac_channels(reader.bits(4)?)?;
        (sample_rate > 0).then_some(Self {
            sample_rate,
            channels,
        })
    }

    /// From the ADTS header that starts `frame`.
    pub fn from_adts(frame: &[u8]) -> Option<Self> {
        if frame.len() < 7 || frame[0] != 0xFF || frame[1] & 0xF6 != 0xF0 {
            return None;
        }
        let sample_rate = *AAC_SAMPLE_RATES.get(usize::from((frame[2] >> 2) & 0x0F))?;
        let channels = aac_channels(u32::from(((frame[2] & 0x01) << 2) | (frame[3] >> 6)))?;
        Some(Self {
            sample_rate,
            channels,
        })
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl BitReader<'_> {
    fn bit(&mut self) -> Option<bool> {
        let byte = *self.data.get(self.pos / 8)?;
        let bit = (byte >> (7 - self.pos % 8)) & 1;
        self.pos += 1;
        Some(bit == 1)
    }

    fn bits(&mut self, n: u32) -> Option<u32> {
        (0..n).try_fold(0u32, |acc, _| Some((acc << 1) | u32::from(self.bit()?)))
    }

    fn skip(&mut self, n: u32) -> Option<()> {
        let end = self.pos + n as usize;
        (end <= self.data.len() * 8).then(|| self.pos = end)
    }

    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while !self.bit()? {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some(((1u64 << zeros) - 1 + u64::from(self.bits(zeros)?)) as u32)
    }

    fn se(&mut self) -> Option<i32> {
        let k = self.ue()?;
        Some(if k % 2 == 1 {
            k.div_ceil(2) as i32
        } else {
            -((k / 2) as i32)
        })
    }

    fn skip_scaling_list(&mut self, size: usize) -> Option<()> {
        let (mut last, mut next) = (8i64, 8i64);
        for _ in 0..size {
            if next != 0 {
                next = (last + i64::from(self.se()?)).rem_euclid(256);
            }
            if next != 0 {
                last = next;
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn reads_the_cropped_size_of_h264_and_h265_streams() {
        let cases = [
            // The showcase's own clips.
            (
                VideoCodec::H264,
                "674d401eeca05017fcb80880000003008000001e078b16cb",
                [640, 360],
            ),
            (
                VideoCodec::H264,
                "674d401feca02802dd8088000003000800000301e078c18cb0",
                [1280, 720],
            ),
            // 1080p is coded 1088 high and cropped, in 4:2:0 and in 4:4:4 (scaling-list profile).
            (
                VideoCodec::H264,
                "67640028acd940780227e5c044000003000400000300083c60c658",
                [1920, 1080],
            ),
            (
                VideoCodec::H264,
                "67f40028919b280f0044fc4e022000000300200000030041e30632c0",
                [1920, 1080],
            ),
            (
                VideoCodec::H265,
                "420101016000000300900000030000030078a003c08010e596566924caf016808000000300800000030084",
                [1920, 1080],
            ),
            (
                VideoCodec::H265,
                "4201010408000003009e0800000300007890007810021cb2cacd24995e02dc080800100000030010000003001080",
                [1920, 1080],
            ),
            (
                VideoCodec::H265,
                "4201010408000003009e0800000300005d9000501005a2cb2b349265780b702020004000000300400000030042",
                [1280, 720],
            ),
        ];
        for (codec, sps, size) in cases {
            assert_eq!(sps_picture_size(codec, &hex(sps)), Some(size), "{sps}");
        }
    }

    #[test]
    fn finds_an_in_band_sps_in_annex_b_and_length_prefixed_packets() {
        let sps = hex("674d401feca02802dd8088000003000800000301e078c18cb0");
        let idr = [0x65, 0x88, 0x84, 0x00];
        let annex_b = [&[0, 0, 0, 1][..], &sps, &[0, 0, 1], &idr].concat();
        assert_eq!(
            Bitstream::default().picture_size(&annex_b),
            Some([1280, 720])
        );

        let avcc = Bitstream {
            format: VideoFormat::Avcc,
            ..Bitstream::default()
        };
        let packet = [
            &(sps.len() as u32).to_be_bytes()[..],
            &sps,
            &(idr.len() as u32).to_be_bytes(),
            &idr,
        ]
        .concat();
        assert_eq!(avcc.picture_size(&packet), Some([1280, 720]));
        assert_eq!(avcc.picture_size(&idr), None);
    }

    #[test]
    fn rejects_truncated_and_malformed_input() {
        let sps = hex("67640028acd940780227e5c044000003000400000300083c60c658");
        for len in 0..sps.len() - 4 {
            let _ = sps_picture_size(VideoCodec::H264, &sps[..len]);
        }
        assert_eq!(
            sps_picture_size(VideoCodec::H264, &[0x67, 0, 0, 0, 0, 0, 0, 0]),
            None
        );
        let avcc = Bitstream {
            format: VideoFormat::Avcc,
            ..Bitstream::default()
        };
        assert_eq!(avcc.picture_size(&[0xff, 0xff, 0xff, 0xff, 0x67]), None);
    }

    #[test]
    fn reads_aac_rate_and_channels_from_asc_and_adts() {
        let stereo_44k = AacFormat {
            sample_rate: 44100,
            channels: 2,
        };
        // AAC-LC 44.1 kHz stereo; the same with an explicit 24-bit rate; HE-AAC (escape object type).
        assert_eq!(AacFormat::from_asc(&[0x12, 0x10]), Some(stereo_44k));
        assert_eq!(
            AacFormat::from_asc(&[0x17, 0x80, 0x56, 0x22, 0x10]),
            Some(stereo_44k)
        );
        assert_eq!(
            AacFormat::from_asc(&[0x15, 0x88]),
            Some(AacFormat {
                sample_rate: 8000,
                channels: 1,
            })
        );
        // A program-config-element layout is not a channel count.
        assert_eq!(AacFormat::from_asc(&[0x12, 0x00]), None);
        assert_eq!(
            AacFormat::from_adts(&[0xFF, 0xF1, 0x50, 0x80, 0x2E, 0x7F, 0xFC]),
            Some(stereo_44k)
        );
        assert_eq!(
            AacFormat::from_adts(&[0xFF, 0xF1, 0x6C, 0x40, 0x2E, 0x7F, 0xFC]),
            Some(AacFormat {
                sample_rate: 8000,
                channels: 1,
            })
        );
        assert_eq!(AacFormat::from_adts(&[0x12, 0x10, 0, 0, 0, 0, 0]), None);
    }
}
