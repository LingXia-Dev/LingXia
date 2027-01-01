//! Device eligibility for glass stays fixed for the run. A page can still draw a solid
//! fill when the glass would exceed its texture budget.
//!
//! Macs with Apple silicon show it, other computers when they draw on a discrete GPU, and iPhones
//! and iPads from a certain model on. Any other phone is judged by what it says of itself, which
//! takes no time at launch: the age of the system it shipped with, its Vulkan version, then how
//! large its GPU is. Two launches in a row that scrolled badly overrule either judgement.
//! A phone that does not say shows none. Timing glass off screen does not work: a phone GPU at rest
//! runs at a low clock, and ranked a faster phone behind a slower one.
#![cfg_attr(
    not(all(feature = "gpu", any(target_os = "android", target_env = "ohos"))),
    allow(dead_code)
)]
use super::sentinel::SentinelStore;
use crate::scene::glass::GlassTier;
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    any(feature = "dev", test),
    derive(serde::Deserialize),
    serde(default, deny_unknown_fields, rename_all = "camelCase")
)]
pub struct Phone {
    /// The Android API level the phone shipped with, not the one it runs. HarmonyOS has none;
    /// its own grade (`deviceInfo.performanceClass`) calls a Mali-G610 of four cores high.
    launch_api: Option<u32>,
    gpu: String,
    vulkan: (u32, u32),
    /// Shader cores, which only Mali reports.
    gpu_cores: Option<u32>,
}

impl Phone {
    fn affords_glass(&self) -> bool {
        self.launch_api.is_none_or(|api| api >= 33) && self.vulkan >= (1, 3) && self.large_gpu()
    }

    fn large_gpu(&self) -> bool {
        let name = self.gpu.to_ascii_lowercase();
        if let Some(gpu_cores) = self.gpu_cores {
            return gpu_cores >= 10;
        }
        if name.contains("adreno") {
            // The first digit is the generation, the second its class: 730, 740, 830. The third
            // marks a cut-down one: 732, 735.
            return name
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|part| part.parse::<u32>().ok())
                .any(|n| (700..1000).contains(&n) && n % 100 >= 30 && n % 10 == 0);
        }
        // Maleoon and PowerVR report no size.
        false
    }
}

/// Whether an iPhone or iPad affords glass, by its `hw.machine`: iPhone 11 (A13) scrolls a page of
/// glass at 60, and an iPad has twice the pixels, so A14 there. A simulator names the Mac's chip.
#[cfg(any(target_os = "ios", feature = "dev", test))]
fn apple_affords_glass(machine: &str) -> bool {
    let from = |family: &str, least: u32| {
        machine.strip_prefix(family).map(|model| {
            model
                .split(',')
                .next()
                .and_then(|major| major.parse::<u32>().ok())
                .is_some_and(|major| major >= least)
        })
    };
    from("iPhone", 12)
        .or_else(|| from("iPad", 13))
        .unwrap_or(matches!(machine, "arm64" | "x86_64"))
}

/// A device a dev host shows pages in, by what its model list says of the hardware. One that says
/// nothing shows no glass, as such a phone does.
#[cfg(any(feature = "dev", test))]
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(untagged)]
pub enum SimulatedDevice {
    Apple { machine: String },
    Phone(Phone),
}

#[cfg(any(feature = "dev", test))]
impl SimulatedDevice {
    pub(crate) fn look(&self) -> GlassTier {
        let affords = match self {
            Self::Apple { machine } => apple_affords_glass(machine),
            Self::Phone(phone) => phone.affords_glass(),
        };
        if affords {
            GlassTier::Liquid
        } else {
            GlassTier::Solid
        }
    }
}

