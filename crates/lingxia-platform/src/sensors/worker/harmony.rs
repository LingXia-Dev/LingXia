//! OH Sensor C API (API 11). Event storage is valid only for the duration of the callback.
use super::*;
use std::{ffi::c_void, ptr::null_mut, sync::LazyLock};
type Handle = *mut c_void;
#[link(name = "ohsensor")]
unsafe extern "C" {
    fn OH_Sensor_GetInfos(infos: *mut Handle, count: *mut u32) -> i32;
    fn OH_Sensor_CreateInfos(count: u32) -> *mut Handle;
    fn OH_Sensor_DestroyInfos(infos: *mut Handle, count: u32) -> i32;
    fn OH_SensorInfo_GetMinSamplingInterval(info: Handle, ns: *mut i64) -> i32;
    fn OH_SensorEvent_GetAccuracy(event: Handle, accuracy: *mut i32) -> i32;
    fn OH_SensorInfo_GetType(info: Handle, kind: *mut i32) -> i32;
    fn OH_Sensor_CreateSubscriptionId() -> Handle;
    fn OH_Sensor_CreateSubscriptionAttribute() -> Handle;
    fn OH_Sensor_CreateSubscriber() -> Handle;
    fn OH_SensorSubscriptionId_SetType(id: Handle, kind: i32) -> i32;
    fn OH_SensorSubscriptionAttribute_SetSamplingInterval(attr: Handle, ns: i64) -> i32;
    fn OH_SensorSubscriber_SetCallback(subscriber: Handle, callback: extern "C" fn(Handle)) -> i32;
    fn OH_Sensor_Subscribe(id: Handle, attr: Handle, subscriber: Handle) -> i32;
    fn OH_Sensor_Unsubscribe(id: Handle, subscriber: Handle) -> i32;
    fn OH_Sensor_DestroySubscriptionId(id: Handle) -> i32;
    fn OH_Sensor_DestroySubscriptionAttribute(attr: Handle) -> i32;
    fn OH_Sensor_DestroySubscriber(subscriber: Handle) -> i32;
    fn OH_SensorEvent_GetType(event: Handle, kind: *mut i32) -> i32;
    fn OH_SensorEvent_GetTimestamp(event: Handle, ns: *mut i64) -> i32;
    fn OH_SensorEvent_GetData(event: Handle, data: *mut *mut f32, len: *mut u32) -> i32;
}

// Game rotation vector (API 13) is optional. Older devices keep tilt tracking.
// Keep magnetic north (259) independent of the relative game attitude (262).
const TYPES: [i32; INPUTS.len()] = [1, 2, 6, 262, 259];
pub(super) fn available() -> ([bool; 4], bool) {
    let mut fast = false;
    let mut present = [false; 4];
    unsafe {
        let mut count = 0;
        if OH_Sensor_GetInfos(null_mut(), &mut count) != 0 || count == 0 {
            return (present, false);
        }
        let capacity = count;
        let infos = OH_Sensor_CreateInfos(count);
        if infos.is_null() {
            return (present, false);
        }
        if OH_Sensor_GetInfos(infos, &mut count) == 0 {
            for i in 0..count.min(capacity) {
                let mut kind = 0;
                if OH_SensorInfo_GetType(*infos.add(i as usize), &mut kind) == 0
                    && let Some(slot) = TYPES[..present.len()].iter().position(|t| *t == kind)
                {
                    present[slot] = true;
                    let mut ns = 0;
                    if slot == 0
                        && OH_SensorInfo_GetMinSamplingInterval(*infos.add(i as usize), &mut ns)
                            == 0
                    {
                        fast = (1..=20_000_000).contains(&ns);
                    }
                }
            }
        }
        OH_Sensor_DestroyInfos(infos, capacity);
    }
    (present, fast)
}

