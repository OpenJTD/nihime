//! Both Finder extensions call the same renderer as the application.
use nihime::{
    document::{DocumentFile, MAX_FILE},
    locale::{Problem, Result},
};
use std::ffi::c_void;
fn preview(bytes: &[u8], small: bool) -> Result<Vec<u8>> {
    let (file, _) = DocumentFile::decode("preview.jtd".into(), bytes)?;
    let source = file.original_source().ok_or(Problem::InvalidJtd)?;
    if small {
        source.raster(0, 768)?.png()
    } else if source.count() > 32 {
        source.raster(0, 1600)?.png()
    } else {
        source.pdf()
    }
}

/// # Safety
/// Caller keeps a readable buffer of exactly len bytes for this synchronous
/// call. The callback copies the output and must not retain the byte pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn OpenJTDQuickLook(
    data: *const u8,
    len: usize,
    small: bool,
    context: *mut c_void,
    copy: extern "C" fn(*mut c_void, *const u8, usize),
) -> bool {
    if data.is_null() || len == 0 || len > MAX_FILE || context.is_null() {
        return false;
    }
    // SAFETY: Provider.m passes NSData.bytes with its length and keeps it alive.
    let input = unsafe { std::slice::from_raw_parts(data, len) };
    let Ok(Ok(out)) = std::panic::catch_unwind(|| preview(input, small)) else {
        return false;
    };
    copy(context, out.as_ptr(), out.len());
    true
}
