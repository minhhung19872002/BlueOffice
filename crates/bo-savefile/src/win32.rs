//! `ReplaceFileW`: the only `unsafe` code of this crate.
#![allow(unsafe_code)]
use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;
use windows_sys::Win32::Storage::FileSystem::{
    ReplaceFileW, SetFileAttributesW, REPLACEFILE_IGNORE_MERGE_ERRORS,
};

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// `new` takes the place of `old` and keeps what belongs to the file `old`: permissions,
/// creation time, alternate streams, compression and encryption. Without a backup name both
/// files keep their names when it fails.
pub(crate) fn replace(old: &Path, new: &Path) -> io::Result<()> {
    let (old, new) = (wide(old), wide(new));
    // SAFETY: both names are NUL-terminated and outlive the call; the other pointers are the
    // documented "none".
    let done = unsafe {
        ReplaceFileW(
            old.as_ptr(),
            new.as_ptr(),
            std::ptr::null(),
            REPLACEFILE_IGNORE_MERGE_ERRORS,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if done == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Gives `path` the attributes `bits` (`FILE_ATTRIBUTE_*`).
pub(crate) fn set_attributes(path: &Path, bits: u32) -> io::Result<()> {
    let path = wide(path);
    // SAFETY: the name is NUL-terminated and outlives the call.
    if unsafe { SetFileAttributesW(path.as_ptr(), bits) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
