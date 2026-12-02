// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! Safe wrapper around the C library's `iconv_open`/`iconv`/`iconv_close`.
//!
//! This is the only module of the crate containing `unsafe` code.  The
//! wrapper mirrors the C calling convention closely (input slice that is
//! advanced, output buffer + write position, `(size_t)-1` + `errno` on
//! failure) because PHP's algorithms depend on the exact partial-progress
//! semantics of `iconv(3)`.

#![allow(unsafe_code)]

use std::ffi::{CStr, CString};

/// A conversion descriptor (`iconv_t`).
#[derive(Debug)]
pub struct Cd {
    raw: libc::iconv_t,
}

/// Calls `f` with `name` as a C string the way C sees it (truncated at
/// the first NUL byte), on the stack unless the name is unusually long.
fn with_cstr<R>(name: &[u8], f: impl FnOnce(*const libc::c_char) -> R) -> R {
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    let name = &name[..end];
    let mut buf = [0u8; 128];
    // The last byte stays zero: the terminator.
    if let Some(dst) = buf[..127].get_mut(..name.len()) {
        dst.copy_from_slice(name);
        f(buf.as_ptr().cast())
    } else {
        // Cannot fail: no interior NUL remains.
        let c = CString::new(name).unwrap_or_default();
        f(c.as_ptr())
    }
}

