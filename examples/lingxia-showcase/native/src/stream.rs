//! Built-in Rust pushed-stream providers (`"showcase.camera"` and `"showcase.camera.single"`)
//! for real-device verification of `page.videoStream(...)` + GPU `<video>` (`lx-stream://`).
//!
//! Demuxes the showcase's bundled `q360.mp4` (640×360) and `q720.mp4` (1280×720) H.264 tracks
//! into Annex-B access units and pushes them alongside G.711 A-law 8 kHz audio into `FrameSink`.

use lingxia::media::playback::{
    AudioCodec, AudioStreamConfig, FrameSink, StreamError, StreamMeta, StreamProvider,
    StreamSession, StreamStartRequest, StreamValue as Value, VideoCodec, VideoFormat, VideoFrame,
    VideoStreamConfig, register_stream_provider,
};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

static MP4_360: &[u8] = include_bytes!("../../lxapp/public/video/q360.mp4");
static MP4_720: &[u8] = include_bytes!("../../lxapp/public/video/q720.mp4");

struct ParsedClip {
    width: u16,
    height: u16,
    sps: Vec<u8>,
    pps: Vec<u8>,
    duration_ms: u64,
    samples: Vec<Sample>,
}

struct Sample {
    annex_b: Vec<u8>,
    dts_ms: u64,
    pts_ms: u64,
    keyframe: bool,
}

fn clip_360() -> &'static ParsedClip {
    static CLIP: OnceLock<ParsedClip> = OnceLock::new();
    CLIP.get_or_init(|| parse_mp4(MP4_360).expect("valid q360.mp4"))
}

fn clip_720() -> &'static ParsedClip {
    static CLIP: OnceLock<ParsedClip> = OnceLock::new();
    CLIP.get_or_init(|| parse_mp4(MP4_720).expect("valid q720.mp4"))
}

pub fn install() {
    let _ = register_stream_provider(Box::new(ShowcaseCameraProvider {
        provider_name: "showcase.camera",
        limit: Some(2),
    }));
    let _ = register_stream_provider(Box::new(ShowcaseCameraProvider {
        provider_name: "showcase.camera.single",
        limit: Some(1),
    }));
}

struct ShowcaseCameraProvider {
    provider_name: &'static str,
    limit: Option<usize>,
}

struct CameraSession {
    stopped: Arc<AtomicBool>,
}

impl StreamSession for CameraSession {
    fn stop(&self) -> Result<(), StreamError> {
        self.stopped.store(true, Ordering::Release);
        Ok(())
    }
}

impl StreamProvider for ShowcaseCameraProvider {
    fn name(&self) -> &'static str {
        self.provider_name
    }

    fn describe(&self, params: &Value) -> Result<StreamMeta, StreamError> {
        let mode = params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("live");
        let quality = params
            .get("quality")
            .and_then(Value::as_str)
            .unwrap_or("720p");
        if !matches!(quality, "720p" | "360p") {
            return Err(StreamError::new(format!(
                "unsupported showcase camera quality '{quality}'"
            )));
        }
        let clip = if quality == "360p" {
            clip_360()
        } else {
            clip_720()
        };
        let live = mode != "recording";
        Ok(StreamMeta {
            live,
            duration_ms: (!live).then_some(clip.duration_ms),
            supports_rate: false,
        })
    }

    fn max_sessions(&self) -> Option<usize> {
        self.limit
    }

    fn start(
        &self,
        req: StreamStartRequest,
        sink: FrameSink,
    ) -> Result<Box<dyn StreamSession>, StreamError> {
        let mode = req
            .params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("live")
            .to_owned();
        let quality = req
            .params
            .get("quality")
            .and_then(Value::as_str)
            .unwrap_or("720p")
            .to_owned();
        let live = mode != "recording";
        let start_pos = req.start_position_ms.unwrap_or(0);
        let stopped = Arc::new(AtomicBool::new(false));
        let stopped_bg = Arc::clone(&stopped);

        std::thread::Builder::new()
            .name(format!("showcase-cam-{quality}"))
            .spawn(move || {
                run_feed(quality == "360p", live, start_pos, sink, stopped_bg);
            })
            .map_err(|e| StreamError::new(format!("spawn failed: {e}")))?;

        Ok(Box::new(CameraSession { stopped }))
    }
}