#[cfg(target_os = "ios")]
fn machine() -> String {
    let mut value = [0u8; 64];
    let mut size = value.len();
    // SAFETY: `size` bounds what is written to `value`.
    let read = unsafe {
        libc::sysctlbyname(
            c"hw.machine".as_ptr(),
            value.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if read != 0 {
        return String::new();
    }
    std::ffi::CStr::from_bytes_until_nul(&value)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Launches in a row that scrolled badly with glass on.
const STRIKES: u32 = 2;

#[derive(Default)]
struct Gate {
    /// The adapter pages draw on, and whether it affords glass.
    judged: Option<(String, bool)>,
    /// Bad launches on record before this one, and whether this one is bad.
    strikes: u32,
    bad: bool,
    good: bool,
}

static GATE: Mutex<Option<Gate>> = Mutex::new(None);
static JUDGED: Condvar = Condvar::new();
static STORE: OnceLock<Box<dyn SentinelStore>> = OnceLock::new();
/// What this process shows, once a page has asked.
static LOOK: OnceLock<GlassTier> = OnceLock::new();

fn gate() -> MutexGuard<'static, Option<Gate>> {
    GATE.lock().unwrap_or_else(|p| p.into_inner())
}

/// Keeps bad launches on record; later calls keep the first store.
pub fn install(store: Box<dyn SentinelStore>) {
    let _ = STORE.set(store);
}

const PHONE: bool = cfg!(any(target_os = "android", target_env = "ohos"));
/// An integrated GPU here scrolls a page of glass at 44 frames a second (Iris Xe). Apple silicon
/// calls itself integrated too, and is not judged.
const PC: bool = cfg!(any(
    windows,
    all(target_os = "macos", target_arch = "x86_64")
));
/// Whether the look waits for the adapter pages draw on.
const JUDGES: bool = cfg!(all(feature = "gpu", not(test))) && (PHONE || PC);
/// How long. A PC takes about a second to open its GPU, and says so when it cannot.
const PATIENCE: std::time::Duration = std::time::Duration::from_millis(if PC { 5000 } else { 500 });

/// The app's look, settled by the first call.
pub(crate) fn look() -> GlassTier {
    #[cfg(target_os = "ios")]
    return *LOOK.get_or_init(|| {
        let machine = machine();
        let affords = apple_affords_glass(&machine);
        log::info!(target: "lingxia_view", "glass: {affords} for {machine}");
        if affords {
            GlassTier::Liquid
        } else {
            GlassTier::Solid
        }
    });
    #[cfg(not(target_os = "ios"))]
    judged_look()
}

#[cfg(not(target_os = "ios"))]
fn judged_look() -> GlassTier {
    // The CPU draws no glass: asked for it, a page would only compose more.
    if cfg!(all(not(feature = "gpu"), not(test))) {
        return GlassTier::Solid;
    }
    if !JUDGES {
        return GlassTier::Liquid;
    }
    *LOOK.get_or_init(|| {
        // The first page is laid out while its GPU opens, and cannot draw before that.
        let waiting =
            |gate: &mut Option<Gate>| gate.as_ref().is_none_or(|gate| gate.judged.is_none());
        let (gate, _) = JUDGED
            .wait_timeout_while(gate(), PATIENCE, waiting)
            .unwrap_or_else(|p| p.into_inner());
        match gate.as_ref().and_then(|gate| gate.judged.as_ref()) {
            Some((_, true)) => GlassTier::Liquid,
            _ => GlassTier::Solid,
        }
    })
}

/// Judges the adapter pages are about to draw on.
#[cfg(all(feature = "gpu", any(target_os = "android", target_env = "ohos")))]
pub(crate) fn judge(adapter: &wgpu::Adapter) {
    let info = adapter.get_info();
    let (vulkan, gpu_cores) = vulkan(adapter).unwrap_or_default();
    let phone = Phone {
        launch_api: launch_api(),
        gpu: info.name.clone(),
        vulkan,
        gpu_cores,
    };
    let affords = info.device_type != wgpu::DeviceType::Cpu && phone.affords_glass();
    settle(&info, affords, &phone);
}

/// As the phones', for a computer.
#[cfg(all(
    feature = "gpu",
    any(windows, all(target_os = "macos", target_arch = "x86_64"))
))]
pub(crate) fn judge(adapter: &wgpu::Adapter) {
    let info = adapter.get_info();
    settle(&info, pc_affords_glass(info.device_type), &info.device_type);
}

/// The hardware's answer, unless the last launches on it scrolled badly.
#[cfg(feature = "gpu")]
#[cfg_attr(
    not(any(
        target_os = "android",
        target_env = "ohos",
        windows,
        all(target_os = "macos", target_arch = "x86_64")
    )),
    allow(dead_code)
)]
fn settle(info: &wgpu::AdapterInfo, affords: bool, device: &dyn std::fmt::Debug) {
    let record = super::gpu::adapter_record(info)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut held = gate();
    let gate = held.get_or_insert_default();
    gate.strikes = STORE
        .get()
        .and_then(|store| store.read())
        .map_or(0, |text| strikes(&text, &record));
    let affords = affords && gate.strikes < STRIKES;
    log::info!(
        target: "lingxia_view",
        "glass: {affords} for {} ({device:?}), {} bad launches", info.name, gate.strikes
    );
    gate.judged = Some((record, affords));
    JUDGED.notify_all();
}

#[cfg(feature = "gpu")]
#[cfg_attr(not(windows), allow(dead_code))]
fn pc_affords_glass(gpu: wgpu::DeviceType) -> bool {
    gpu == wgpu::DeviceType::DiscreteGpu
}

