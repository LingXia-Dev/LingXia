//! Best-effort process lookups for LingXia-owned child shells: the program running in one, and
//! its current directory.
//!
//! Win32 has no public process-cwd API. The host and its ConPTY children
//! share an architecture, so read the PEB's native process-parameter prefix.
//! Every read is bounded and failure simply falls back to the shell name.

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
const PROCESS_VM_READ: u32 = 0x0010;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const TH32CS_SNAPPROCESS: u32 = 0x0002;
const INVALID_HANDLE_VALUE: isize = -1;
const MAX_DIRECTORY_BYTES: usize = 32 * 1024;

pub(super) fn process_cwd(pid: u32) -> Option<PathBuf> {
    let (process, parameters) = process_parameters(pid)?;
    read_unicode_path(process.0, parameters.current_directory.path)
}

fn process_parameters(pid: u32) -> Option<(ProcessHandle, ProcessParameters)> {
    let process = open_process(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, pid)?;
    let mut basic = ProcessBasicInformation::default();
    let status = unsafe {
        NtQueryInformationProcess(
            process.0,
            0,
            (&mut basic as *mut ProcessBasicInformation).cast(),
            u32::try_from(std::mem::size_of_val(&basic)).ok()?,
            std::ptr::null_mut(),
        )
    };
    if status < 0 || basic.peb_base_address.is_null() {
        return None;
    }
    let peb = read_process_value(process.0, basic.peb_base_address)?;
    if peb.process_parameters.is_null() {
        return None;
    }
    let parameters = read_process_value(process.0, peb.process_parameters)?;
    Some((process, parameters))
}

/// The program running in the shell's console: the newest child of the newest child, and so on.
/// `None` while the shell itself is at its prompt.
pub(super) fn foreground_process(shell_pid: u32) -> Option<u32> {
    let processes = process_parents()?;
    let mut current = shell_pid;
    let mut started = process_start_time(shell_pid)?;
    let mut foreground = None;
    // Bounded: a reused pid could otherwise close a loop.
    for _ in 0..32 {
        let child = processes
            .iter()
            .filter(|(pid, parent)| *parent == current && *pid != current)
            .filter_map(|(pid, _)| Some((process_start_time(*pid)?, *pid)))
            // A child older than its parent belongs to an earlier process with that pid.
            .filter(|(child_started, pid)| *child_started >= started && has_console(*pid))
            .max();
        let Some((child_started, pid)) = child else {
            break;
        };
        (current, started, foreground) = (pid, child_started, Some(pid));
    }
    foreground
}

/// Executable name without its extension.
pub(super) fn process_name(pid: u32) -> Option<String> {
    let process = open_process(PROCESS_QUERY_LIMITED_INFORMATION, pid)?;
    let mut path = vec![0_u16; 1024];
    let mut length = path.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut length) };
    if ok == 0 {
        return None;
    }
    let path = PathBuf::from(OsString::from_wide(path.get(..length as usize)?));
    Some(path.file_stem()?.to_str()?.to_string()).filter(|name| !name.is_empty())
}

/// A windowed program started from the shell has no console, and the shell does not wait for it.
fn has_console(pid: u32) -> bool {
    /// `ConsoleHandle` before a process has one: none, detached, new, no window.
    const NOT_ATTACHED: std::ops::RangeInclusive<isize> = -3..=0;
    process_parameters(pid).is_some_and(|(_, parameters)| {
        !NOT_ATTACHED.contains(&(parameters.console_handle as isize))
    })
}

/// `(pid, parent pid)` of every process.
fn process_parents() -> Option<Vec<(u32, u32)>> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot as isize == INVALID_HANDLE_VALUE {
        return None;
    }
    let snapshot = ProcessHandle(snapshot);
    let mut entry = ProcessEntry32W {
        size: std::mem::size_of::<ProcessEntry32W>() as u32,
        usage: 0,
        process_id: 0,
        default_heap_id: 0,
        module_id: 0,
        threads: 0,
        parent_process_id: 0,
        base_priority: 0,
        flags: 0,
        exe_file: [0; 260],
    };
    let mut processes = Vec::new();
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while more != 0 {
        processes.push((entry.process_id, entry.parent_process_id));
        more = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    Some(processes)
}

