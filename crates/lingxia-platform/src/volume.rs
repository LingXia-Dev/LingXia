//! Capacity of the volume holding a path, on every target.

use std::path::Path;

/// The volume holding a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskSpace {
    /// Bytes on the volume.
    pub total: u64,
    /// Bytes the current user may write now. What freeing room is measured
    /// against, since the OS releases purgeable space only lazily.
    pub free: u64,
    /// Bytes a write the user asked for can count on: `free`, plus the purgeable
    /// space the OS gives up on demand where it reports it (Apple). What bounds a write.
    pub writable: u64,
}

/// The volume holding `path`, measured at its nearest existing directory; `None`
/// where the target cannot say.
pub fn disk_space(path: &Path) -> Option<DiskSpace> {
    let probe = path.ancestors().find(|ancestor| ancestor.is_dir())?;
    volume_space(probe)
}

/// Whether two paths, or their nearest existing ancestors, sit on one volume;
/// `true` when that cannot be told.
pub fn same_volume(a: &Path, b: &Path) -> bool {
    match (volume_id(a), volume_id(b)) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
}

// statvfs field widths differ by platform; on some the conversions are to the same type.
#[cfg(unix)]
#[allow(clippy::useless_conversion)]
fn volume_space(path: &Path) -> Option<DiskSpace> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `c_path` is NUL-terminated and `stat` is written before it is read.
    if unsafe { libc::statvfs(c_path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: statvfs returned 0, so it filled `stat`.
    let stat = unsafe { stat.assume_init() };
    let block = u64::from(stat.f_frsize);
    let free = u64::from(stat.f_bavail).saturating_mul(block);
    Some(DiskSpace {
        total: u64::from(stat.f_blocks).saturating_mul(block),
        free,
        writable: important_usage_bytes(path).map_or(free, |bytes| bytes.max(free)),
    })
}

/// Apple's capacity for a write the user asked for, purgeable space included.
/// Thread-safe, no main-thread hop.
#[cfg(any(target_os = "ios", target_os = "macos"))]
fn important_usage_bytes(path: &Path) -> Option<u64> {
    use objc2_foundation::{
        NSArray, NSNumber, NSString, NSURL, NSURLVolumeAvailableCapacityForImportantUsageKey,
    };
    let path = path.to_str()?;
    objc2::rc::autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        // SAFETY: a static Foundation constant, initialised before any Rust code runs.
        let key = unsafe { NSURLVolumeAvailableCapacityForImportantUsageKey };
        let values = url
            .resourceValuesForKeys_error(&NSArray::from_slice(&[key]))
            .ok()?;
        let value = values.objectForKey(key)?;
        let bytes = value.downcast_ref::<NSNumber>()?.longLongValue();
        u64::try_from(bytes).ok().filter(|bytes| *bytes > 0)
    })
}

#[cfg(all(unix, not(any(target_os = "ios", target_os = "macos"))))]
fn important_usage_bytes(_path: &Path) -> Option<u64> {
    None
}

#[cfg(windows)]
fn volume_space(path: &Path) -> Option<DiskSpace> {
    use ::windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use ::windows::core::PCWSTR;
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: `wide` is NUL-terminated and outlives the call; both outputs are valid u64s.
    unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            Some(&raw mut free),
            Some(&raw mut total),
            None,
        )
    }
    .ok()?;
    Some(DiskSpace {
        total,
        free,
        writable: free,
    })
}

#[cfg(not(any(unix, windows)))]
fn volume_space(_path: &Path) -> Option<DiskSpace> {
    None
}

#[cfg(unix)]
fn volume_id(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let probe = path.ancestors().find(|ancestor| ancestor.exists())?;
    Some(std::fs::metadata(probe).ok()?.dev().to_string())
}

/// The drive or share, so `\\?\C:\a` and `C:\b` are one volume.
#[cfg(windows)]
fn volume_id(path: &Path) -> Option<String> {
    use std::path::{Component, Prefix};
    let Component::Prefix(prefix) = path.components().next()? else {
        return None;
    };
    Some(match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            char::from(letter).to_ascii_lowercase().to_string()
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
            r"\\{}\{}",
            server.to_string_lossy(),
            share.to_string_lossy()
        )
        .to_ascii_lowercase(),
        _ => prefix.as_os_str().to_string_lossy().to_ascii_lowercase(),
    })
}

#[cfg(not(any(unix, windows)))]
fn volume_id(_path: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_not_yet_made_is_measured_at_its_volume() {
        let dir = std::env::temp_dir();
        let space = disk_space(&dir.join("not/yet/made")).expect("the temp volume measures");
        assert!(space.total > 0 && space.free <= space.total);
        assert!(space.writable >= space.free);
        assert!(same_volume(&dir, &dir.join("not/yet")));
    }
}
