use super::*;
use ndk_sys::*;
use std::{mem::MaybeUninit, ptr::null_mut};

fn sensor(input: Input) -> i32 {
    match input {
        Input::Force => ASENSOR_TYPE_ACCELEROMETER as i32,
        Input::Rate => ASENSOR_TYPE_GYROSCOPE as i32,
        Input::Field => ASENSOR_TYPE_MAGNETIC_FIELD as i32,
        Input::Rotation => ASENSOR_TYPE_GAME_ROTATION_VECTOR as i32,
        Input::North => ASENSOR_TYPE_ROTATION_VECTOR as i32,
    }
}
pub(super) fn available() -> ([bool; 4], bool) {
    // The manager and default sensors are borrowed from Android for process lifetime.
    unsafe {
        let manager = ASensorManager_getInstance();
        let present = [Input::Force, Input::Rate, Input::Field, Input::Rotation].map(|i| {
            !manager.is_null() && !ASensorManager_getDefaultSensor(manager, sensor(i)).is_null()
        });
        let fast = present[0]
            && (1..=20_000).contains(&ASensor_getMinDelay(ASensorManager_getDefaultSensor(
                manager,
                sensor(Input::Force),
            )));
        (present, fast)
    }
}
pub(super) struct Device {
    manager: *mut ASensorManager,
    queue: *mut ASensorEventQueue,
    started: [Option<f64>; INPUTS.len()],
}
impl Device {
    pub(super) fn new() -> Self {
        // The queue and its looper never leave this thread.
        unsafe {
            let manager = ASensorManager_getInstance();
            let looper = ALooper_prepare(ALOOPER_PREPARE_ALLOW_NON_CALLBACKS as i32);
            let queue = if looper.is_null() || manager.is_null() {
                null_mut()
            } else {
                ASensorManager_createEventQueue(manager, looper, 1, None, null_mut())
            };
            Self {
                manager,
                queue,
                started: [None; INPUTS.len()],
            }
        }
    }
    pub(super) fn set(&mut self, input: Input, ms: Option<u16>) -> Result<(), &'static str> {
        if self.queue.is_null() {
            return Err("E_IO");
        }
        unsafe {
            let s = ASensorManager_getDefaultSensor(self.manager, sensor(input));
            if s.is_null() {
                return Err("E_IO");
            }
            let started = &mut self.started[input as usize];
            let Some(ms) = ms else {
                ASensorEventQueue_disableSensor(self.queue, s);
                *started = None;
                return Ok(());
            };
            let period = (i32::from(ms) * 1000).max(ASensor_getMinDelay(s));
            if started.is_some() {
                if ASensorEventQueue_setEventRate(self.queue, s, period) >= 0 {
                    return Ok(());
                }
                ASensorEventQueue_disableSensor(self.queue, s);
                *started = None;
                return Err("E_IO");
            }
            let since = now_ms();
            // registerSensor needs API 26. These two calls exist on every supported level.
            if ASensorEventQueue_enableSensor(self.queue, s) < 0 {
                return Err("E_IO");
            }
            if ASensorEventQueue_setEventRate(self.queue, s, period) < 0 {
                ASensorEventQueue_disableSensor(self.queue, s);
                return Err("E_IO");
            }
            *started = Some(since);
            Ok(())
        }
    }
    pub(super) fn pump(&mut self, mut emit: impl FnMut(Event)) {
        unsafe {
            ALooper_pollOnce(0, null_mut(), null_mut(), null_mut());
            let mut slot = MaybeUninit::<ASensorEvent>::uninit();
            for _ in 0..64 {
                if ASensorEventQueue_getEvents(self.queue, slot.as_mut_ptr(), 1) != 1 {
                    break;
                }
                let e = slot.assume_init();
                let Some(input) = INPUTS.into_iter().find(|i| sensor(*i) == e.type_) else {
                    continue;
                };
                let time = now_ms() - stamp_age_ms(e.timestamp, clocks_ns());
                // The queue may still hold events of an earlier subscription.
                if self.started[input as usize].is_none_or(|since| time < since) {
                    continue;
                }
                let values = e.__bindgen_anon_1.__bindgen_anon_1.data;
                emit(Event {
                    input,
                    time,
                    accuracy: match input {
                        Input::Field => match e.__bindgen_anon_1.__bindgen_anon_1.magnetic.status {
                            0 => Accuracy::Unreliable,
                            1 => Accuracy::Low,
                            2 => Accuracy::Medium,
                            3 => Accuracy::High,
                            _ => Accuracy::Unknown,
                        },
                        // Many phones leave its own estimate at a constant. The field's status decides.
                        Input::North => Accuracy::High,
                        _ => Accuracy::Unknown,
                    },
                    data: std::array::from_fn(|i| values[i] as f64),
                });
            }
        }
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        if !self.queue.is_null() {
            unsafe {
                ASensorManager_destroyEventQueue(self.manager, self.queue);
            }
        }
    }
}

pub(super) fn permitted(_: Kind) -> bool {
    true
}
pub(super) fn display_turns() -> Option<u8> {
    use crate::android::{CachedClass, get_cached_class, with_env};
    use jni::{jni_sig, jni_str};
    let class: &jni::objects::JClass = get_cached_class(CachedClass::LxAppDevice).ok()?;
    let rotation = with_env(|env| -> Result<i32, jni::errors::Error> {
        env.call_static_method(
            class,
            jni_str!("sensorDisplayRotation"),
            jni_sig!("()I"),
            &[],
        )?
        .i()
    })
    .ok()?;
    (0..=3)
        .contains(&rotation)
        .then(|| (4 - rotation as u8) % 4)
}