fn process_start_time(pid: u32) -> Option<u64> {
    let process = open_process(PROCESS_QUERY_LIMITED_INFORMATION, pid)?;
    // Each a FILETIME: 100 ns units, low half first.
    let mut times = [[0_u32; 2]; 4];
    let [created, exited, kernel, user] = &mut times;
    let ok = unsafe { GetProcessTimes(process.0, created, exited, kernel, user) };
    (ok != 0).then(|| u64::from(created[1]) << 32 | u64::from(created[0]))
}

fn open_process(access: u32, pid: u32) -> Option<ProcessHandle> {
    let process = unsafe { OpenProcess(access, 0, pid) };
    (!process.is_null()).then_some(ProcessHandle(process))
}

fn read_unicode_path(process: *mut c_void, path: UnicodeString) -> Option<PathBuf> {
    let byte_len = usize::from(path.length);
    if path.buffer.is_null()
        || byte_len == 0
        || !byte_len.is_multiple_of(2)
        || byte_len > usize::from(path.maximum_length)
        || byte_len > MAX_DIRECTORY_BYTES
    {
        return None;
    }
    let mut wide = vec![0_u16; byte_len / 2];
    let mut bytes_read = 0;
    let ok = unsafe {
        ReadProcessMemory(
            process,
            path.buffer.cast(),
            wide.as_mut_ptr().cast(),
            byte_len,
            &mut bytes_read,
        )
    };
    (ok != 0 && bytes_read == byte_len).then(|| OsString::from_wide(&wide).into())
}

fn read_process_value<T: Copy>(process: *mut c_void, address: *const T) -> Option<T> {
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    let mut bytes_read = 0;
    let size = std::mem::size_of::<T>();
    let ok = unsafe {
        ReadProcessMemory(
            process,
            address.cast(),
            value.as_mut_ptr().cast(),
            size,
            &mut bytes_read,
        )
    };
    (ok != 0 && bytes_read == size).then(|| unsafe { value.assume_init() })
}

struct ProcessHandle(*mut c_void);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct ProcessBasicInformation {
    exit_status: i32,
    peb_base_address: *const Peb,
    affinity_mask: usize,
    base_priority: i32,
    unique_process_id: usize,
    inherited_from_unique_process_id: usize,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Peb {
    reserved1: [u8; 2],
    being_debugged: u8,
    reserved2: [u8; 1],
    reserved3: [*mut c_void; 2],
    loader_data: *mut c_void,
    process_parameters: *const ProcessParameters,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct ProcessParameters {
    maximum_length: u32,
    length: u32,
    flags: u32,
    debug_flags: u32,
    console_handle: *mut c_void,
    console_flags: u32,
    standard_input: *mut c_void,
    standard_output: *mut c_void,
    standard_error: *mut c_void,
    current_directory: CurrentDirectory,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct CurrentDirectory {
    path: UnicodeString,
    handle: *mut c_void,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *const u16,
}

/// `PROCESSENTRY32W`.
#[repr(C)]
struct ProcessEntry32W {
    size: u32,
    usage: u32,
    process_id: u32,
    default_heap_id: usize,
    module_id: u32,
    threads: u32,
    parent_process_id: u32,
    base_priority: i32,
    flags: u32,
    exe_file: [u16; 260],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> *mut c_void;
    fn Process32FirstW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    fn GetProcessTimes(
        process: *mut c_void,
        created: *mut [u32; 2],
        exited: *mut [u32; 2],
        kernel: *mut [u32; 2],
        user: *mut [u32; 2],
    ) -> i32;
    fn QueryFullProcessImageNameW(
        process: *mut c_void,
        flags: u32,
        name: *mut u16,
        length: *mut u32,
    ) -> i32;
    fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut c_void;
    fn ReadProcessMemory(
        process: *mut c_void,
        base_address: *const c_void,
        buffer: *mut c_void,
        size: usize,
        bytes_read: *mut usize,
    ) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(
        process: *mut c_void,
        information_class: i32,
        information: *mut c_void,
        information_length: u32,
        return_length: *mut u32,
    ) -> i32;
}