/// A page got no GPU surface: [`look`] waits for no adapter. One already judged stays judged.
#[cfg(feature = "gpu")]
pub fn without_gpu() {
    gate()
        .get_or_insert_default()
        .judged
        .get_or_insert_default();
    JUDGED.notify_all();
}

/// The Vulkan version and, from Mali, the number of shader cores.
#[cfg(all(feature = "gpu", any(target_os = "android", target_env = "ohos")))]
fn vulkan(adapter: &wgpu::Adapter) -> Option<((u32, u32), Option<u32>)> {
    use ash::vk;
    // SAFETY: only reads the physical device's properties.
    unsafe {
        let hal = adapter.as_hal::<wgpu::hal::api::Vulkan>()?;
        let capabilities = hal.physical_device_capabilities();
        let version = capabilities.properties().api_version;
        let version = (
            vk::api_version_major(version),
            vk::api_version_minor(version),
        );
        let mut builtins = vk::PhysicalDeviceShaderCoreBuiltinsPropertiesARM::default();
        let gpu_cores = (version >= (1, 1)
            && capabilities.supports_extension(ash::arm::shader_core_builtins::NAME))
        .then(|| {
            let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut builtins);
            hal.shared_instance()
                .raw_instance()
                .get_physical_device_properties2(hal.raw_physical_device(), &mut properties);
            builtins.shader_core_count
        });
        Some((version, gpu_cores))
    }
}

#[cfg(target_os = "android")]
fn launch_api() -> Option<u32> {
    unsafe extern "C" {
        fn __system_property_get(
            name: *const std::ffi::c_char,
            value: *mut std::ffi::c_char,
        ) -> std::ffi::c_int;
    }
    let mut value = [0; 92];
    // SAFETY: a property's value takes at most 92 bytes, its terminator included.
    let text = unsafe {
        __system_property_get(c"ro.product.first_api_level".as_ptr(), value.as_mut_ptr());
        std::ffi::CStr::from_ptr(value.as_ptr())
    };
    Some(
        text.to_str()
            .ok()
            .and_then(|api| api.parse().ok())
            .unwrap_or(0),
    )
}

#[cfg(target_env = "ohos")]
fn launch_api() -> Option<u32> {
    None
}

/// Bad launches on record for `adapter`; a new driver starts over.
fn strikes(text: &str, adapter: &str) -> u32 {
    text.trim_end()
        .split_once(' ')
        .filter(|(_, on)| *on == adapter)
        .and_then(|(count, _)| count.parse().ok())
        .unwrap_or(0)
}

