//! Safe wrapper around one mplib instance.

use std::ffi::CString;
use std::os::raw::c_void;

use crate::ffi;
use crate::finder::{self, Finder};

/// mplib `history` values.
pub const SPOTLESS: i32 = 0;
pub const WARNING_ISSUED: i32 = 1;

/// How mplib does I/O.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Io {
    /// Like `mpost`: terminal, real files, log file, EPS/SVG written by the
    /// standard backend.
    Files,
    /// Library mode: output collected in memory; shipped figures kept as
    /// edge objects for mpfont's own writers.
    Library,
}

pub struct Config {
    pub io: Io,
    /// "scaled", "double" or "decimal"
    pub math: String,
    /// Start without preloading `mem_name` (mpost `-ini`).
    pub ini: bool,
    /// Preload file when not `ini` (mpost default: "mpost" = `input plain`).
    pub mem_name: Option<String>,
    pub interaction: Option<String>,
    pub command_line: Option<String>,
    pub job_name: Option<String>,
    pub halt_on_error: bool,
    pub file_line_error_style: bool,
    /// Log line widths (mpost reads these from texmf.cnf); None = mplib default.
    pub error_line: Option<i32>,
    pub half_error_line: Option<i32>,
    pub max_print_line: Option<i32>,
    pub finder: Finder,
}

pub struct Figure {
    pub charcode: i32,
    /// minx, miny, maxx, maxy
    pub bbox: [f64; 4],
    /// width, height, depth, italic correction
    pub metrics: [f64; 4],
}

pub struct Mp {
    raw: *mut ffi::MpInstance,
    // mplib calls back into this through a raw pointer: keep it boxed and
    // alive until mpf_finish has run (see Drop).
    _finder: Box<Finder>,
}

fn cstr(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| format!("NUL byte in {s:?}"))
}

impl Mp {
    pub fn new(cfg: Config) -> Result<Mp, String> {
        let finder = Box::new(cfg.finder);
        unsafe {
            let opts = ffi::mpf_opts_new();
            if opts.is_null() {
                return Err("out of memory".into());
            }
            let set_int = |key: &str, v: i32| -> Result<(), String> {
                let k = cstr(key)?;
                if ffi::mpf_opts_set_int(opts, k.as_ptr(), v) != 0 {
                    return Err(format!("bad option {key}={v}"));
                }
                Ok(())
            };
            let set_str = |key: &str, v: &str| -> Result<(), String> {
                let (k, val) = (cstr(key)?, cstr(v)?);
                if ffi::mpf_opts_set_str(opts, k.as_ptr(), val.as_ptr()) != 0 {
                    return Err(format!("bad option {key}={v:?}"));
                }
                Ok(())
            };
            let result = (|| {
                set_int("noninteractive", (cfg.io == Io::Library) as i32)?;
                set_int("ini_version", cfg.ini as i32)?;
                set_int("halt_on_error", cfg.halt_on_error as i32)?;
                set_int("file_line_error_style", cfg.file_line_error_style as i32)?;
                for (key, value) in [
                    ("error_line", cfg.error_line),
                    ("half_error_line", cfg.half_error_line),
                    ("max_print_line", cfg.max_print_line),
                ] {
                    if let Some(v) = value {
                        set_int(key, v)?;
                    }
                }
                set_str("math", &cfg.math).map_err(|_| {
                    format!(
                        "numbersystem \"{}\" is not available (available: scaled, double, decimal)",
                        cfg.math
                    )
                })?;
                if let Some(i) = &cfg.interaction {
                    set_str("interaction", i).map_err(|_| {
                        format!("interaction \"{i}\" is not one of batchmode, nonstopmode, scrollmode, errorstopmode")
                    })?;
                }
                if let Some(m) = &cfg.mem_name {
                    set_str("mem_name", m)?;
                }
                if let Some(c) = &cfg.command_line {
                    set_str("command_line", c)?;
                }
                if let Some(j) = &cfg.job_name {
                    set_str("job_name", j)?;
                }
                Ok(())
            })();
            if let Err(e) = result {
                ffi::mpf_opts_free(opts);
                return Err(e);
            }
            let ud = &*finder as *const Finder as *mut c_void;
            ffi::mpf_opts_set_finder(opts, Some(finder::find_cb), ud);
            let raw = ffi::mpf_new(opts);
            if raw.is_null() {
                return Err("MetaPost failed to initialize".into());
            }
            Ok(Mp { raw, _finder: finder })
        }
    }

    /// History after initialization (preload errors show up here).
    pub fn status(&self) -> i32 {
        unsafe { ffi::mpf_status(self.raw) }
    }

    /// mpost `-s name=value`.
    pub fn set_internal(&mut self, name: &str, value: &str, is_string: bool) -> Result<(), String> {
        let (n, v) = (cstr(name)?, cstr(value)?);
        unsafe { ffi::mpf_set_internal(self.raw, n.as_ptr(), v.as_ptr(), is_string as i32) };
        Ok(())
    }

    /// File mode: run the configured command line to the end.
    pub fn run(&mut self) -> i32 {
        unsafe { ffi::mpf_run(self.raw) }
    }

    /// Library mode: run MetaPost source text; returns the history.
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

    /// Library mode: all figures shipped out so far, in shipout order.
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

    /// Ends the job (mpost calls mp_finish after mp_run); returns history.
    pub fn finish(mut self) -> i32 {
        let history = unsafe { ffi::mpf_finish(self.raw) };
        self.raw = std::ptr::null_mut();
        history
    }
}

impl Drop for Mp {
    fn drop(&mut self) {
        // Fields drop after this body, so the finder outlives mplib.
        if !self.raw.is_null() {
            unsafe {
                ffi::mpf_finish(self.raw);
            }
        }
    }
}

/// Parse mpost's `-s` argument: `name=value`, `name="string"`, or `name`
/// (= 1). Returns (name, value, is_string).
pub fn parse_set(arg: &str) -> Result<(String, String, bool), String> {
    let (name, value) = match arg.split_once('=') {
        None => (arg, "1"),
        Some((n, v)) => (n, v),
    };
    if name.is_empty() {
        return Err(format!("-s {arg:?}: missing internal name"));
    }
    if let Some(inner) = value.strip_prefix('"') {
        // mpost strips the opening quote and the last character.
        let inner = inner.strip_suffix('"').unwrap_or(inner);
        return Ok((name.to_string(), inner.to_string(), true));
    }
    Ok((name.to_string(), value.to_string(), false))
}

fn bytes_to_string(data: *const std::os::raw::c_char, len: usize) -> String {
    if data.is_null() || len == 0 {
        return String::new();
    }
    let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) };
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::parse_set;

    #[test]
    fn set_parsing_matches_mpost() {
        assert_eq!(parse_set("jobname=\"config/Bold.mp\"").unwrap(), ("jobname".into(), "config/Bold.mp".into(), true));
        assert_eq!(parse_set("thick=12").unwrap(), ("thick".into(), "12".into(), false));
        assert_eq!(parse_set("debug").unwrap(), ("debug".into(), "1".into(), false));
        assert!(parse_set("=3").is_err());
    }
}