static EVENTS: LazyLock<Mutex<VecDeque<Event>>> = LazyLock::new(Default::default);
extern "C" fn received(event: Handle) {
    let mut time = now_ms();
    let mut stamp = 0;
    let mut kind = 0;
    let mut data = null_mut();
    let mut len = 0;
    if event.is_null() {
        return;
    }
    // Nanoseconds since the device started. Events can arrive in batches, each with its own.
    if unsafe { OH_SensorEvent_GetTimestamp(event, &mut stamp) } == 0 && stamp > 0 {
        time -= stamp_age_ms(stamp, clocks_ns());
    }
    let values = unsafe {
        if OH_SensorEvent_GetType(event, &mut kind) != 0
            || OH_SensorEvent_GetData(event, &mut data, &mut len) != 0
            || data.is_null()
            || len < 3
        {
            return;
        }
        let mut v = [*data as f64, *data.add(1) as f64, *data.add(2) as f64, 0.];
        if kind == TYPES[Input::Rotation as usize] || kind == TYPES[Input::North as usize] {
            if len < 4 {
                return;
            }
            v[3] = *data.add(3) as f64;
            // Never normalize an angular triple into a plausible attitude.
            if !(0.98..=1.02).contains(&dot(v, v)) {
                return;
            }
        }
        v
    };
    let Some(i) = TYPES.iter().position(|t| *t == kind) else {
        return;
    };
    let mut events = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
    if events.len() == 64 {
        events.pop_front();
    }
    events.push_back(Event {
        input: INPUTS[i],
        time,
        accuracy: {
            let mut quality = -1;
            unsafe {
                OH_SensorEvent_GetAccuracy(event, &mut quality);
            }
            match quality {
                0 => Accuracy::Unreliable,
                1 => Accuracy::Low,
                2 => Accuracy::Medium,
                3 => Accuracy::High,
                _ => Accuracy::Unknown,
            }
        },
        data: values,
    });
}

struct Registration {
    id: Handle,
    attr: Handle,
    subscriber: Handle,
    registered: bool,
}
impl Drop for Registration {
    fn drop(&mut self) {
        // All handles are owned by this worker, never captured by the callback.
        unsafe {
            if self.registered {
                OH_Sensor_Unsubscribe(self.id, self.subscriber);
            }
            if !self.subscriber.is_null() {
                OH_Sensor_DestroySubscriber(self.subscriber);
            }
            if !self.attr.is_null() {
                OH_Sensor_DestroySubscriptionAttribute(self.attr);
            }
            if !self.id.is_null() {
                OH_Sensor_DestroySubscriptionId(self.id);
            }
        }
    }
}
pub(super) struct Device {
    subscriptions: [Option<Registration>; INPUTS.len()],
}
impl Device {
    pub(super) fn new() -> Self {
        Self {
            subscriptions: Default::default(),
        }
    }
    pub(super) fn set(&mut self, input: Input, ms: Option<u16>) -> Result<(), &'static str> {
        let i = input as usize;
        self.subscriptions[i] = None;
        EVENTS.lock().unwrap().retain(|e| e.input != input);
        let Some(ms) = ms else { return Ok(()) };
        unsafe {
            let mut slot = Registration {
                id: OH_Sensor_CreateSubscriptionId(),
                attr: OH_Sensor_CreateSubscriptionAttribute(),
                subscriber: OH_Sensor_CreateSubscriber(),
                registered: false,
            };
            if slot.id.is_null()
                || slot.attr.is_null()
                || slot.subscriber.is_null()
                || OH_SensorSubscriptionId_SetType(slot.id, TYPES[i]) != 0
                || OH_SensorSubscriptionAttribute_SetSamplingInterval(
                    slot.attr,
                    i64::from(ms) * 1_000_000,
                ) != 0
                || OH_SensorSubscriber_SetCallback(slot.subscriber, received) != 0
            {
                return Err("E_IO");
            }
            match OH_Sensor_Subscribe(slot.id, slot.attr, slot.subscriber) {
                0 => (),
                201 => return Err("E_PERMISSION_DENIED"),
                _ => return Err("E_IO"),
            }
            slot.registered = true;
            self.subscriptions[i] = Some(slot);
        }
        Ok(())
    }
    pub(super) fn pump(&mut self, mut emit: impl FnMut(Event)) {
        let events = std::mem::take(&mut *EVENTS.lock().unwrap());
        for event in events {
            if self.subscriptions[event.input as usize].is_some() {
                emit(event);
            }
        }
    }
}

#[link(name = "ability_access_control")]
unsafe extern "C" {
    fn OH_AT_CheckSelfPermission(permission: *const std::ffi::c_char) -> bool;
}
#[link(name = "native_display_manager")]
unsafe extern "C" {
    fn OH_NativeDisplayManager_GetDefaultDisplayRotation(rotation: *mut i32) -> i32;
}

pub(super) fn permitted(kind: Kind) -> bool {
    let permission = match kind {
        Kind::Gyroscope => c"ohos.permission.GYROSCOPE",
        _ => c"ohos.permission.ACCELEROMETER",
    };
    unsafe { OH_AT_CheckSelfPermission(permission.as_ptr()) }
}
pub(super) fn display_turns() -> Option<u8> {
    let mut rotation = 0;
    if unsafe { OH_NativeDisplayManager_GetDefaultDisplayRotation(&mut rotation) } != 0 {
        return None;
    }
    // Counts the turns of the device, where Android counts those of its picture: 3 in landscape
    // with the charging port on the right.
    (0..=3).contains(&rotation).then_some(rotation as u8)
}
