//! Raw bindings to `src/glue.c`, a flat C API over mplib.
//!
//! Only handles, integers, doubles and C strings cross this boundary; no
//! mplib struct layouts are mirrored in Rust.

use std::os::raw::{c_char, c_double, c_int, c_long, c_void};

/// Opaque mplib instance (`MP` in C).
#[repr(C)]
pub struct MpInstance {
    _private: [u8; 0],
}

/// Rust file finder called by mplib: write a NUL-free path into `buf`
/// (capacity `cap`) and return its length, or return -1 if not found.
pub type FindCb = unsafe extern "C" fn(
    ud: *mut c_void,
    name: *const c_char,
    mode: *const c_char,
    ftype: c_int,
    buf: *mut c_char,
    cap: usize,
) -> c_long;

extern "C" {
    pub fn mpf_new(
        math: *const c_char,
        ini_version: c_int,
        find: Option<FindCb>,
        ud: *mut c_void,
    ) -> *mut MpInstance;
    pub fn mpf_execute(mp: *mut MpInstance, s: *const c_char, len: usize) -> c_int;
    pub fn mpf_finish(mp: *mut MpInstance) -> c_int;
    pub fn mpf_term_out(mp: *mut MpInstance, len: *mut usize) -> *const c_char;
    pub fn mpf_error_out(mp: *mut MpInstance, len: *mut usize) -> *const c_char;

    pub fn mpf_first_figure(mp: *mut MpInstance) -> *mut c_void;
    pub fn mpf_figure_next(fig: *mut c_void) -> *mut c_void;
    pub fn mpf_figure_charcode(fig: *mut c_void) -> c_int;
    pub fn mpf_figure_bbox(fig: *mut c_void, out: *mut c_double);
    pub fn mpf_figure_metrics(fig: *mut c_void, out: *mut c_double);
}
