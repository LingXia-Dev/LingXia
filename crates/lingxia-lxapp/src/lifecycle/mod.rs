use serde::Serialize;
use std::fmt;
use std::hash::Hash;

// Unified AppServiceEvent for app-level events (lifecycle)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppServiceEvent {
    // Lifecycle
    OnLaunch,
    OnOpen,
    OnShow,
    OnHide,
    OnFocusChange,
    OnUserCaptureScreen,
}

/// Why an lxapp is shown (`Open`, `SwitchBack`, `Foreground`) or hidden (the others).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AppServiceEventReason {
    Open,
    SwitchBack,
    Foreground,
    Close,
    SwitchAway,
    Background,
}

impl AppServiceEventReason {
    /// What `onShow` and `onHide` receive, as JSON.
    pub fn to_args(self) -> String {
        serde_json::json!({ "reason": self }).to_string()
    }
}

impl AppServiceEvent {
    pub fn as_str(&self) -> &'static str {
        match self {
            AppServiceEvent::OnLaunch => "onLaunch",
            AppServiceEvent::OnOpen => "onOpen",
            AppServiceEvent::OnShow => "onShow",
            AppServiceEvent::OnHide => "onHide",
            AppServiceEvent::OnFocusChange => "onFocusChange",
            AppServiceEvent::OnUserCaptureScreen => "onScreenshot",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "onLaunch" => Some(AppServiceEvent::OnLaunch),
            "onOpen" => Some(AppServiceEvent::OnOpen),
            "onShow" => Some(AppServiceEvent::OnShow),
            "onHide" => Some(AppServiceEvent::OnHide),
            "onFocusChange" => Some(AppServiceEvent::OnFocusChange),
            "onScreenshot" => Some(AppServiceEvent::OnUserCaptureScreen),
            _ => None,
        }
    }
}

impl fmt::Display for AppServiceEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

// Page lifecycle events, both for the PageInstance state machine and for the
// Logic handler they are delivered to.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum PageLifecycleEvent {
    OnLoad,
    /// Params given to an open page. Dispatched, it delivers those that wait.
    OnParams,
    OnReady,
    OnShow,
    OnHide,
    OnUnload,
    OnPullDownRefresh,
}

impl PageLifecycleEvent {
    pub const ALL: [PageLifecycleEvent; 7] = [
        PageLifecycleEvent::OnLoad,
        PageLifecycleEvent::OnParams,
        PageLifecycleEvent::OnReady,
        PageLifecycleEvent::OnShow,
        PageLifecycleEvent::OnHide,
        PageLifecycleEvent::OnUnload,
        PageLifecycleEvent::OnPullDownRefresh,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            PageLifecycleEvent::OnLoad => "onLoad",
            PageLifecycleEvent::OnParams => "onParams",
            PageLifecycleEvent::OnReady => "onReady",
            PageLifecycleEvent::OnShow => "onShow",
            PageLifecycleEvent::OnHide => "onHide",
            PageLifecycleEvent::OnUnload => "onUnload",
            PageLifecycleEvent::OnPullDownRefresh => "onRefresh",
        }
    }
}

impl fmt::Display for PageLifecycleEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl From<PageLifecycleEvent> for String {
    fn from(event: PageLifecycleEvent) -> Self {
        event.as_str().to_string()
    }
}
