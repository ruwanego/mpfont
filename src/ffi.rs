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

/// Rust file finder called by mplib: write the path into `buf` (capacity
/// `cap`) and return its length, or return -1 if the file is not found.
pub type FindCb = unsafe extern "C" fn(
    ud: *mut c_void,
    name: *const c_char,
    mode: *const c_char,
    ftype: c_int,
    buf: *mut c_char,
    cap: usize,
) -> c_long;

extern "C" {
    // options handle
    pub fn mpf_opts_new() -> *mut c_void;
    pub fn mpf_opts_set_int(opts: *mut c_void, key: *const c_char, value: c_int) -> c_int;
    pub fn mpf_opts_set_str(opts: *mut c_void, key: *const c_char, value: *const c_char) -> c_int;
    pub fn mpf_opts_set_finder(opts: *mut c_void, find: Option<FindCb>, ud: *mut c_void);
    pub fn mpf_opts_free(opts: *mut c_void);

    // instance
    pub fn mpf_new(opts: *mut c_void) -> *mut MpInstance;
    pub fn mpf_status(mp: *mut MpInstance) -> c_int;
    pub fn mpf_run(mp: *mut MpInstance) -> c_int;
    pub fn mpf_execute(mp: *mut MpInstance, s: *const c_char, len: usize) -> c_int;
    pub fn mpf_set_internal(
        mp: *mut MpInstance,
        name: *const c_char,
        value: *const c_char,
        isstring: c_int,
    );
    pub fn mpf_finish(mp: *mut MpInstance) -> c_int;
    pub fn mpf_term_out(mp: *mut MpInstance, len: *mut usize) -> *const c_char;
    pub fn mpf_error_out(mp: *mut MpInstance, len: *mut usize) -> *const c_char;

    // figures (library mode): a detached list, freed with mpf_free_figures
    pub fn mpf_take_figures(mp: *mut MpInstance) -> *mut c_void;
    pub fn mpf_free_figures(mp: *mut MpInstance, list: *mut c_void);
    /// Tracked mplib blocks alive on this thread (src/alloc.c; tests).
    pub fn mpf_thread_live() -> std::os::raw::c_long;
    pub fn mpf_figure_next(fig: *mut c_void) -> *mut c_void;
    pub fn mpf_figure_charcode(fig: *mut c_void) -> c_int;
    pub fn mpf_figure_bbox(fig: *mut c_void, out: *mut c_double);
    pub fn mpf_figure_metrics(fig: *mut c_void, out: *mut c_double);
    pub fn mpf_figure_objects(fig: *mut c_void) -> *mut c_void;

    // graphic objects and paths
    pub fn mpf_object_next(obj: *mut c_void) -> *mut c_void;
    pub fn mpf_object_type(obj: *mut c_void) -> c_int;
    pub fn mpf_object_path(obj: *mut c_void) -> *mut c_void;
    pub fn mpf_object_pen(obj: *mut c_void) -> *mut c_void;
    pub fn mpf_object_prescript(obj: *mut c_void) -> *const c_char;
    pub fn mpf_object_postscript(obj: *mut c_void) -> *const c_char;
    pub fn mpf_knot(k: *mut c_void, out: *mut c_double, left_type: *mut c_int, right_type: *mut c_int) -> *mut c_void;
    pub fn mpf_text(obj: *mut c_void, len: *mut usize, font: *mut *const c_char, out: *mut c_double) -> *const c_char;
}