/// How a long stretch of glass scrolled in this run. The look stays; later launches answer.
pub(crate) fn scrolled(smooth: bool) {
    if !JUDGES {
        return;
    }
    let mut held = gate();
    let Some(gate) = held.as_mut() else {
        return;
    };
    let Some((adapter, true)) = gate.judged.clone() else {
        return;
    };
    let count = match smooth {
        false if !gate.bad => {
            gate.bad = true;
            gate.strikes + 1
        }
        true if !gate.bad && !gate.good && gate.strikes > 0 => 0,
        _ => return,
    };
    gate.good |= smooth;
    let Some(store) = STORE.get() else {
        return;
    };
    // The caller is a frame.
    std::thread::spawn(move || {
        if count == 0 {
            store.clear();
        } else if let Err(error) = store.write(&format!("{count} {adapter}")) {
            log::warn!(target: "lingxia_view", "glass: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn android(gpu: &str, launch_api: u32, vulkan: (u32, u32), gpu_cores: Option<u32>) -> bool {
        Phone {
            launch_api: Some(launch_api),
            gpu: gpu.into(),
            vulkan,
            gpu_cores,
        }
        .affords_glass()
    }

    #[test]
    fn a_phone_needs_a_recent_system_a_recent_driver_and_a_large_gpu() {
        assert!(android("Adreno (TM) 740", 33, (1, 3), None));
        assert!(android("Adreno (TM) 830", 35, (1, 3), None));
        assert!(android("Mali-G715", 33, (1, 3), Some(11)));
        // As read from a phone that scrolls glass at 50 frames a second.
        assert!(!android("Adreno (TM) 650", 30, (1, 1), None));
        assert!(!android("Adreno (TM) 740", 32, (1, 3), None));
        assert!(!android("Adreno (TM) 740", 33, (1, 1), None));
        for small in [
            "Adreno (TM) 720",
            "Adreno (TM) 735",
            "Adreno (TM) 690",
            "Adreno (TM) 810",
        ] {
            assert!(!android(small, 34, (1, 3), None), "{small}");
        }
        assert!(!android("Mali-G615", 34, (1, 3), Some(6)));
        assert!(!android("Mali-G715", 33, (1, 3), None), "unknown size");
        assert!(!android("PowerVR DXT", 35, (1, 3), None));
    }

    #[test]
    fn an_apple_device_goes_by_its_model() {
        for (machine, glass) in [
            ("iPhone11,8", false), // XR
            ("iPhone12,1", true),  // 11
            ("iPhone18,1", true),
            ("iPad8,9", false),  // Pro 2020, A12Z
            ("iPad12,1", false), // 9th generation, A13
            ("iPad13,1", true),  // Air 4
            ("iPod9,1", false),
            ("arm64", true),
            ("", false),
        ] {
            assert_eq!(apple_affords_glass(machine), glass, "{machine}");
        }
    }

    #[test]
    fn every_runner_device_shows_glass_or_not() {
        let runner: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tools/lingxia-runner/devices.json"
        ))
        .unwrap();
        let looks: Vec<_> = runner["devices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| {
                let hardware = entry.get("hardware").map(|hardware| {
                    let device: SimulatedDevice = serde_json::from_value(hardware.clone()).unwrap();
                    device.look() == GlassTier::Liquid
                });
                (entry["id"].as_str().unwrap(), hardware)
            })
            .collect();
        assert_eq!(
            looks,
            [
                ("iphone-13-mini", Some(true)),
                ("iphone-13-pro", Some(true)),
                ("iphone-15-pro", Some(true)),
                ("iphone-11", Some(true)),
                ("iphone-15-pro-max", Some(true)),
                ("huawei-nova-13", Some(false)),
                ("iphone-duo", Some(true)),
                ("huawei-mate-x5", Some(false)),
                ("huawei-mate-xt", Some(false)),
                ("ipad", Some(false)),
                ("ipad-pro-12-9", Some(true)),
                // A desktop shape shows what the computer does.
                ("desktop-1280", None),
                ("desktop-1440", None),
                ("desktop-1920", None),
            ]
        );
    }

    #[test]
    fn a_simulated_device_is_judged_as_the_real_one() {
        for (entry, look) in [
            (r#"{"machine": "iPhone16,1"}"#, GlassTier::Liquid),
            (r#"{"machine": "iPhone11,8"}"#, GlassTier::Solid),
            (r#"{"machine": "iPad7,5"}"#, GlassTier::Solid),
            (r#"{"machine": "iPad14,5"}"#, GlassTier::Liquid),
            (
                r#"{"gpu": "Mali-G610", "vulkan": [1, 3], "gpuCores": 4}"#,
                GlassTier::Solid,
            ),
            (
                r#"{"gpu": "Adreno (TM) 740", "vulkan": [1, 3], "launchApi": 33}"#,
                GlassTier::Liquid,
            ),
            (
                r#"{"gpu": "Adreno (TM) 740", "vulkan": [1, 3], "launchApi": 32}"#,
                GlassTier::Solid,
            ),
            ("{}", GlassTier::Solid),
        ] {
            let device: SimulatedDevice = serde_json::from_str(entry).unwrap();
            assert_eq!(device.look(), look, "{entry}");
        }
        assert!(serde_json::from_str::<SimulatedDevice>(r#"{"glass": true}"#).is_err());
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn a_computer_needs_a_discrete_gpu() {
        use wgpu::DeviceType::*;
        assert!(pc_affords_glass(DiscreteGpu));
        for gpu in [IntegratedGpu, VirtualGpu, Cpu, Other] {
            assert!(!pc_affords_glass(gpu), "{gpu:?}");
        }
    }

    #[test]
    fn a_harmony_device_goes_by_its_gpu() {
        let phone = |gpu: &str, gpu_cores| {
            Phone {
                launch_api: None,
                gpu: gpu.into(),
                vulkan: (1, 3),
                gpu_cores,
            }
            .affords_glass()
        };
        // As read from a nova 13.
        assert!(!phone("Mali-G610", Some(4)));
        assert!(!phone("Maleoon 920", None));
        assert!(phone("Mali-G710", Some(10)));
    }

    #[test]
    fn bad_launches_are_counted_for_one_driver() {
        assert_eq!(strikes("2 Vulkan|Adreno 740|v1", "Vulkan|Adreno 740|v1"), 2);
        assert_eq!(strikes("2 Vulkan|Adreno 740|v1", "Vulkan|Adreno 740|v2"), 0);
        assert_eq!(strikes("", "x"), 0);
    }
}