fn run_feed(
    is_360p: bool,
    live: bool,
    start_position_ms: u64,
    sink: FrameSink,
    stopped: Arc<AtomicBool>,
) {
    let clip = if is_360p { clip_360() } else { clip_720() };
    if clip.samples.is_empty() {
        return;
    }
    if sink
        .configure_video(VideoStreamConfig {
            codec: VideoCodec::H264,
            format: VideoFormat::AnnexB,
            sps: clip.sps.clone(),
            pps: clip.pps.clone(),
            vps: Vec::new(),
            nal_length_size: Some(4),
            width: Some(clip.width),
            height: Some(clip.height),
        })
        .is_err()
    {
        return;
    }
    let _ = sink.configure_audio(AudioStreamConfig {
        codec: AudioCodec::PcmS16le,
        audio_specific_config: Vec::new(),
        sample_rate: Some(8000),
        channels: Some(1),
        aac_is_adts: false,
    });

    // Silent G.711 A-law frame (0xD5 = A-law zero amplitude, 20 ms @ 8 kHz = 160 samples).
    let g711_frame = [0xD5u8; 160];

    let start_index = if !live && start_position_ms > 0 {
        clip.samples
            .iter()
            .enumerate()
            .rev()
            .find(|(_, s)| s.keyframe && s.pts_ms <= start_position_ms)
            .map(|(idx, _)| idx)
            .unwrap_or(0)
    } else {
        0
    };
    let base_dts = clip.samples[start_index].dts_ms;
    let wall_start = Instant::now();
    let mut cycle_offset_ms = 0u64;
    let mut audio_sent_ms = 0u64;
    let mut first_cycle = true;

    loop {
        let begin = if first_cycle { start_index } else { 0 };
        let origin_dts = if first_cycle { base_dts } else { 0 };
        first_cycle = false;

        for sample in &clip.samples[begin..] {
            if stopped.load(Ordering::Acquire) || sink.is_closed() {
                return;
            }
            let rel_dts = cycle_offset_ms + sample.dts_ms.saturating_sub(origin_dts);
            let rel_pts = cycle_offset_ms + sample.pts_ms.saturating_sub(origin_dts);
            let target_time = Duration::from_millis(rel_dts);
            let elapsed = wall_start.elapsed();
            if target_time > elapsed {
                let wait = (target_time - elapsed).min(Duration::from_millis(25));
                std::thread::sleep(wait);
                if stopped.load(Ordering::Acquire) || sink.is_closed() {
                    return;
                }
            }
            if sink
                .push_video(VideoFrame {
                    data: sample.annex_b.clone(),
                    dts_ms: origin_dts + rel_dts,
                    pts_ms: origin_dts + rel_pts,
                    keyframe: sample.keyframe,
                })
                .is_err()
            {
                return;
            }
            while audio_sent_ms <= rel_dts {
                if sink
                    .push_g711_alaw(&g711_frame, origin_dts + audio_sent_ms, origin_dts + audio_sent_ms)
                    .is_err()
                {
                    return;
                }
                audio_sent_ms += 20;
            }
        }

        if !live {
            sink.report_ended();
            return;
        }
        cycle_offset_ms += clip.duration_ms.saturating_sub(if cycle_offset_ms == 0 { base_dts } else { 0 }).max(33);
    }
}

// ---------------------------------------------------------------------------
// Minimal pure-Rust ISO-BMFF MP4 H.264 sample parser
// ---------------------------------------------------------------------------

fn read_u16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

fn read_u32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn read_u64(b: &[u8], at: usize) -> u64 {
    u64::from_be_bytes([
        b[at], b[at + 1], b[at + 2], b[at + 3], b[at + 4], b[at + 5], b[at + 6], b[at + 7],
    ])
}

fn iter_boxes(buf: &[u8], mut f: impl FnMut(&[u8; 4], &[u8])) {
    let mut pos = 0usize;
    while pos + 8 <= buf.len() {
        let raw_sz = read_u32(buf, pos) as usize;
        let typ: [u8; 4] = [buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]];
        let (hdr, sz) = if raw_sz == 1 && pos + 16 <= buf.len() {
            (16, read_u64(buf, pos + 8) as usize)
        } else if raw_sz == 0 {
            (8, buf.len() - pos)
        } else {
            (8, raw_sz)
        };
        if sz < hdr || pos + sz > buf.len() {
            break;
        }
        f(&typ, &buf[pos + hdr..pos + sz]);
        pos += sz;
    }
}

