//! File lookup for mplib, replacing kpathsea.
//!
//! Reading: a name with a directory part is used as given; a bare name is
//! looked up in the current directory, then each `-I` directory in order, then
//! the embedded files. Writing: the name is used as given.

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_long, c_void};
use std::path::{Path, PathBuf};

pub struct Finder {
    pub include: Vec<PathBuf>,
    pub embedded: Option<PathBuf>,
}

impl Finder {
    pub fn find(&self, name: &str, mode: &str) -> Option<PathBuf> {
        let path = Path::new(name);
        if !mode.starts_with('r') {
            return Some(path.to_path_buf());
        }
        // Like kpathsea: only absolute and explicitly relative names are not
        // searched; `config/Bold.mp` is looked up in every directory.
        let explicit = path.is_absolute() || ["./", "../", ".\\", "..\\"].iter().any(|p| name.starts_with(p));
        if explicit {
            return path.is_file().then(|| path.to_path_buf());
        }
        if path.is_file() {
            return Some(path.to_path_buf());
        }
        self.include
            .iter()
            .chain(self.embedded.iter())
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
    }
}

/// `mpf_find_cb` implementation; `ud` points to a live `Finder`.
pub unsafe extern "C" fn find_cb(
    ud: *mut c_void,
    name: *const c_char,
    mode: *const c_char,
    _ftype: c_int,
    buf: *mut c_char,
    cap: usize,
) -> c_long {
    let finder = &*(ud as *const Finder);
    let name = CStr::from_ptr(name).to_string_lossy();
    let mode = CStr::from_ptr(mode).to_string_lossy();
    let Some(found) = finder.find(&name, &mode) else {
        return -1;
    };
    let text = found.to_string_lossy();
    let bytes = text.as_bytes();
    if bytes.len() >= cap {
        return -1;
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf.cast::<u8>(), bytes.len());
    bytes.len() as c_long
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn lookup_order_and_write_mode() {
        let base = std::env::temp_dir().join(format!("mpfont-finder-{}", std::process::id()));
        let inc = base.join("inc");
        let emb = base.join("emb");
        fs::create_dir_all(&inc).unwrap();
        fs::create_dir_all(&emb).unwrap();
        fs::write(inc.join("a.mp"), "inc").unwrap();
        fs::write(emb.join("a.mp"), "emb").unwrap();
        fs::write(emb.join("b.mp"), "emb").unwrap();
        let f = Finder { include: vec![inc.clone()], embedded: Some(emb.clone()) };

        assert_eq!(f.find("a.mp", "r"), Some(inc.join("a.mp")), "-I before embedded");
        assert_eq!(f.find("b.mp", "r"), Some(emb.join("b.mp")), "embedded fallback");
        assert_eq!(f.find("missing.mp", "r"), None);
        assert_eq!(f.find("out.svg", "w"), Some(PathBuf::from("out.svg")), "write as given");
        let abs = inc.join("a.mp");
        assert_eq!(f.find(abs.to_str().unwrap(), "r"), Some(abs.clone()), "path used as given");

        fs::remove_dir_all(&base).unwrap();
    }
}
