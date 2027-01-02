use super::*;
use std::sync::{Arc, Mutex};

/// Shared between "processes" in a test, like a file on disk.
#[derive(Clone, Default)]
struct Disk {
    record: Arc<Mutex<Option<String>>>,
    fail_writes: bool,
}

impl SentinelStore for Disk {
    fn read(&self) -> Option<String> {
        self.record.lock().unwrap().clone()
    }
    fn write(&self, record: &str) -> Result<(), String> {
        if self.fail_writes {
            return Err("read-only".into());
        }
        *self.record.lock().unwrap() = Some(record.into());
        Ok(())
    }
    fn clear(&self) {
        *self.record.lock().unwrap() = None;
    }
}

/// A process that dies on probation, twice in a row: the adapter is blocked.
fn crash_twice(disk: &Disk, adapter: &str) {
    for _ in 0..2 {
        assert!(Sentinel::new(Box::new(disk.clone())).arm(adapter));
    }
}

const VULKAN: &str = "Vulkan|13b5:92020010|Mali-G78|v1.r32p1";
const MALEOON: &str =
    "Vulkan|19e5:10001000|Maleoon 910|Maleoon 910|V100R001C10B221|lingxia-view 0.28.0";
const ADRENO: &str = "Vulkan|5143:6040001|Adreno 640|512.502";

#[test]
fn a_presented_frame_clears_probation_and_later_launches_use_the_gpu() {
    let disk = Disk::default();
    let first = Sentinel::new(Box::new(disk.clone()));
    assert!(first.arm(ADRENO));
    assert!(
        first.arm(ADRENO),
        "a second page on the same adapter shares probation"
    );
    first.presented(ADRENO);
    assert_eq!(disk.read(), None);
    let next = Sentinel::new(Box::new(disk.clone()));
    assert!(next.arm(ADRENO));
    assert_eq!(next.fallback(), None);
}

#[test]
fn a_crash_on_probation_blocks_that_adapter_on_every_later_launch() {
    let disk = Disk::default();
    crash_twice(&disk, VULKAN);
    let relaunch = Sentinel::new(Box::new(disk.clone()));
    assert_eq!(relaunch.fallback(), Some(Fallback::Driver));
    assert!(relaunch.blocked(VULKAN));
    assert!(!relaunch.arm(VULKAN), "the page draws on the CPU");
    let later = Sentinel::new(Box::new(disk.clone()));
    assert!(
        !later.arm(VULKAN),
        "CPU frames never unblock the crashed adapter"
    );
    assert_eq!(later.fallback(), Some(Fallback::Driver));
    let updated = Sentinel::new(Box::new(disk.clone()));
    assert!(
        updated.arm("Vulkan|13b5:92020010|Mali-G78|v1.r33p0"),
        "an updated driver is a different record and is tried again"
    );
}

#[test]
fn failed_attach_releases_probation_without_blocking() {
    let disk = Disk::default();
    let sentinel = Sentinel::new(Box::new(disk.clone()));
    // An error, and a panic that does not say whose.
    for give_up in [
        |s: &Sentinel| s.released(ADRENO),
        |s: &Sentinel| s.abandoned(),
    ] {
        assert!(sentinel.arm(ADRENO));
        give_up(&sentinel);
        assert_eq!(disk.read(), None);
    }
    assert!(sentinel.arm(ADRENO));
    assert_eq!(sentinel.fallback(), None);
}

#[test]
fn an_unwritable_store_never_risks_a_crash_loop() {
    let disk = Disk {
        fail_writes: true,
        ..Default::default()
    };
    let sentinel = Sentinel::new(Box::new(disk));
    assert!(!sentinel.arm(ADRENO));
}

#[test]
fn file_store_round_trips_a_record() {
    let path = std::env::temp_dir().join(format!("lingxia-sentinel-{}", std::process::id()));
    let store = FileStore(path.clone());
    assert_eq!(store.read(), None);
    store.write(VULKAN).unwrap();
    assert_eq!(store.read().as_deref(), Some(VULKAN));
    store.write(ADRENO).unwrap();
    assert_eq!(store.read().as_deref(), Some(ADRENO), "replaced whole");
    assert!(
        !path
            .with_file_name(format!(
                "{}.new",
                path.file_name().unwrap().to_str().unwrap()
            ))
            .exists(),
        "nothing staged is left behind"
    );
    store.clear();
    assert!(!path.exists());
}

#[test]
fn known_crashing_drivers_never_get_a_first_crash() {
    let disk = Disk::default();
    let sentinel = Sentinel::new(Box::new(disk.clone()));
    assert!(!sentinel.arm(MALEOON));
    assert_eq!(disk.read(), None, "nothing was put on probation");
    assert_eq!(sentinel.fallback(), Some(Fallback::Driver));
}

#[test]
fn only_the_tested_maleoon_driver_with_all_workarounds_can_enter_probation() {
    let disk = Disk::default();
    let patched = format!("{MALEOON}|lod0+bflags+flatac");
    assert!(known_crashing(MALEOON));
    assert!(
        known_crashing(&format!("{MALEOON}|lod0")),
        "Naga lod0 alone leaves second-device layout creation crashing"
    );
    assert!(
        known_crashing(&format!("{MALEOON}|bflags")),
        "wgpu-hal alone leaves Vello shader compilation crashing"
    );
    assert!(
        known_crashing(&format!("{MALEOON}|lod0+bflags")),
        "missing flattened OpAccessChain leaves storage-buffer atomics crashing"
    );
    assert!(known_crashing(&patched.replace("B221", "B222")));
    assert!(known_crashing(&patched.replace("910", "920")));
    let suffixed = patched.replace("B221", "B221.5cd68d95315e3cece69a81c878716db9ef4ece94");
    assert!(
        !known_crashing(&suffixed),
        "a B221 build carrying a driver hash is the tested driver"
    );
    assert!(known_crashing(&suffixed.replace("|lod0+bflags+flatac", "")));
    crash_twice(&disk, &patched);
    assert!(Sentinel::new(Box::new(disk)).blocked(&patched));
}

