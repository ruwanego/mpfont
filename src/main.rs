//! mpfont: standalone MetaPost compiler for type design.
//!
//! Step 5a: FFI probe only. Runs one primitive MetaPost job through the
//! embedded mplib and prints the shipped figures (same job as
//! src/linkprobe.c, so both outputs can be compared).

mod ffi;
mod mp;

use std::process::ExitCode;

/// Primitives only: no plain.mp is loaded yet.
const PROBE_JOB: &str = "delimiters (); charcode:=65; picture p; p:=nullpicture; \
     addto p contour (0,0)..(100,0)..(100,100)..cycle; shipout p; end.";

fn main() -> ExitCode {
    let math = std::env::args().nth(1).unwrap_or_else(|| "scaled".to_string());
    let mut mp = match mp::Mp::new(&math, true) {
        Ok(mp) => mp,
        Err(e) => {
            eprintln!("mpfont: {e}");
            return ExitCode::FAILURE;
        }
    };
    let history = mp.execute(PROBE_JOB);
    let figures = mp.figures();
    for f in &figures {
        println!(
            "figure charcode={} bbox=({},{})-({},{})",
            f.charcode, f.bbox[0], f.bbox[1], f.bbox[2], f.bbox[3]
        );
    }
    println!("math={math} history={history} figures={}", figures.len());
    print!("--- term_out ---\n{}", mp.term_out());
    if history <= mp::WARNING_ISSUED && figures.len() == 1 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
