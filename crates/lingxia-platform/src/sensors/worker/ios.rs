use super::*;
use crate::apple::{sensor_available, sensor_read, sensor_set};

pub(super) fn available() -> ([bool; 4], bool) {
    (INPUTS.map(|input| sensor_available(input as u8)), true)
}
pub(super) struct Device {
    enabled: [bool; 4],
    since: [f64; 4],
    timestamps: [f64; 4],
}
impl Device {
    pub(super) fn new() -> Self {
        Self {
            enabled: [false; 4],
            since: [0.; 4],
            timestamps: [0.; 4],
        }
    }
    pub(super) fn set(&mut self, input: Input, ms: Option<u16>) -> Result<(), &'static str> {
        let index = input as usize;
        self.since[index] = now_ms();
        let success = sensor_set(input as u8, ms.unwrap_or_default());
        self.enabled[index] = success && ms.is_some();
        success.then_some(()).ok_or("E_IO")
    }
    pub(super) fn pump(&mut self, mut emit: impl FnMut(Event)) {
        for input in [Input::Rotation, Input::Force, Input::Rate, Input::Field] {
            let i = input as usize;
            if !self.enabled[i] {
                continue;
            }
            let sample = sensor_read(input as u8);
            if sample.timestamp <= self.timestamps[i] {
                continue;
            }
            self.timestamps[i] = sample.timestamp;
            let time = now_ms() - 1000. * (sample.uptime - sample.timestamp).max(0.);
            if time < self.since[i] {
                continue;
            }
            let accuracy = match (input, sample.w as i32) {
                (Input::Field, -1) => Accuracy::Unreliable,
                (Input::Field, 0) => Accuracy::Low,
                (Input::Field, 1) => Accuracy::Medium,
                (Input::Field, 2) => Accuracy::High,
                _ => Accuracy::Unknown,
            };
            if input == Input::Field {
                let q = sensor_read(4);
                // Both readings come from the same Core Motion service.
                // Reject a different update rather than mixing sample times.
                if q.timestamp == sample.timestamp
                    && let Some(data) = magnetic_enu([q.x, q.y, q.z, q.w])
                {
                    emit(Event {
                        input: Input::North,
                        time,
                        accuracy,
                        data,
                    });
                }
            }
            emit(Event {
                input,
                time,
                accuracy,
                data: [sample.x, sample.y, sample.z, sample.w],
            });
        }
    }
}

pub(super) fn permitted(_: Kind) -> bool {
    true
}
pub(super) fn display_turns() -> Option<u8> {
    let turns = crate::apple::sensor_turns();
    (turns < 4).then_some(turns)
}
