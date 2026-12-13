//! Logic state and View events between the lxapp's GPU types and the View's: moved, never serialized.
#[cfg(target_os = "android")]
use lingxia_view_android::lingxia_view;
#[cfg(any(target_os = "ios", target_os = "macos"))]
use lingxia_view_apple::lingxia_view;
#[cfg(target_env = "ohos")]
use lingxia_view_harmony::lingxia_view;
#[cfg(windows)]
use lingxia_view_windows::lingxia_view;

pub(crate) use lingxia_view::session::logic::ToLogic;
use lingxia_view::session::logic::{BridgeError, ToView};
use lingxia_view::session::state::{PatchOp, StateSignal, StateWrite};
use lxapp::{
    GpuBridgeError, GpuPatchOp, GpuStateSignal, GpuStateWrite, GpuViewEvent, GpuViewMessage,
};

pub(crate) fn page_orientation(
    orientation: lingxia_view::scene::video::Orientation,
) -> lxapp::PageOrientation {
    match orientation {
        lingxia_view::scene::video::Orientation::Landscape => lxapp::PageOrientation::Landscape,
        lingxia_view::scene::video::Orientation::Portrait => lxapp::PageOrientation::Portrait,
    }
}

pub(crate) fn to_view(write: GpuStateWrite) -> StateWrite {
    match write {
        GpuStateWrite::Snapshot { rev, state } => StateWrite::Snapshot { rev, state },
        GpuStateWrite::Patch { rev, ops, ack } => StateWrite::Patch {
            rev,
            ack,
            ops: ops
                .into_iter()
                .map(|op| match op {
                    GpuPatchOp::Add { path, value } => PatchOp::Add { path, value },
                    GpuPatchOp::Replace { path, value } => PatchOp::Replace { path, value },
                    GpuPatchOp::Remove { path } => PatchOp::Remove { path },
                })
                .collect(),
        },
    }
}

pub(crate) fn from_view(signal: StateSignal) -> GpuStateSignal {
    match signal {
        StateSignal::Acked(rev) => GpuStateSignal::Acked(rev),
        StateSignal::Resync => GpuStateSignal::Resync,
    }
}

pub(crate) fn event_from_view(message: ToLogic) -> GpuViewEvent {
    match message {
        ToLogic::Connected => GpuViewEvent::Connected,
        ToLogic::Call {
            id,
            method,
            params,
            sent_us,
        } => GpuViewEvent::Call {
            id,
            method,
            params,
            sent_us,
        },
        ToLogic::Cancel { id } => GpuViewEvent::Cancel { id },
        ToLogic::ChannelOpen { id, topic, params } => {
            GpuViewEvent::ChannelOpen { id, topic, params }
        }
        ToLogic::ChannelData { id, payload } => GpuViewEvent::ChannelData { id, payload },
        ToLogic::ChannelClose { id, error } => GpuViewEvent::ChannelClose {
            id,
            error: error.map(error_from_view),
        },
        ToLogic::Reply { id, outcome } => GpuViewEvent::Reply {
            id,
            outcome: outcome.map_err(error_from_view),
        },
        ToLogic::HandlerFailure {
            prop,
            test_id,
            action,
            name,
            message,
        } => GpuViewEvent::HandlerFailure(lxapp::GpuHandlerFailure {
            prop,
            test_id,
            action,
            name,
            message,
        }),
    }
}

fn error_from_view(error: BridgeError) -> GpuBridgeError {
    GpuBridgeError {
        code: error.code,
        message: error.message,
        reason: error.reason,
        data: error.data.map(|data| *data),
    }
}

fn error_to_view(error: GpuBridgeError) -> BridgeError {
    BridgeError {
        code: error.code,
        message: error.message,
        reason: error.reason,
        data: error.data.map(Box::new),
    }
}

pub(crate) fn message_to_view(message: GpuViewMessage) -> ToView {
    match message {
        GpuViewMessage::Reply { id, outcome } => ToView::Reply {
            id,
            outcome: outcome.map_err(error_to_view),
        },
        GpuViewMessage::StreamEvent { id, seq, payload } => {
            ToView::StreamEvent { id, seq, payload }
        }
        GpuViewMessage::ChannelAck { id, outcome } => ToView::ChannelAck {
            id,
            outcome: outcome.map_err(error_to_view),
        },
        GpuViewMessage::ChannelData { id, seq, payload } => {
            ToView::ChannelData { id, seq, payload }
        }
        GpuViewMessage::ChannelClose { id, error } => ToView::ChannelClose {
            id,
            error: error.map(error_to_view),
        },
    }
}

/// Test runs refuse WebGPU through the View's own switch, never reachable from a page.
#[cfg(feature = "automation")]
pub(crate) fn install_webgpu_refusal() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        use lingxia_automation::gpu::WebGpuRefusal;
        use lingxia_view::webgpu::Refusal;
        lingxia_automation::gpu::set_refuse_webgpu(std::sync::Arc::new(|refusal| {
            lingxia_view::webgpu::refuse(refusal.map(|refusal| match refusal {
                WebGpuRefusal::Adapter => Refusal::Adapter,
                WebGpuRefusal::Device => Refusal::Device,
            }));
        }));
    });
}

/// Dev sessions: the View says how each module swap ended, for the swap waiting on it.
#[cfg(feature = "devtool")]
pub(crate) fn install_swap_reporter() {
    lingxia_view::session::host::set_swap_reporter(super::swap_reports::report);
}
