use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;

unsafe extern "system" {
    fn GetFileAttributesW(lp_file_name: *const u16) -> u32;
    fn SetFileAttributesW(lp_file_name: *const u16, dw_file_attributes: u32) -> i32;
}

pub(crate) fn set_hidden_attribute(path: &Path) -> io::Result<()> {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let current = unsafe { GetFileAttributesW(wide.as_ptr()) };
    if current == INVALID_FILE_ATTRIBUTES {
        return Err(io::Error::last_os_error());
    }
    let updated = current | FILE_ATTRIBUTE_HIDDEN;
    let ok = unsafe { SetFileAttributesW(wide.as_ptr(), updated) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
