//! How much memory this machine has, and how much of it is not in use.

/// Bytes in all, and bytes that could be had without pushing any program's
/// memory out to disk. None where that cannot be told.
pub fn free() -> Option<(u64, u64)> {
    machine()
}

#[cfg(target_os = "macos")]
fn machine() -> Option<(u64, u64)> {
    use std::ffi::{c_char, c_int, c_void};
    unsafe extern "C" {
        fn mach_host_self() -> u32;
        static mach_task_self_: u32;
        fn mach_port_deallocate(task: u32, port: u32) -> c_int;
        fn host_page_size(host: u32, size: *mut usize) -> c_int;
        fn host_statistics64(host: u32, what: c_int, out: *mut u32, count: *mut u32) -> c_int;
        fn sysctlbyname(
            name: *const c_char,
            out: *mut c_void,
            size: *mut usize,
            new: *mut c_void,
            new_size: usize,
        ) -> c_int;
    }
    // vm_statistics64, revision 1, in words of 32 bits (mach/vm_statistics.h):
    // four counts, nine 64-bit ones, purgeable and speculative pages, four
    // 64-bit ones, then compressor, throttled and file-backed pages.
    const WORDS: usize = 38;
    const PURGEABLE: usize = 4 + 18;
    const SPECULATIVE: usize = PURGEABLE + 1;
    const FILE_BACKED: usize = SPECULATIVE + 1 + 8 + 2;
    let mut words = [0u32; WORDS];
    let mut count = WORDS as u32;
    let mut page = 0usize;
    let mut total = 0u64;
    let mut size = size_of::<u64>();
    // SAFETY: every pointer is to a local of the size the call is told.
    unsafe {
        let host = mach_host_self();
        let read = host_statistics64(host, 4, words.as_mut_ptr(), &mut count) == 0
            && host_page_size(host, &mut page) == 0;
        mach_port_deallocate(mach_task_self_, host);
        if !read
            || sysctlbyname(
                c"hw.memsize".as_ptr(),
                (&raw mut total).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            ) != 0
        {
            return None;
        }
    }
    // Pages read ahead from files count both as free and as file-backed.
    let pages = words[0] as u64 + words[PURGEABLE] as u64 + words[FILE_BACKED] as u64;
    let pages = pages.saturating_sub(words[SPECULATIVE] as u64);
    Some((total, pages * page as u64))
}

#[cfg(target_os = "linux")]
fn machine() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let read = |name: &str| -> Option<u64> {
        let line = text.lines().find(|l| l.starts_with(name))?;
        Some(line.split_whitespace().nth(1)?.parse::<u64>().ok()? * 1024)
    };
    Some((read("MemTotal:")?, read("MemAvailable:")?))
}

#[cfg(windows)]
fn machine() -> Option<(u64, u64)> {
    #[repr(C)]
    #[derive(Default)]
    struct Status {
        length: u32,
        load: u32,
        /// Memory and free memory first, five other sizes after.
        sizes: [u64; 7],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }
    let mut s = Status {
        length: size_of::<Status>() as u32,
        ..Status::default()
    };
    // SAFETY: the struct is the one the call asks for and says its size.
    (unsafe { GlobalMemoryStatusEx(&mut s) } != 0).then_some((s.sizes[0], s.sizes[1]))
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn machine() -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn free_memory_is_part_of_the_whole() {
        let Some((total, free)) = super::free() else {
            return println!("skipped: this machine does not say");
        };
        println!(
            "{:.1} of {:.1} GB free",
            free as f64 / 1e9,
            total as f64 / 1e9
        );
        assert!(total > 1 << 30 && free < total && free > 1 << 20);
    }
}