thread_local! {
    /// The `errno` left behind by the most recent failing iconv call on
    /// this thread.  PHP occasionally reports a stale global `errno`
    /// ("Unknown error (%d)"); this mirrors it deterministically.
    static LAST_ERRNO: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// Reads the calling thread's `errno` and records it as the last error.
fn errno() -> i32 {
    let e = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    LAST_ERRNO.with(|c| c.set(e));
    e
}

/// The errno of the most recent failing iconv call on this thread (what
/// PHP's global `errno` would most likely hold).
pub fn last_errno() -> i32 {
    LAST_ERRNO.with(std::cell::Cell::get)
}

impl Cd {
    /// `iconv_open(to, from)`; `Err(errno)` on failure.
    pub fn open(to: &[u8], from: &[u8]) -> Result<Self, i32> {
        let raw = with_cstr(to, |to| {
            with_cstr(from, |from| {
                // SAFETY: both arguments are valid NUL-terminated strings.
                unsafe { libc::iconv_open(to, from) }
            })
        });
        if raw as isize == -1 {
            Err(errno())
        } else {
            Ok(Self { raw })
        }
    }

    /// `iconv(cd, &in, &in_left, &out, &out_left)`.
    ///
    /// `input` is advanced past the consumed bytes; converted bytes are
    /// written to `out[*pos..]` and `*pos` is advanced.  Returns the number
    /// of irreversible conversions, or `Err(errno)`.
    pub fn conv(
        &mut self,
        input: &mut &[u8],
        out: &mut [u8],
        pos: &mut usize,
    ) -> Result<usize, i32> {
        let mut in_ptr = input.as_ptr().cast::<libc::c_char>().cast_mut();
        let mut in_left = input.len();
        let tail = &mut out[*pos..];
        let mut out_ptr = tail.as_mut_ptr().cast::<libc::c_char>();
        let mut out_left = tail.len();
        // SAFETY: the pointers/lengths describe live, correctly sized
        // buffers; iconv never writes through the input pointer.
        let r = unsafe {
            libc::iconv(
                self.raw,
                &raw mut in_ptr,
                &raw mut in_left,
                &raw mut out_ptr,
                &raw mut out_left,
            )
        };
        let err = if r == usize::MAX { Some(errno()) } else { None };
        let consumed = input.len() - in_left;
        *input = &input[consumed..];
        *pos += tail.len() - out_left;
        err.map_or(Ok(r), Err)
    }

    /// [`Cd::conv`] into the next `window` bytes of `out`'s spare capacity
    /// (at most what is reserved), without zero-filling them: the bytes
    /// written are appended to `out`. Returns the result and the number of
    /// bytes appended, also on `Err`, as iconv leaves partial progress.
    pub fn conv_spare(
        &mut self,
        input: &mut &[u8],
        out: &mut Vec<u8>,
        window: usize,
    ) -> (Result<usize, i32>, usize) {
        let mut in_ptr = input.as_ptr().cast::<libc::c_char>().cast_mut();
        let mut in_left = input.len();
        let spare = out.spare_capacity_mut();
        let window = window.min(spare.len());
        let mut out_ptr = spare.as_mut_ptr().cast::<libc::c_char>();
        let mut out_left = window;
        // SAFETY: `out_ptr` addresses `window` writable bytes of spare
        // capacity; iconv never writes through the input pointer.
        let r = unsafe {
            libc::iconv(
                self.raw,
                &raw mut in_ptr,
                &raw mut in_left,
                &raw mut out_ptr,
                &raw mut out_left,
            )
        };
        let err = if r == usize::MAX { Some(errno()) } else { None };
        let consumed = input.len() - in_left;
        *input = &input[consumed..];
        let written = window - out_left;
        // SAFETY: iconv initialized exactly `written` bytes of the spare
        // capacity, within `capacity`.
        unsafe { out.set_len(out.len() + written) };
        (err.map_or(Ok(r), Err), written)
    }

    /// [`Cd::flush`] into the spare capacity of `out`, as
    /// [`Cd::conv_spare`].
    pub fn flush_spare(&mut self, out: &mut Vec<u8>, window: usize) -> (Result<usize, i32>, usize) {
        let spare = out.spare_capacity_mut();
        let window = window.min(spare.len());
        let mut out_ptr = spare.as_mut_ptr().cast::<libc::c_char>();
        let mut out_left = window;
        // SAFETY: as in `conv_spare`; null input requests a state flush.
        let r = unsafe {
            libc::iconv(
                self.raw,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut out_ptr,
                &raw mut out_left,
            )
        };
        let err = if r == usize::MAX { Some(errno()) } else { None };
        let written = window - out_left;
        // SAFETY: as in `conv_spare`.
        unsafe { out.set_len(out.len() + written) };
        (err.map_or(Ok(r), Err), written)
    }

    /// `iconv(cd, NULL, NULL, &out, &out_left)`: emit the shift sequence
    /// returning to the initial state.
    pub fn flush(&mut self, out: &mut [u8], pos: &mut usize) -> Result<usize, i32> {
        let tail = &mut out[*pos..];
        let mut out_ptr = tail.as_mut_ptr().cast::<libc::c_char>();
        let mut out_left = tail.len();
        // SAFETY: as in `conv`; null input requests a state flush.
        let r = unsafe {
            libc::iconv(
                self.raw,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut out_ptr,
                &raw mut out_left,
            )
        };
        let err = if r == usize::MAX { Some(errno()) } else { None };
        *pos += tail.len() - out_left;
        err.map_or(Ok(r), Err)
    }

    /// `iconv(cd, NULL, NULL, NULL, NULL)`: reset the conversion state.
    pub fn reset(&mut self) -> Result<usize, i32> {
        // SAFETY: all-null arguments are the documented reset request.
        let r = unsafe {
            libc::iconv(
                self.raw,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if r == usize::MAX {
            Err(errno())
        } else {
            Ok(r)
        }
    }
}

impl Drop for Cd {
    fn drop(&mut self) {
        // SAFETY: `raw` came from a successful iconv_open and is closed
        // exactly once.
        unsafe {
            libc::iconv_close(self.raw);
        }
    }
}

// SAFETY: an iconv_t is an opaque heap object with no thread affinity; it
// is only ever used through `&mut self`, so moving it between threads is
// sound.
unsafe impl Send for Cd {}

/// `gnu_get_libc_version()` — the value of `ICONV_VERSION` with glibc.
pub fn glibc_version() -> String {
    extern "C" {
        fn gnu_get_libc_version() -> *const libc::c_char;
    }
    // SAFETY: gnu_get_libc_version returns a pointer to a static,
    // NUL-terminated string.
    unsafe { CStr::from_ptr(gnu_get_libc_version()) }
        .to_string_lossy()
        .into_owned()
}

/// `zend_reset_lc_ctype_locale()`: PHP runs with `LC_CTYPE` set to
/// `C.UTF-8` (falling back to `C`), which affects glibc's `//TRANSLIT`.
pub fn reset_lc_ctype_locale() {
    // SAFETY: the arguments are valid C strings.  setlocale mutates
    // process-global state; PHP calls this once at startup, before other
    // threads use locale-dependent functions.
    unsafe {
        if libc::setlocale(libc::LC_CTYPE, c"C.UTF-8".as_ptr()).is_null() {
            libc::setlocale(libc::LC_CTYPE, c"C".as_ptr());
        }
    }
}
