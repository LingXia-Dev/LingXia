//! The Java half of a `<video>` player, `com.lingxia.view.GpuVideo`: transport, props, status and
//! renditions, shared by the GPU's texture players and the CPU renderer's layer players.
use jni::objects::{Global, JClass, JDoubleArray, JObject, JString};
use jni::{Env, JValue, JavaVM, jni_sig, jni_str};
use lingxia_view::scene::image::Fit;
use lingxia_view::scene::video::{Settings, Status, VideoError, VideoOp};
use std::sync::OnceLock;

static CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();

/// Resolves `GpuVideo` on a Java thread, where app classes are visible; false without it.
pub(crate) fn register(env: &mut Env) -> bool {
    if CLASS.get().is_some() {
        return true;
    }
    let Ok(class) = env.find_class(jni_str!("com/lingxia/view/GpuVideo")) else {
        env.exception_clear();
        return false;
    };
    env.new_global_ref(&class)
        .is_ok_and(|class| CLASS.set(class).is_ok())
}

pub(crate) fn class() -> Result<&'static Global<JClass<'static>>, String> {
    CLASS.get().ok_or_else(|| "GpuVideo: not registered".into())
}

pub(crate) fn java<T>(work: impl FnOnce(&mut Env) -> jni::errors::Result<T>) -> Result<T, String> {
    JavaVM::singleton()
        .and_then(|vm| vm.attach_current_thread(|env| work(env)))
        .map_err(|e| format!("GpuVideo: {e}"))
}

pub(crate) type Handle = Global<JObject<'static>>;

