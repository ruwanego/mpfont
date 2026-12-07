//! Safe wrapper around one mplib instance.

use std::ffi::CString;
use std::ptr;

use crate::ffi;

/// mplib's `history` values after a run.
pub const SPOTLESS: i32 = 0;
pub const WARNING_ISSUED: i32 = 1;

pub struct Figure {
    pub charcode: i32,
    /// minx, miny, maxx, maxy
    pub bbox: [f64; 4],
    /// width, height, depth, italic correction
    pub metrics: [f64; 4],
}

pub struct Mp {
    raw: *mut ffi::MpInstance,
}

impl Mp {
    /// `math`: "scaled", "double" or "decimal". `ini`: start without a
    /// format (all MetaPost runs in mpfont start this way).
    pub fn new(math: &str, ini: bool) -> Result<Mp, String> {
        let c_math = CString::new(math).map_err(|e| e.to_string())?;
        let raw = unsafe { ffi::mpf_new(c_math.as_ptr(), ini as i32, None, ptr::null_mut()) };
        if raw.is_null() {
            return Err(format!(
                "cannot start MetaPost with numbersystem \"{math}\" (available: scaled, double, decimal)"
            ));
        }
        Ok(Mp { raw })
    }

    /// Run MetaPost source text; returns mplib's history value.
    pub fn execute(&mut self, src: &str) -> i32 {
        unsafe { ffi::mpf_execute(self.raw, src.as_ptr().cast(), src.len()) }
    }

    pub fn term_out(&self) -> String {
        let mut len = 0usize;
        let data = unsafe { ffi::mpf_term_out(self.raw, &mut len) };
        bytes_to_string(data, len)
    }

    pub fn error_out(&self) -> String {
        let mut len = 0usize;
        let data = unsafe { ffi::mpf_error_out(self.raw, &mut len) };
        bytes_to_string(data, len)
    }

    /// All figures shipped out so far, in shipout order.
    pub fn figures(&self) -> Vec<Figure> {
        let mut out = Vec::new();
        let mut fig = unsafe { ffi::mpf_first_figure(self.raw) };
        while !fig.is_null() {
            let mut bbox = [0.0; 4];
            let mut metrics = [0.0; 4];
            unsafe {
                ffi::mpf_figure_bbox(fig, bbox.as_mut_ptr());
                ffi::mpf_figure_metrics(fig, metrics.as_mut_ptr());
                out.push(Figure { charcode: ffi::mpf_figure_charcode(fig), bbox, metrics });
                fig = ffi::mpf_figure_next(fig);
            }
        }
        out
    }
}

impl Drop for Mp {
    fn drop(&mut self) {
        unsafe {
            ffi::mpf_finish(self.raw);
        }
    }
}

fn bytes_to_string(data: *const std::os::raw::c_char, len: usize) -> String {
    if data.is_null() || len == 0 {
        return String::new();
    }
    let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) };
    String::from_utf8_lossy(bytes).into_owned()
}
