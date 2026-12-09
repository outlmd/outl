//! iOS share sheet bridge, Rust to `OutlShareSheet.swift`.
//!
//! One C function out, no callback back: the share sheet is presented on the
//! main queue by Swift, and the staged zip is removed there when the sheet
//! closes (completed or cancelled). Rust only learns that the request was
//! queued, which is all `share_export` needs to report.
//!
//! Same shape as `ios_bonjour.rs`: the Swift half is compiled by Xcode after
//! cargo, so the cdylib link lists the symbol in `build.rs`.

use std::ffi::{c_char, CString};
use std::path::Path;

unsafe extern "C" {
    /// Present `UIActivityViewController` for the file at `path`.
    fn outl_ios_share_file(path: *const c_char);
}

/// Queue the share sheet for `path`. Fails only when the path cannot cross
/// the C boundary (interior NUL or non-UTF-8).
pub fn present(path: &Path) -> Result<(), String> {
    let text = path
        .to_str()
        .ok_or_else(|| "share path is not valid UTF-8".to_owned())?;
    let c = CString::new(text).map_err(|_| "share path contains a NUL byte".to_owned())?;
    // SAFETY: `c` is a valid NUL-terminated string that outlives the call;
    // Swift copies it before returning.
    unsafe { outl_ios_share_file(c.as_ptr()) };
    Ok(())
}
