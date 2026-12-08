//! MetaPost files embedded in the binary (mp/), so mpfont needs no TeX
//! installation. They are written once to a per-version cache directory and
//! found there by the file finder after the user's own directories.

use std::fs;
use std::io;
use std::path::PathBuf;

/// (file name, contents). Licenses: see THIRD_PARTY.md.
pub const FILES: &[(&str, &[u8])] = &[
    ("mpost.mp", include_bytes!("../mp/mpost.mp")),
    ("plain.mp", include_bytes!("../mp/plain.mp")),
    ("mfplain.mp", include_bytes!("../mp/mfplain.mp")),
    ("plain_ex.mp", include_bytes!("../mp/plain_ex.mp")),
    ("cmr10.tfm", include_bytes!("../mp/cmr10.tfm")),
];

/// Writes the embedded files to `<cache>/mpfont/<version>/` (rewriting any
/// file whose contents differ) and returns that directory.
pub fn materialize() -> io::Result<PathBuf> {
    let dir = cache_root().join("mpfont").join(env!("CARGO_PKG_VERSION"));
    fs::create_dir_all(&dir)?;
    for (name, bytes) in FILES {
        let path = dir.join(name);
        let up_to_date = fs::read(&path).map(|old| old == *bytes).unwrap_or(false);
        if !up_to_date {
            // Write to a temp name and rename, so a parallel run never reads
            // a half-written file.
            let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
            fs::write(&tmp, bytes)?;
            fs::rename(&tmp, &path)?;
        }
    }
    Ok(dir)
}

fn cache_root() -> PathBuf {
    let from_env = |key: &str| std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        if let Some(p) = from_env("LOCALAPPDATA") {
            return p;
        }
    } else {
        if let Some(p) = from_env("XDG_CACHE_HOME") {
            return p;
        }
        if let Some(home) = from_env("HOME") {
            return home.join(".cache");
        }
    }
    std::env::temp_dir()
}