/// A prop's op name and its value in the props.
type Op = (&'static str, fn(&Settings) -> f64);

/// The page's props changed: only the fields that differ from `previous` apply.
pub(crate) fn apply(player: &Handle, settings: &Settings, previous: Option<&Settings>) {
    let changed =
        |field: fn(&Settings) -> f64| previous.is_none_or(|p| field(p) != field(settings));
    let ops: [Op; 5] = [
        ("loop", |s| s.looped as u8 as f64),
        ("rate", |s| s.rate as f64),
        ("volume", |s| s.volume as f64),
        ("muted", |s| s.muted as u8 as f64),
        ("paused", |s| s.paused as u8 as f64),
    ];
    for (op, field) in ops {
        if changed(field) {
            let (op, value) = match op {
                "paused" if settings.paused => ("pause", 0.0),
                "paused" => ("play", 0.0),
                _ => (op, field(settings)),
            };
            if let Err(error) = send(player, op, value) {
                log::warn!("GpuVideo apply {op}: {error}");
            }
        }
    }
}

pub(crate) fn command(player: &Handle, op: &VideoOp) -> Result<(), VideoError> {
    let (op, value) = match *op {
        VideoOp::Play => ("play", 0.0),
        VideoOp::Pause => ("pause", 0.0),
        VideoOp::Seek(seconds) => ("seek", seconds),
        VideoOp::SetMuted(muted) => ("muted", muted as u8 as f64),
        VideoOp::SetVolume(volume) => ("volume", volume as f64),
        VideoOp::SetRate(rate) => ("rate", rate as f64),
        // The registry reopens the source and switches files.
        VideoOp::Retry | VideoOp::SetQuality(_) => return Ok(()),
    };
    send(player, op, value).map_err(|error| VideoError::new("VIDEO_NO_PLAYER", error))
}

pub(crate) fn set_quality(player: &Handle, label: Option<&str>) -> Result<(), VideoError> {
    let height = match label {
        None => 0.0,
        Some(label) => label
            .strip_suffix('p')
            .and_then(|h| h.parse::<f64>().ok())
            .ok_or_else(|| VideoError::new("VIDEO_SOURCE", format!("no rendition {label}")))?,
    };
    send(player, "quality", height).map_err(|error| VideoError::new("VIDEO_NO_PLAYER", error))
}

/// Media3's viewport keeps the smallest track that fills the box, which is the same cap as
/// `auto_cap` for a contained picture; the fit is not passed. `sent` is the box last sent.
pub(crate) fn viewport(player: &Handle, sent: &mut [u32; 2], px: [f32; 2], fit: Fit) {
    let view = px.map(|v| v.round().max(0.0) as u32);
    if view == *sent {
        return;
    }
    *sent = view;
    // Device checks read this against the track Media3 picks: below a covering rendition
    // with this viewport is its bandwidth estimate, not the cap. A web view's box picks no track.
    if fit != Fit::Natural {
        log::info!(target: "lingxia_view", "video auto viewport {}x{} px", view[0], view[1]);
    }
    let result = java(|env| {
        env.call_method(
            &**player,
            jni_str!("viewport"),
            jni_sig!("(II)V"),
            &[JValue::Int(view[0] as i32), JValue::Int(view[1] as i32)],
        )
        .map(drop)
    });
    if let Err(error) = result {
        log::warn!(target: "lingxia_view", "video viewport: {error}");
    }
}

pub(crate) fn status(player: &Handle) -> Status {
    let mut values = [0f64; 12];
    let read = java(|env| {
        let array = env
            .call_method(&**player, jni_str!("status"), jni_sig!("()[D"), &[])?
            .l()?;
        let array = env.cast_local::<JDoubleArray>(array)?;
        array.get_region(env, 0, &mut values)?;
        let error = env
            .call_method(
                &**player,
                jni_str!("error"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        if error.is_null() {
            return Ok(None);
        }
        let error = env.cast_local::<JString>(error)?;
        Ok(Some(error.try_to_string(env)?))
    });
    let error = match read {
        Ok(error) => error,
        Err(error) => {
            return Status {
                error: Some(VideoError::new("VIDEO_NO_PLAYER", error)),
                ..Status::default()
            };
        }
    };
    let [
        time,
        duration,
        paused,
        ended,
        buffering,
        buffered,
        rate,
        volume,
        muted,
        seeking,
        _ready,
        seekable,
    ] = values;
    Status {
        current_time: time,
        duration: (duration > 0.0).then_some(duration),
        paused: paused != 0.0,
        ended: ended != 0.0,
        buffering: buffering != 0.0,
        seeking: seeking != 0.0,
        seekable: (seekable >= 0.0).then_some(seekable != 0.0),
        buffered_ahead: buffered,
        playback_rate: rate as f32,
        volume: volume as f32,
        muted: muted != 0.0,
        error: error.map(|message| VideoError::from_message(&message)),
        ..Status::default()
    }
}

/// An adaptive stream's renditions by label, once its manifest is read.
pub(crate) fn renditions(player: &Handle) -> Vec<String> {
    java(|env| {
        let text = env
            .call_method(
                &**player,
                jni_str!("qualities"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        if text.is_null() {
            return Ok(String::new());
        }
        env.cast_local::<JString>(text)?.try_to_string(env)
    })
    .map(|text| {
        text.split(',')
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    })
    .unwrap_or_default()
}

pub(crate) fn send(player: &Handle, op: &str, value: f64) -> Result<(), String> {
    java(|env| {
        let op = env.new_string(op)?;
        env.call_method(
            &**player,
            jni_str!("command"),
            jni_sig!("(Ljava/lang/String;D)V"),
            &[JValue::Object(&op), JValue::Double(value)],
        )
        .map(drop)
    })
}

pub(crate) fn close(player: &Handle) {
    let _ = java(|env| {
        env.call_method(&**player, jni_str!("close"), jni_sig!("()V"), &[])
            .map(drop)
    });
}

/// `GpuVideo.layerPicture`: a layer player's picture size once its layer shows a frame.
pub(crate) fn layer_picture(player: &Handle) -> Option<[u16; 2]> {
    let packed = java(|env| {
        env.call_method(&**player, jni_str!("layerPicture"), jni_sig!("()J"), &[])?
            .j()
    })
    .ok()?;
    let (width, height) = ((packed >> 32) as u32, packed as u32);
    (width > 0 && height > 0).then(|| [width.min(65535) as u16, height.min(65535) as u16])
}

/// Opens a layer player: ExoPlayer renders into a SurfaceView the page places under itself.
pub(crate) fn open_layer(source: &str, layer: u64) -> Result<Handle, String> {
    let class = class()?;
    java(|env| {
        let source = env.new_string(source)?;
        let player = env
            .call_static_method(
                class,
                jni_str!("openLayer"),
                jni_sig!("(Ljava/lang/String;J)Lcom/lingxia/view/GpuVideo;"),
                &[JValue::Object(&source), JValue::Long(layer as i64)],
            )?
            .l()?;
        env.new_global_ref(&player)
    })
}
