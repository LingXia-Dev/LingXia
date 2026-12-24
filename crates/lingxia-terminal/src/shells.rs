//! The shells of this machine, for a host to offer.

/// A program to open a tab with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    /// Such as `fish` or `Ubuntu`, and unlike any other's.
    pub name: String,
    pub program: String,
    /// Empty for the ones a session gives it by itself.
    pub args: Vec<String>,
}

/// What is installed now, the user's own not marked.
pub fn shells() -> Vec<Shell> {
    let mut shells: Vec<Shell> = Vec::new();
    for shell in installed() {
        if shells.iter().all(|known| known.name != shell.name) {
            shells.push(shell);
        }
    }
    shells
}

#[cfg(unix)]
fn installed() -> Vec<Shell> {
    listed(&std::fs::read_to_string("/etc/shells").unwrap_or_default())
        .filter(|shell| std::path::Path::new(&shell.program).is_file())
        .collect()
}

/// The lines of `/etc/shells`. Of two with one name the later is the user's own, as
/// `/opt/homebrew/bin/bash`.
#[cfg(unix)]
fn listed(text: &str) -> impl Iterator<Item = Shell> {
    text.lines()
        .rev()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .filter_map(|path| {
            Some(Shell {
                name: path.rsplit('/').next()?.to_string(),
                program: path.to_string(),
                args: Vec::new(),
            })
        })
}

#[cfg(windows)]
fn installed() -> Vec<Shell> {
    use std::path::PathBuf;

    let shell = |name: &str, program: String, args: &[&str]| Shell {
        name: name.to_string(),
        program,
        args: args.iter().map(ToString::to_string).collect(),
    };
    let mut shells = Vec::new();
    for (name, program) in [
        ("PowerShell", "pwsh.exe"),
        ("Windows PowerShell", "powershell.exe"),
        ("Command Prompt", "cmd.exe"),
    ] {
        if crate::command_available(program) {
            shells.push(shell(name, program.to_string(), &[]));
        }
    }
    let git = ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"]
        .into_iter()
        .filter_map(std::env::var_os)
        .flat_map(|dir| {
            let dir = PathBuf::from(dir);
            [dir.join("Git"), dir.join("Programs").join("Git")]
        })
        .map(|dir| dir.join("bin").join("bash.exe"))
        .find(|path| path.is_file());
    if let Some(git) = git {
        shells.push(shell("Git Bash", git.to_string_lossy().into_owned(), &[]));
    }
    for name in linux::distributions() {
        shells.push(shell(&name, "wsl.exe".to_string(), &["-d", &name]));
    }
    shells
}

/// The Linux distributions, from the registry: `wsl.exe` takes long to list them.
#[cfg(windows)]
mod linux {
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;

    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const KEY_READ: u32 = 0x2_0019;
    const RRF_RT_REG_SZ: u32 = 0x2;
    const RRF_RT_REG_DWORD: u32 = 0x10;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            key: isize,
            name: *const u16,
            options: u32,
            access: u32,
            opened: *mut isize,
        ) -> i32;
        fn RegEnumKeyExW(
            key: isize,
            index: u32,
            name: *mut u16,
            name_len: *mut u32,
            reserved: *mut u32,
            class: *mut u16,
            class_len: *mut u32,
            written: *mut c_void,
        ) -> i32;
        fn RegGetValueW(
            key: isize,
            subkey: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            size: *mut u32,
        ) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text).encode_wide().chain([0]).collect()
    }

    pub(super) fn distributions() -> Vec<String> {
        /// Installed, and neither being installed nor removed.
        const READY: u32 = 1;

        let path = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Lxss");
        let mut key = 0;
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut key) } != 0 {
            return Vec::new();
        }
        let mut names = Vec::new();
        for index in 0.. {
            let mut id = [0_u16; 256];
            let mut id_len = id.len() as u32;
            let status = unsafe {
                RegEnumKeyExW(
                    key,
                    index,
                    id.as_mut_ptr(),
                    &mut id_len,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if status != 0 {
                break;
            }
            let mut state = 0_u32;
            let mut size = size_of::<u32>() as u32;
            let status = unsafe {
                RegGetValueW(
                    key,
                    id.as_ptr(),
                    wide("State").as_ptr(),
                    RRF_RT_REG_DWORD,
                    std::ptr::null_mut(),
                    (&raw mut state).cast(),
                    &mut size,
                )
            };
            if status != 0 || state != READY {
                continue;
            }
            let mut name = [0_u16; 256];
            let mut size = size_of_val(&name) as u32;
            let status = unsafe {
                RegGetValueW(
                    key,
                    id.as_ptr(),
                    wide("DistributionName").as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    name.as_mut_ptr().cast(),
                    &mut size,
                )
            };
            if status == 0 {
                let end = name.iter().position(|unit| *unit == 0).unwrap_or(0);
                names.push(String::from_utf16_lossy(&name[..end]));
            }
        }
        unsafe { RegCloseKey(key) };
        // Docker's own are no place to work in.
        names.retain(|name| !name.is_empty() && !name.starts_with("docker-desktop"));
        names.sort();
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_machine_has_shells_and_each_name_once() {
        let shells = shells();
        assert!(!shells.is_empty());
        let names: std::collections::HashSet<_> = shells.iter().map(|shell| &shell.name).collect();
        assert_eq!(names.len(), shells.len());
    }

    #[cfg(unix)]
    #[test]
    fn the_shells_file_is_read_from_its_end() {
        let text = "# comment\n/bin/bash\n/bin/zsh\n\n/opt/homebrew/bin/bash\n";
        let programs: Vec<_> = listed(text).map(|shell| shell.program).collect();
        assert_eq!(
            programs,
            ["/opt/homebrew/bin/bash", "/bin/zsh", "/bin/bash"]
        );
    }
}
