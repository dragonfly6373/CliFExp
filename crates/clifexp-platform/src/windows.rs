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
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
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

const STD_OUTPUT_HANDLE: u32 = u32::MAX - 10;
const TMPF_TRUETYPE: u32 = 0x4;
const LF_FACESIZE: usize = 32;

#[repr(C)]
struct Coord {
    x: i16,
    y: i16,
}

#[repr(C)]
struct ConsoleFontInfoEx {
    cb_size: u32,
    n_font: u32,
    dw_font_size: Coord,
    font_family: u32,
    font_weight: u32,
    face_name: [u16; LF_FACESIZE],
}

unsafe extern "system" {
    fn GetConsoleOutputCP() -> u32;
    fn GetStdHandle(n_std_handle: u32) -> *mut std::ffi::c_void;
    fn GetCurrentConsoleFontEx(
        h_console_output: *mut std::ffi::c_void,
        b_maximum_window: i32,
        lp_console_current_font_ex: *mut ConsoleFontInfoEx,
    ) -> i32;
}

pub(crate) fn console_info() -> Option<crate::console::ConsoleInfo> {
    let output_code_page = unsafe { GetConsoleOutputCP() };
    if output_code_page == 0 {
        return None;
    }
    let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    let mut font = ConsoleFontInfoEx {
        cb_size: u32::try_from(std::mem::size_of::<ConsoleFontInfoEx>()).unwrap_or(0),
        n_font: 0,
        dw_font_size: Coord { x: 0, y: 0 },
        font_family: 0,
        font_weight: 0,
        face_name: [0; LF_FACESIZE],
    };
    let valid = !handle.is_null() && handle.addr() != usize::MAX;
    let truetype_font = valid
        && unsafe { GetCurrentConsoleFontEx(handle, 0, &raw mut font) } != 0
        && font.font_family & TMPF_TRUETYPE != 0;
    Some(crate::console::ConsoleInfo {
        output_code_page,
        truetype_font,
    })
}
