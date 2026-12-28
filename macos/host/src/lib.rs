//! The only ABI boundary for AppKit events. No NSWindow ownership is transferred.
#![cfg(target_os = "macos")]
use std::{
    ffi::{CStr, CString, OsStr, c_char},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    sync::OnceLock,
};
pub enum Event {
    Open(PathBuf),
    Command(u32),
}
type Handler = Box<dyn Fn(Event) + Send + Sync>;
static HANDLER: OnceLock<Handler> = OnceLock::new();
unsafe extern "C" {
    fn OpenJTDInstall(handler: extern "C" fn(u32, *const c_char), logo: *const u8, len: usize);
    fn OpenJTDMenus(json: *const c_char);
    fn OpenJTDPrint(data: *const u8, len: usize, title: *const c_char) -> bool;
}
extern "C" fn receive(command: u32, path: *const c_char) {
    let Some(handler) = HANDLER.get() else {
        return;
    };
    let message = if path.is_null() {
        Event::Command(command)
    } else {
        // SAFETY: Host.m calls this synchronously with a live, NUL-terminated
        // fileSystemRepresentation and we copy it before the callback returns.
        let bytes = unsafe { CStr::from_ptr(path) }.to_bytes();
        Event::Open(PathBuf::from(OsStr::from_bytes(bytes)))
    };
    handler(message);
}
pub fn install(logo: &[u8], handler: impl Fn(Event) + Send + Sync + 'static) {
    if HANDLER.set(Box::new(handler)).is_ok() {
        // SAFETY: the callback has process lifetime and the host copies the PNG before returning.
        unsafe { OpenJTDInstall(receive, logo.as_ptr(), logo.len()) };
    }
}
pub fn menus(json: &str) {
    if let Ok(s) = CString::new(json) {
        // SAFETY: the bridge copies this string before dispatching to the main queue.
        unsafe { OpenJTDMenus(s.as_ptr()) }
    }
}
pub fn print(pdf: &[u8], title: &str) -> bool {
    let Ok(name) = CString::new(title) else {
        return false;
    };
    // SAFETY: synchronous through the print panel. PDFKit owns a copied NSData.
    unsafe { OpenJTDPrint(pdf.as_ptr(), pdf.len(), name.as_ptr()) }
}

use std::ffi::c_void;

type Receiver = extern "C" fn(*mut c_void, *const u8, usize, *const u8, usize);
type Selection = Option<(String, Vec<u8>)>;
unsafe extern "C" {
    fn OpenJTDWriteSelection(text: *const c_char, data: *const u8, len: usize) -> bool;
    fn OpenJTDReadSelection(
        context: *mut c_void,
        receiver: Receiver,
        max_text: usize,
        max_package: usize,
    ) -> bool;
}
pub fn write_selection(plain: &str, fragment: &[u8]) -> bool {
    let Ok(text) = CString::new(plain) else {
        return false;
    };
    // SAFETY: AppKit copies both representations during this call.
    unsafe { OpenJTDWriteSelection(text.as_ptr(), fragment.as_ptr(), fragment.len()) }
}
extern "C" fn receive_selection(
    context: *mut c_void,
    text: *const u8,
    n: usize,
    bytes: *const u8,
    len: usize,
) {
    if context.is_null() || text.is_null() || n == 0 {
        return;
    }
    // SAFETY: Host.m passes live NSData buffers with their checked byte
    // lengths. The callback neither stores their addresses nor re-enters AppKit.
    let plain = unsafe { std::slice::from_raw_parts(text, n) };
    let Ok(plain) = std::str::from_utf8(plain) else {
        return;
    };
    let rich = if bytes.is_null() || len == 0 {
        Vec::new()
    } else {
        // SAFETY: non-null second NSData, valid for the callback's duration.
        unsafe { std::slice::from_raw_parts(bytes, len) }.to_vec()
    };
    // SAFETY: the caller supplies an exclusive, initialized Selection on its
    // stack and Host.m invokes the receiver synchronously at most once.
    unsafe { *context.cast::<Selection>() = Some((plain.to_owned(), rich)) };
}
pub fn read_selection(max_text: usize, max_package: usize) -> Selection {
    let mut result: Selection = None;
    // SAFETY: result outlives this synchronous invocation of the receiver.
    unsafe {
        OpenJTDReadSelection(
            (&raw mut result).cast(),
            receive_selection,
            max_text,
            max_package,
        )
    };
    result
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    unsafe extern "C" {
        fn OpenJTDTestSelection(context: *mut c_void, receiver: Receiver) -> bool;
    }
    #[test]
    #[ignore = "needs a macOS pasteboard server, uses a private pasteboard"]
    fn isolated_pasteboard() {
        let mut result: Selection = None;
        // SAFETY: this is the same synchronous contract as read_selection.
        assert!(unsafe { OpenJTDTestSelection((&raw mut result).cast(), receive_selection) });
        assert_eq!(
            result,
            Some(("서울・東京".into(), "PK☀".as_bytes().to_vec()))
        );
    }
}
