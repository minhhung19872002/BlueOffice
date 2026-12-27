//! The file calls the standard library lacks: the only `unsafe` code of this crate.
#![allow(unsafe_code)]
use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{
    LocalFree, ERROR_HANDLE_EOF, ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER,
    ERROR_NOT_SUPPORTED, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{
    GetNamedSecurityInfoW, SetNamedSecurityInfoW, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    GetSecurityDescriptorControl, ACL, DACL_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SE_DACL_PROTECTED,
    UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::{
    FindClose, FindFirstStreamW, FindNextStreamW, FindStreamInfoStandard, ReplaceFileW,
    SetFileAttributesW, REPLACEFILE_IGNORE_MERGE_ERRORS, WIN32_FIND_STREAM_DATA,
};

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// The names of the alternate streams of `path` (`:name`); none where there are no streams.
fn streams(path: &Path) -> io::Result<Vec<String>> {
    let name = wide(path);
    let mut out = Vec::new();
    let mut found = WIN32_FIND_STREAM_DATA {
        StreamSize: 0,
        cStreamName: [0; 296],
    };
    let data = std::ptr::from_mut(&mut found).cast();
    // SAFETY: the name is NUL-terminated, `data` is the structure this level fills.
    let h = unsafe { FindFirstStreamW(name.as_ptr(), FindStreamInfoStandard, data, 0) };
    if h == INVALID_HANDLE_VALUE {
        let e = io::Error::last_os_error();
        let none = [
            ERROR_HANDLE_EOF,
            ERROR_INVALID_PARAMETER,
            ERROR_INVALID_FUNCTION,
            ERROR_NOT_SUPPORTED,
        ];
        let code = e.raw_os_error().and_then(|c| u32::try_from(c).ok());
        return if code.is_some_and(|c| none.contains(&c)) {
            Ok(out)
        } else {
            Err(e)
        };
    }
    loop {
        let len = found.cStreamName.iter().position(|c| *c == 0);
        let full = String::from_utf16_lossy(&found.cStreamName[..len.unwrap_or(0)]);
        // `::$DATA` is the content itself.
        if let Some(s) = full.strip_suffix(":$DATA").filter(|s| s.len() > 1) {
            out.push(s.to_owned());
        }
        let data = std::ptr::from_mut(&mut found).cast();
        // SAFETY: `h` is the open search, `data` as above.
        if unsafe { FindNextStreamW(h, data) } == 0 {
            break;
        }
    }
    // SAFETY: closes the search opened above, once.
    unsafe { FindClose(h) };
    Ok(out)
}

/// Who may do what with a file; freed when dropped.
struct Rights {
    all: PSECURITY_DESCRIPTOR,
    list: *mut ACL,
}

impl Rights {
    fn of(path: &Path) -> io::Result<Self> {
        let name = wide(path);
        let mut r = Self {
            all: null_mut(),
            list: null_mut(),
        };
        // SAFETY: the name is NUL-terminated; both results are written to live variables.
        let e = unsafe {
            GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &raw mut r.list,
                null_mut(),
                &raw mut r.all,
            )
        };
        done(e).map(|()| r)
    }

    fn bytes(&self) -> Option<&[u8]> {
        if self.list.is_null() {
            return None;
        }
        // SAFETY: `list` points into the descriptor `self` owns and is `AclSize` bytes long.
        Some(unsafe {
            std::slice::from_raw_parts(self.list.cast(), usize::from((*self.list).AclSize))
        })
    }

    /// Whether the folder's rights are not taken over.
    fn protected(&self) -> bool {
        let (mut bits, mut revision) = (0, 0);
        // SAFETY: the descriptor is the live one `self` owns.
        let ok =
            unsafe { GetSecurityDescriptorControl(self.all, &raw mut bits, &raw mut revision) };
        ok != 0 && bits & SE_DACL_PROTECTED != 0
    }
}

impl Drop for Rights {
    fn drop(&mut self) {
        // SAFETY: allocated by `GetNamedSecurityInfoW` for the caller to free (null is allowed).
        unsafe { LocalFree(self.all) };
    }
}

fn signed(code: u32) -> i32 {
    i32::from_ne_bytes(code.to_ne_bytes())
}

fn done(code: u32) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(signed(code)))
    }
}

/// Gives `new` the permissions of `old`.
fn copy_rights(old: &Path, new: &Path) -> io::Result<()> {
    let want = match Rights::of(old) {
        Ok(r) => r,
        // A file system without permissions.
        Err(e) if e.raw_os_error() == Some(signed(ERROR_NOT_SUPPORTED)) => return Ok(()),
        Err(e) => return Err(e),
    };
    let has = Rights::of(new)?;
    if want.bytes() == has.bytes() && want.protected() == has.protected() {
        return Ok(());
    }
    let from = if want.protected() {
        PROTECTED_DACL_SECURITY_INFORMATION
    } else {
        UNPROTECTED_DACL_SECURITY_INFORMATION
    };
    let name = wide(new);
    // SAFETY: the name is NUL-terminated and `want` lives past the call.
    done(unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | from,
            null_mut(),
            null_mut(),
            want.list,
            null_mut(),
        )
    })
}

/// Gives `new` what belongs to the file `old` besides its content and its attributes.
pub(crate) fn take_over(old: &Path, new: &Path) -> io::Result<()> {
    let with = |p: &Path, stream: &str| -> PathBuf {
        let mut s = p.as_os_str().to_owned();
        s.push(stream);
        s.into()
    };
    for s in streams(old)? {
        let mut from = std::fs::File::open(with(old, &s))?;
        let mut to = std::fs::File::create(with(new, &s))?;
        io::copy(&mut from, &mut to)?;
    }
    copy_rights(old, new)
}

/// `new` takes the place of `old` and keeps what belongs to the file `old`: permissions,
/// creation time, alternate streams, compression and encryption. Without a backup name both
/// files keep their names when it fails. These are two steps for the file system: a program
/// ended between them leaves no file called `old` (seen in `tests/kill.rs`), so this is only
/// for files [`take_over`] cannot do.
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
