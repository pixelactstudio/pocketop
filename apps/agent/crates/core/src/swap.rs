//! How much of the page files is in use. sysinfo takes what programs have reserved beyond the size of
//! the memory instead, which is mostly memory that they never touched.

use std::ffi::c_void;

use windows::Win32::System::ProcessStatus::{ENUM_PAGE_FILE_INFORMATION, EnumPageFilesW};
use windows::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows::core::{BOOL, PCWSTR};

/// Total and used bytes of all page files together. Both are zero without any.
pub(crate) fn read() -> Option<(u64, u64)> {
    let mut pages = (0u64, 0u64);
    let mut system = SYSTEM_INFO::default();
    // SAFETY: both structures live until the calls return, and `add` gets the type that it expects.
    unsafe {
        EnumPageFilesW(Some(add), (&raw mut pages).cast()).ok()?;
        GetSystemInfo(&mut system);
    }
    let size = u64::from(system.dwPageSize);
    Some((pages.0 * size, pages.1 * size))
}

/// Windows calls it once for each page file.
unsafe extern "system" fn add(
    pages: *mut c_void,
    file: *mut ENUM_PAGE_FILE_INFORMATION,
    _: PCWSTR,
) -> BOOL {
    // SAFETY: `read` passes the first, and Windows the second. Both are valid during the call.
    let (pages, file) = unsafe { (&mut *pages.cast::<(u64, u64)>(), &*file) };
    pages.0 += file.TotalSize as u64;
    pages.1 += file.TotalInUse as u64;
    true.into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_more_is_used_than_there_is() {
        let (total, used) = super::read().unwrap();
        assert!(used <= total, "{used} of {total}");
        assert_eq!(total % 4096, 0);
    }
}
