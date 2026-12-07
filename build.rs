//! Build the mplib C core for the Rust binary.
//!
//! 1. Build `mpf-ctangle` for the host from vendored CWEB (vendor/cweb), with
//!    table sizes raised to TeX Live's values (stock limits fail on mp.w).
//! 2. Tangle the needed mplib CWEB units (vendor/mplib/*.w) into OUT_DIR/gen.
//! 3. Compile the tangled C + mplib's plain C + mpfont's shims, stubs and glue
//!    for the target with the `cc` crate.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// mplib CWEB units: core, scaled/double/decimal math, strings,
/// edge-object export (psout), SVG backend (linked by mp.c), TFM input.
const WEBS: [&str; 8] = [
    "mp", "mpmath", "mpmathdouble", "mpmathdecimal", "mpstrings", "psout", "svgout", "tfmin",
];

/// Plain C files shipped in vendor/mplib.
const UTIL: [&str; 3] = ["avl.c", "decNumber.c", "decContext.c"];

/// Compiled with the real malloc/free (src/untracked/): mpmathdecimal keeps a
/// process-wide factorial cache that must outlive an instance.
const UNTRACKED: [&str; 3] = ["mpmathdecimal", "decNumber", "decContext"];

/// CWEB capacities (texk/web2c/cwebdir/{comm,ctang}-w2c.ch in TeX Live).
/// max_texts, max_sections and max_names must stay below 10240.
const CWEB_DEFS: [(&str, &str); 8] = [
    ("max_file_name_length", "1024"),
    ("buf_size", "1000"),
    ("max_bytes", "1000000"),
    ("max_names", "10239"),
    ("max_sections", "10239"),
    ("max_texts", "10239"),
    ("max_toks", "1000000"),
    ("hash_size", "8501"),
];

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());

    for dir in ["vendor/cweb", "vendor/mplib", "shim", "src/glue.c", "src/stubs.c", "src/alloc.c", "src/untracked"] {
        println!("cargo:rerun-if-changed={}", root.join(dir).display());
    }

    let ctangle = build_ctangle(&root, &out);
    let gen = tangle(&root, &out, &ctangle);
    compile_core(&root, &gen);
}

/// Copy ctangle.c/common.c with patched capacities and compile for the host.
fn build_ctangle(root: &Path, out: &Path) -> PathBuf {
    let dir = out.join("cweb");
    fs::create_dir_all(&dir).unwrap();
    let mut srcs = Vec::new();
    for name in ["ctangle.c", "common.c"] {
        let text = fs::read_to_string(root.join("vendor/cweb").join(name)).unwrap();
        let patched: Vec<String> = text
            .lines()
            .map(|line| {
                for (macro_name, value) in CWEB_DEFS {
                    let prefix = format!("#define {macro_name} ");
                    if line.starts_with(&prefix) {
                        return format!("{prefix}{value}");
                    }
                }
                line.to_string()
            })
            .collect();
        let dst = dir.join(name);
        fs::write(&dst, patched.join("\n") + "\n").unwrap();
        srcs.push(dst);
    }

    let host = env::var("HOST").unwrap();
    let exe = dir.join(if host.contains("windows") { "mpf-ctangle.exe" } else { "mpf-ctangle" });
    let compiler = cc::Build::new()
        .target(&host)
        .host(&host)
        .opt_level(2)
        .warnings(false)
        .cargo_metadata(false)
        .get_compiler();
    let mut cmd = compiler.to_command();
    if compiler.is_like_msvc() {
        cmd.arg(format!("/Fe{}", exe.display())).arg(format!("/Fo{}\\", dir.display()));
    } else {
        cmd.arg("-o").arg(&exe);
    }
    cmd.args(&srcs);
    run(cmd, "build mpf-ctangle");
    exe
}

/// Tangle every unit into OUT_DIR/gen; returns that directory.
fn tangle(root: &Path, out: &Path, ctangle: &Path) -> PathBuf {
    let gen = out.join("gen");
    fs::create_dir_all(&gen).unwrap();
    let vendor = root.join("vendor/mplib");
    for web in WEBS {
        let mut cmd = Command::new(ctangle);
        cmd.current_dir(&gen)
            .env("CWEBINPUTS", &vendor)
            .arg("-bhp")
            .arg(vendor.join(format!("{web}.w")))
            .arg("-")
            .arg(format!("{web}.c"));
        run(cmd, &format!("ctangle {web}.w"));
    }
    gen
}

fn compile_core(root: &Path, gen: &Path) {
    let mut build = cc::Build::new();
    build
        .include(root.join("shim"))
        .include(gen)
        .include(root.join("vendor/mplib"))
        .flag_if_supported("-std=gnu11")
        // Upstream code: its warnings are not actionable here.
        .warnings(false)
        .flag_if_supported("-w")
        // Allocation tracking: mplib leaves macro/variable nodes allocated
        // after mp_finish; see shim/mpf_alloc.h and src/alloc.c.
        .flag("-include")
        .flag(root.join("shim/mpf_alloc.h").to_str().expect("UTF-8 path"));
    for web in WEBS {
        if UNTRACKED.contains(&web) {
            continue;
        }
        build.file(gen.join(format!("{web}.c")));
    }
    for util in UTIL {
        if UNTRACKED.contains(&util.trim_end_matches(".c")) {
            continue;
        }
        build.file(root.join("vendor/mplib").join(util));
    }
    for name in UNTRACKED {
        build.file(root.join(format!("src/untracked/untracked_{name}.c")));
    }
    build.file(root.join("src/alloc.c"));
    build.file(root.join("src/stubs.c"));
    build.file(root.join("src/glue.c"));
    build.compile("mplibcore");

    if !env::var("CARGO_CFG_TARGET_OS").unwrap().eq("windows") {
        println!("cargo:rustc-link-lib=m");
    }
}

fn run(mut cmd: Command, what: &str) {
    let status = cmd
        .status()
        .unwrap_or_else(|e| panic!("{what}: cannot start {:?}: {e}", cmd.get_program()));
    if !status.success() {
        panic!("{what} failed with {status}");
    }
}