#[test]
fn the_tested_harmony_maleoon_needs_only_the_layout_workaround() {
    let of = |model: &str, build: &str, linked: &str| {
        format!("Vulkan|19e5:10001000|{model}|{model}|{build}|lingxia-view 0.41.0{linked}")
    };
    let pad = of("Maleoon 910", "B312", "|bflags");
    assert!(!known_crashing(&pad));
    for refused in [
        of("Maleoon 910", "B312", ""),
        of("Maleoon 910", "B313", "|bflags"),
        of("Maleoon 910", "V100R001C10B221", "|bflags"),
        of("Maleoon 920", "B312", "|bflags"),
    ] {
        assert!(known_crashing(&refused), "{refused}");
    }
    let disk = Disk::default();
    crash_twice(&disk, &pad);
    assert!(Sentinel::new(Box::new(disk)).blocked(&pad));
}

#[test]
fn a_crash_on_a_driver_with_multi_line_build_info_blocks_it_on_relaunch() {
    let adreno = "Vulkan|5143:6030001|Adreno (TM) 630|Qualcomm Technologies Inc. Adreno Vulkan Driver|Driver Build: 781e7d0\nDate: 12/01/20\nCompiler Version: EV031.31.04.01\n|lingxia-view 0.28.0";
    let disk = Disk::default();
    crash_twice(&disk, adreno);
    let relaunch = Sentinel::new(Box::new(disk.clone()));
    assert!(
        !relaunch.arm(adreno),
        "the whole record matches after a round trip"
    );
    assert_eq!(relaunch.fallback(), Some(Fallback::Driver));
}

#[test]
fn a_blocked_adapter_is_reported_without_arming_probation() {
    let disk = Disk::default();
    crash_twice(&disk, VULKAN);
    let relaunch = Sentinel::new(Box::new(disk.clone()));
    assert!(relaunch.blocked(VULKAN));
    assert!(relaunch.blocked(MALEOON));
    assert!(!relaunch.blocked(ADRENO));
    assert!(relaunch.arm(ADRENO), "checking left no probation behind");
}

#[test]
fn one_abandoned_probation_is_only_a_strike() {
    let disk = Disk::default();
    assert!(Sentinel::at(Box::new(disk.clone()), 1_000).arm(VULKAN));
    let relaunch = Sentinel::at(Box::new(disk.clone()), 1_010);
    assert!(!relaunch.blocked(VULKAN));
    assert_eq!(relaunch.fallback(), None);
    assert!(
        relaunch.arm(VULKAN),
        "a killed cold start keeps the GPU route"
    );
}

#[test]
fn a_present_after_a_strike_forgives_it() {
    let disk = Disk::default();
    assert!(Sentinel::at(Box::new(disk.clone()), 1_000).arm(VULKAN));
    let relaunch = Sentinel::at(Box::new(disk.clone()), 1_010);
    assert!(relaunch.arm(VULKAN));
    relaunch.presented(VULKAN);
    assert_eq!(disk.read(), None, "no strike left behind");
    assert!(Sentinel::at(Box::new(disk.clone()), 1_020).arm(VULKAN));
    let after = Sentinel::at(Box::new(disk.clone()), 1_030);
    assert!(
        !after.blocked(VULKAN),
        "the earlier strike no longer counts"
    );
}

#[test]
fn a_stale_strike_expires() {
    let disk = Disk::default();
    assert!(Sentinel::at(Box::new(disk.clone()), 1_000).arm(VULKAN));
    // The next launch records the strike and never touches the GPU.
    drop(Sentinel::at(Box::new(disk.clone()), 1_010));
    let day_later = 1_010 + STRIKE_TTL_SECS + 1;
    assert!(Sentinel::at(Box::new(disk.clone()), day_later).arm(VULKAN));
    let relaunch = Sentinel::at(Box::new(disk.clone()), day_later + 10);
    assert!(
        !relaunch.blocked(VULKAN),
        "a day-old strike no longer pairs"
    );
}

#[test]
fn a_normal_stop_before_the_first_present_is_not_a_strike() {
    let disk = Disk::default();
    let stopped = Sentinel::at(Box::new(disk.clone()), 1_000);
    assert!(stopped.arm(VULKAN));
    stopped.interrupted();
    // Killed while stopped, then a cold start that crashes for real.
    assert!(Sentinel::at(Box::new(disk.clone()), 1_010).arm(VULKAN));
    let relaunch = Sentinel::at(Box::new(disk.clone()), 1_020);
    assert!(
        !relaunch.blocked(VULKAN),
        "the stopped process left no strike"
    );
}

#[test]
fn resuming_guards_the_probation_again() {
    let disk = Disk::default();
    let process = Sentinel::at(Box::new(disk.clone()), 1_000);
    assert!(process.arm(VULKAN));
    process.interrupted();
    process.resumed();
    drop(process);
    assert!(Sentinel::at(Box::new(disk.clone()), 1_010).arm(VULKAN));
    let relaunch = Sentinel::at(Box::new(disk.clone()), 1_020);
    assert!(relaunch.blocked(VULKAN), "a death after resuming counts");
}
