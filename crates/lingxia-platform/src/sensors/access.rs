//! Who may read, and in which axes. Every call asks again, so a refusal ends a running lease.
use super::*;

pub(super) type Policy = Box<dyn Fn(Kind) -> bool + Send>;

/// Clockwise quarter turns of the device from its natural orientation that the display makes up
/// for. `None` while the display is not known, such as between two activities.
fn display_turns(_hub: &SensorHub) -> Option<u8> {
    #[cfg(any(test, feature = "fake"))]
    if let Some(turns) = _hub.0.lock().unwrap().turns {
        return turns;
    }
    #[cfg(not(feature = "fake"))]
    let turns = worker::display_turns();
    #[cfg(feature = "fake")]
    let turns = Some(0);
    turns
}

/// Whether the system lets this app read `kind`.
fn permitted(_kind: Kind) -> bool {
    #[cfg(not(feature = "fake"))]
    return cfg!(test) || worker::permitted(_kind);
    #[cfg(feature = "fake")]
    true
}

impl PageSensors {
    /// Ask `policy` before each call. It must answer from what it has at hand.
    pub fn with_policy(mut self, policy: impl Fn(Kind) -> bool + Send + 'static) -> Self {
        self.policy = Some(Box::new(policy));
        self
    }

    pub fn dispatch(&mut self, op: &str, key: u64, options: &str) -> Value {
        let now = now_ms();
        if op == "close" || op == "suspend" {
            return self.call(op, key, options, now, 0);
        }
        let (kind, screen) = if op == "open" {
            match serde_json::from_str::<Request>(options) {
                Ok(request) if request.valid() => (request.kind, request.on_screen()),
                _ => return json!({"error":"E_INVALID_ARG"}),
            }
        } else {
            // Hide retires keys before queued JS lifecycle hooks run. A visible
            // consumer can already be polling its previous key on return.
            if !self.keys.contains(&key) {
                return json!({"error":"E_ABORT"});
            }
            let hub = self.hub.0.lock().unwrap();
            let request = &hub.leases[&key].request;
            (request.kind, request.on_screen())
        };
        if !self.hub.supports(kind) {
            return json!({"error":"E_NOT_SUPPORTED"});
        }
        if !permitted(kind) || self.policy.as_ref().is_some_and(|policy| !policy(kind)) {
            if op != "open" {
                self.call("close", key, "", now, 0);
            }
            return json!({"error":"E_PERMISSION_DENIED"});
        }
        // An unknown display delays a new lease. A running one keeps its axes.
        let turns = match display_turns(&self.hub).filter(|_| screen) {
            Some(turns) => turns % 4,
            None if !screen => 0,
            None if op == "open" => return json!({"error":"E_ABORT"}),
            None => self.hub.0.lock().unwrap().leases[&key].turns,
        };
        self.call(op, key, options, now, turns)
    }
}
