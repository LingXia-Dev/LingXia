//! `decodeAudioData`: wav, ogg/Vorbis, mp3 and flac through symphonia, resampled to the context's
//! rate and kept as interleaved 16-bit, off the View worker.
use super::render::{BufferData, Samples};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const FORMATS: &str = "wav, ogg (Vorbis), mp3 and flac";

/// Decodes `bytes` to a buffer at `rate`. More than two channels mix down to stereo.
pub fn decode(bytes: Vec<u8>, rate: f64) -> Result<BufferData, String> {
    let unsupported = || format!("the audio could not be decoded; supported formats are {FORMATS}");
    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let probed = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            source,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| unsupported())?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(unsupported)?;
    let track_id = track.id;
    let source_rate = track.codec_params.sample_rate.ok_or_else(unsupported)? as f64;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| unsupported())?;
    let mut planes: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
    let mut channels = 0usize;
    let mut buffer: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(_) if channels > 0 => break,
            Err(_) => return Err(unsupported()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // A damaged packet is skipped, as browsers do.
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) if channels > 0 => break,
            Err(_) => return Err(unsupported()),
        };
        let spec = *decoded.spec();
        let count = spec.channels.count();
        if count == 0 {
            continue;
        }
        channels = channels.max(count.min(2));
        let samples =
            buffer.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
        if samples.capacity() < decoded.capacity() * count {
            *samples = SampleBuffer::new(decoded.capacity() as u64, spec);
        }
        samples.copy_interleaved_ref(decoded);
        let data = samples.samples();
        for frame in data.chunks_exact(count) {
            match count {
                1 => planes[0].push(frame[0]),
                2 => {
                    planes[0].push(frame[0]);
                    planes[1].push(frame[1]);
                }
                // Front left and right carry the rest at half weight.
                _ => {
                    let rest: f32 = frame[2..].iter().sum::<f32>() * 0.5 / (count - 2) as f32;
                    planes[0].push(frame[0] + rest);
                    planes[1].push(frame[1] + rest);
                }
            }
        }
    }
    if channels == 0 || planes[0].is_empty() {
        return Err(unsupported());
    }
    let planes: Vec<Vec<f32>> = planes
        .into_iter()
        .take(channels)
        .map(|p| resample(&p, source_rate, rate))
        .collect();
    let length = planes[0].len();
    let mut interleaved = Vec::with_capacity(length * channels);
    for i in 0..length {
        for plane in &planes {
            interleaved.push((plane[i].clamp(-1.0, 1.0) * 32767.0).round() as i16);
        }
    }
    Ok(BufferData {
        rate,
        length,
        channels,
        samples: Samples::I16(interleaved.into_boxed_slice()),
    })
}

/// Windowed-sinc resampling (Lanczos, 8 taps); a no-op at the same rate.
pub fn resample(input: &[f32], from: f64, to: f64) -> Vec<f32> {
    if (from - to).abs() < 0.5 || input.is_empty() {
        return input.to_vec();
    }
    const A: f64 = 4.0;
    let ratio = to / from;
    let length = ((input.len() as f64) * ratio).round().max(1.0) as usize;
    // Downsampling widens the kernel so it also filters.
    let scale = ratio.min(1.0);
    let radius = (A / scale).ceil() as isize;
    let lanczos = |x: f64| {
        if x == 0.0 {
            1.0
        } else if x.abs() >= A {
            0.0
        } else {
            let px = std::f64::consts::PI * x;
            A * px.sin() * (px / A).sin() / (px * px)
        }
    };
    (0..length)
        .map(|j| {
            let center = j as f64 / ratio;
            let base = center.floor() as isize;
            let (mut sum, mut weight) = (0.0, 0.0);
            for k in base - radius + 1..=base + radius {
                if k < 0 || k as usize >= input.len() {
                    continue;
                }
                let w = lanczos((center - k as f64) * scale);
                sum += input[k as usize] as f64 * w;
                weight += w;
            }
            if weight == 0.0 {
                0.0
            } else {
                (sum / weight) as f32
            }
        })
        .collect()
}