fn parse_mp4(file: &[u8]) -> Option<ParsedClip> {
    let mut timescale = 1000u32;
    let mut duration_ticks = 0u64;
    let mut width = 0u16;
    let mut height = 0u16;
    let mut nal_len_size = 4usize;
    let mut sps = Vec::new();
    let mut pps = Vec::new();
    let mut stts: Vec<(u32, u32)> = Vec::new();
    let mut ctts: Vec<(u32, i32)> = Vec::new();
    let mut stss: HashSet<u32> = HashSet::new();
    let mut stsc: Vec<(u32, u32)> = Vec::new();
    let mut stsz: Vec<u32> = Vec::new();
    let mut stco: Vec<usize> = Vec::new();

    iter_boxes(file, |t, moov| {
        if t != b"moov" {
            return;
        }
        iter_boxes(moov, |t, trak| {
            if t != b"trak" {
                return;
            }
            iter_boxes(trak, |t, mdia| {
                if t != b"mdia" {
                    return;
                }
                iter_boxes(mdia, |t, body| match t {
                    b"mdhd" if body.len() >= 20 => {
                        if body[0] == 1 && body.len() >= 28 {
                            timescale = read_u32(body, 16).max(1);
                            duration_ticks = read_u64(body, 20);
                        } else {
                            timescale = read_u32(body, 12).max(1);
                            duration_ticks = u64::from(read_u32(body, 16));
                        }
                    }
                    b"minf" => {
                        iter_boxes(body, |t, stbl| {
                            if t != b"stbl" {
                                return;
                            }
                            iter_boxes(stbl, |t, b| match t {
                                b"stsd" if b.len() > 8 => {
                                    iter_boxes(&b[8..], |t, avc1| {
                                        if t == b"avc1" && avc1.len() >= 78 {
                                            width = read_u16(avc1, 24);
                                            height = read_u16(avc1, 26);
                                            iter_boxes(&avc1[78..], |t, avcc| {
                                                if t == b"avcC" && avcc.len() >= 8 {
                                                    nal_len_size = ((avcc[4] & 0x03) + 1) as usize;
                                                    let n_sps = (avcc[5] & 0x1F) as usize;
                                                    let mut p = 6usize;
                                                    for _ in 0..n_sps {
                                                        if p + 2 > avcc.len() {
                                                            break;
                                                        }
                                                        let l = read_u16(avcc, p) as usize;
                                                        p += 2;
                                                        if p + l <= avcc.len() && sps.is_empty() {
                                                            sps = avcc[p..p + l].to_vec();
                                                        }
                                                        p += l;
                                                    }
                                                    if p < avcc.len() {
                                                        let n_pps = avcc[p] as usize;
                                                        p += 1;
                                                        for _ in 0..n_pps {
                                                            if p + 2 > avcc.len() {
                                                                break;
                                                            }
                                                            let l = read_u16(avcc, p) as usize;
                                                            p += 2;
                                                            if p + l <= avcc.len() && pps.is_empty()
                                                            {
                                                                pps = avcc[p..p + l].to_vec();
                                                            }
                                                            p += l;
                                                        }
                                                    }
                                                }
                                            });
                                        }
                                    });
                                }
                                b"stts" if b.len() >= 8 => {
                                    let n = read_u32(b, 4) as usize;
                                    for i in 0..n {
                                        let o = 8 + i * 8;
                                        if o + 8 <= b.len() {
                                            stts.push((read_u32(b, o), read_u32(b, o + 4)));
                                        }
                                    }
                                }
                                b"ctts" if b.len() >= 8 => {
                                    let n = read_u32(b, 4) as usize;
                                    for i in 0..n {
                                        let o = 8 + i * 8;
                                        if o + 8 <= b.len() {
                                            ctts.push((read_u32(b, o), read_u32(b, o + 4) as i32));
                                        }
                                    }
                                }
                                b"stss" if b.len() >= 8 => {
                                    let n = read_u32(b, 4) as usize;
                                    for i in 0..n {
                                        let o = 8 + i * 4;
                                        if o + 4 <= b.len() {
                                            stss.insert(read_u32(b, o));
                                        }
                                    }
                                }
                                b"stsc" if b.len() >= 8 => {
                                    let n = read_u32(b, 4) as usize;
                                    for i in 0..n {
                                        let o = 8 + i * 12;
                                        if o + 12 <= b.len() {
                                            stsc.push((read_u32(b, o), read_u32(b, o + 4)));
                                        }
                                    }
                                }
                                b"stsz" if b.len() >= 12 => {
                                    let fixed = read_u32(b, 4);
                                    let n = read_u32(b, 8) as usize;
                                    if fixed != 0 {
                                        stsz.resize(n, fixed);
                                    } else {
                                        for i in 0..n {
                                            let o = 12 + i * 4;
                                            if o + 4 <= b.len() {
                                                stsz.push(read_u32(b, o));
                                            }
                                        }
                                    }
                                }
                                b"stco" if b.len() >= 8 => {
                                    let n = read_u32(b, 4) as usize;
                                    for i in 0..n {
                                        let o = 8 + i * 4;
                                        if o + 4 <= b.len() {
                                            stco.push(read_u32(b, o) as usize);
                                        }
                                    }
                                }
                                b"co64" if b.len() >= 8 => {
                                    let n = read_u32(b, 4) as usize;
                                    for i in 0..n {
                                        let o = 8 + i * 8;
                                        if o + 8 <= b.len() {
                                            stco.push(read_u64(b, o) as usize);
                                        }
                                    }
                                }
                                _ => {}
                            });
                        });
                    }
                    _ => {}
                });
            });
        });
    });

    if sps.is_empty() || pps.is_empty() || stsz.is_empty() || stco.is_empty() {
        return None;
    }

    let sample_count = stsz.len();
    let mut dts_ticks = Vec::with_capacity(sample_count);
    let mut cur_dts = 0u64;
    for (cnt, delta) in stts {
        for _ in 0..cnt {
            if dts_ticks.len() < sample_count {
                dts_ticks.push(cur_dts);
            }
            cur_dts += u64::from(delta);
        }
    }
    while dts_ticks.len() < sample_count {
        dts_ticks.push(cur_dts);
    }

    let mut ctts_offsets = Vec::with_capacity(sample_count);
    for (cnt, off) in ctts {
        for _ in 0..cnt {
            if ctts_offsets.len() < sample_count {
                ctts_offsets.push(i64::from(off));
            }
        }
    }
    ctts_offsets.resize(sample_count, 0);

    let mut samples = Vec::with_capacity(sample_count);
    let mut sample_idx = 0usize;
    for (chunk_zero, &chunk_offset) in stco.iter().enumerate() {
        let chunk_num = (chunk_zero + 1) as u32;
        let spc = stsc
            .iter()
            .rfind(|(first, _)| *first <= chunk_num)
            .map(|(_, count)| *count as usize)
            .unwrap_or(sample_count);
        let mut offset = chunk_offset;
        for _ in 0..spc {
            if sample_idx >= sample_count {
                break;
            }
            let sz = stsz[sample_idx] as usize;
            if offset + sz > file.len() {
                break;
            }
            let keyframe = if stss.is_empty() {
                sample_idx == 0
            } else {
                stss.contains(&((sample_idx + 1) as u32))
            };
            let mut annex_b = Vec::with_capacity(sz + 64);
            if keyframe {
                annex_b.extend_from_slice(&[0, 0, 0, 1]);
                annex_b.extend_from_slice(&sps);
                annex_b.extend_from_slice(&[0, 0, 0, 1]);
                annex_b.extend_from_slice(&pps);
            }
            let raw = &file[offset..offset + sz];
            let mut p = 0usize;
            while p + nal_len_size <= raw.len() {
                let mut l = 0usize;
                for &byte in &raw[p..p + nal_len_size] {
                    l = (l << 8) | (byte as usize);
                }
                p += nal_len_size;
                if l == 0 || p + l > raw.len() {
                    break;
                }
                annex_b.extend_from_slice(&[0, 0, 0, 1]);
                annex_b.extend_from_slice(&raw[p..p + l]);
                p += l;
            }

            let dts_ms = dts_ticks[sample_idx] * 1000 / u64::from(timescale);
            let pts_ticks = (dts_ticks[sample_idx] as i64 + ctts_offsets[sample_idx]).max(0) as u64;
            let pts_ms = pts_ticks * 1000 / u64::from(timescale);
            samples.push(Sample {
                annex_b,
                dts_ms,
                pts_ms,
                keyframe,
            });
            offset += sz;
            sample_idx += 1;
        }
    }

    let duration_ms = duration_ticks * 1000 / u64::from(timescale);
    Some(ParsedClip {
        width,
        height,
        sps,
        pps,
        duration_ms: duration_ms.max(1000),
        samples,
    })
}
