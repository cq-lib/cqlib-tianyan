// This code is part of Cqlib.
//
// (C) Copyright China Telecom Quantum Group 2026
//
// This code is licensed under the Apache License, Version 2.0. You may
// obtain a copy of this license in the LICENSE.txt file in the root directory
// of this source tree or at http://www.apache.org/licenses/LICENSE-2.0.

//! Thread-local last-error storage and string-free helpers.
//!
//! All C API functions that can fail return `NULL` (for pointer-returning functions)
//! or `-1` / `false` on error. Call `tianyan_last_error()` immediately after to
//! retrieve a human-readable description. The returned string must be freed with
//! `tianyan_string_free()`.

use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

thread_local! {
    static LAST_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Store an error message in the thread-local slot.
pub(crate) fn set_last_error(e: impl std::fmt::Display) {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = Some(e.to_string());
    });
}

/// Clear any previously stored error.
pub(crate) fn clear_last_error() {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

/// Retrieve the last error message set on this thread.
///
/// Returns `NULL` if no error has occurred since the last successful call.
/// The returned string is heap-allocated and **must** be freed with
/// `tianyan_string_free()`.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_last_error() -> *mut c_char {
    LAST_ERROR.with(|slot| match slot.borrow().as_deref() {
        Some(msg) => CString::new(msg)
            .unwrap_or_else(|_| {
                let escaped = msg.replace('\0', "\\0");
                CString::new(escaped).expect("escaped error message contains no NUL bytes")
            })
            .into_raw(),
        None => std::ptr::null_mut(),
    })
}

/// Clear the last error stored for this thread.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_error_clear() {
    clear_last_error();
}

/// Free a `char*` string that was returned by any `cqlib_tianyan` API function.
///
/// Passing `NULL` is safe and does nothing.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_string_free(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: `s` was created via `CString::into_raw()` in this crate.
        unsafe { drop(CString::from_raw(s)) };
    }
}

/// Helper: convert a nullable `*const c_char` to `&str`, returning an error on failure.
pub(crate) fn cstr_to_str<'a>(ptr: *const c_char, name: &str) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err(format!("{name} must not be NULL"));
    }
    // SAFETY: caller guarantees `ptr` is a valid, null-terminated C string.
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| format!("{name} is not valid UTF-8"))
}

/// Helper: convert a `&str` to a heap-allocated `*mut c_char` (caller must free).
pub(crate) fn str_to_cstring(s: &str) -> *mut c_char {
    CString::new(s)
        .map(|cs| cs.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Helper: convert a `&str` into an owned NUL-terminated [`CString`], rejecting
/// interior NUL bytes so C callers never receive truncated, collided, or `NULL`
/// strings inside a successful response.
pub(crate) fn str_to_cstring_checked(s: &str, field: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| format!("{field} contains an interior NUL byte"))
}

/// Convert a `Vec<T>` into an exact-sized raw array pointer backed by `Box<[T]>`
/// and write its length to `*out_len`.
///
/// Using `Box<[T]>` guarantees the backing allocation has the exact layout for
/// `len` elements, so the paired free function can reclaim it safely without
/// needing the original `Vec` capacity.
///
/// # Safety
/// `out_len` must be a valid, writable, non-null pointer.
pub(crate) unsafe fn vec_into_boxed_raw<T>(vec: Vec<T>, out_len: *mut usize) -> *mut T {
    let slice: Box<[T]> = vec.into_boxed_slice();
    let len = slice.len();
    unsafe {
        *out_len = len;
    }
    Box::into_raw(slice) as *mut T
}

/// Reclaim a raw array created by [`vec_into_boxed_raw`], dropping each element
/// via `drop_elem` before freeing the slice with its exact allocation layout.
///
/// Passing `NULL` or `len == 0` is a safe no-op.
///
/// # Safety
/// When `ptr` is non-null and `len > 0`, `(ptr, len)` must have been returned by
/// [`vec_into_boxed_raw`] and must not have been freed already.
pub(crate) unsafe fn free_boxed_raw_slice<T>(
    ptr: *mut T,
    len: usize,
    mut drop_elem: impl FnMut(T),
) {
    if ptr.is_null() || len == 0 {
        return;
    }
    let slice = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) };
    for elem in slice {
        drop_elem(elem);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn str_to_cstring_checked_validates_nul_termination_and_rejects_interior_nuls() {
        let normal = str_to_cstring_checked("tianyan-287", "backend name").unwrap();
        assert_eq!(normal.as_bytes_with_nul(), b"tianyan-287\0");
        assert_eq!(
            unsafe { CStr::from_ptr(normal.as_ptr()) }.to_str().unwrap(),
            "tianyan-287"
        );

        let err = str_to_cstring_checked("q-\u{0000}1", "task_ids[1]").unwrap_err();
        assert!(err.contains("task_ids[1]"));
        assert!(err.contains("interior NUL"));
    }

    #[test]
    fn boxed_raw_slice_handles_excess_capacity_and_empty_vec() {
        // Explicit capacity > len would be UB under Vec::from_raw_parts(ptr, len, len).
        let drops = Arc::new(AtomicUsize::new(0));
        let mut vec: Vec<*mut AtomicUsize> = Vec::with_capacity(64);
        for _ in 0..3 {
            vec.push(Box::into_raw(Box::new(AtomicUsize::new(1))));
        }
        assert!(vec.capacity() > vec.len());

        let mut len = 0usize;
        let ptr = unsafe { vec_into_boxed_raw(vec, &mut len) };
        assert!(!ptr.is_null());
        assert_eq!(len, 3);
        unsafe {
            free_boxed_raw_slice(ptr, len, |elem| {
                assert_eq!(Box::from_raw(elem).load(Ordering::Relaxed), 1);
                drops.fetch_add(1, Ordering::Relaxed);
            });
        }
        assert_eq!(drops.load(Ordering::Relaxed), 3);

        // Empty Vec with excess capacity: non-null dangling ptr, len = 0, free is safe no-op.
        let empty: Vec<*mut usize> = Vec::with_capacity(16);
        let mut empty_len = 99usize;
        let empty_ptr = unsafe { vec_into_boxed_raw(empty, &mut empty_len) };
        assert!(!empty_ptr.is_null());
        assert_eq!(empty_len, 0);
        unsafe {
            free_boxed_raw_slice(empty_ptr, empty_len, |_| {
                panic!("drop_elem must not run for empty slice");
            });
        }
    }
}
