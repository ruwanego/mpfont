//! `mpfont build`: MetaPost glyph files → one UFO. `collect` is shared with
//! `mpfont preview`, so the preview shows exactly what goes into the UFO.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::figure::{Figure, Object};
use crate::finder::Finder;
use crate::mp::{self, Config, Io, Mp};
use crate::{resources, ufo};

/// How each glyph file is run.
#[derive(Clone)]
pub struct RunOptions {
    pub mem: String,
    pub numbersystem: String,
    pub include: Vec<PathBuf>,
    pub sets: Vec<(String, String, bool)>,
    /// Added to every glyph's coordinates after conversion (`--shift`).
    pub shift: (f64, f64),
}

pub struct BuildOptions {
    pub inputs: Vec<PathBuf>,
    pub output: PathBuf,
    pub family: String,
    pub style: String,
    pub upm: u32,
    pub run: RunOptions,
}

/// One glyph as it goes into the UFO.
pub struct GlyphOut {
    pub name: String,
    pub codepoints: Vec<char>,
    pub file: PathBuf,
    pub data: ufo::GlyphData,
}

/// A message about one input file.
pub struct Problem {
    pub file: PathBuf,
    pub message: String,
}

pub struct Collected {
    pub files: usize,
    pub glyphs: Vec<GlyphOut>,
    /// MetaPost errors (with transcript), unnamed figures, duplicate names
    pub errors: Vec<Problem>,
    pub warnings: Vec<Problem>,
}

/// Runs every glyph file and converts its figures. Fails only when the
/// inputs cannot be used at all; per-file problems are collected.
pub fn collect(inputs: &[PathBuf], run: &RunOptions) -> Result<Collected, String> {
    let files = collect_inputs(inputs)?;
    if files.is_empty() {
        return Err("no .mp files in the inputs".into());
    }
    let embedded =
        resources::materialize().map_err(|e| format!("cannot write embedded MetaPost files: {e}"))?;
    let mut out = Collected { files: files.len(), glyphs: Vec::new(), errors: Vec::new(), warnings: Vec::new() };
    let mut origin: HashMap<String, PathBuf> = HashMap::new();
    for file in &files {
        let problem = |message: String| Problem { file: file.clone(), message };
        let (figures, transcript) = run_file(file, run, &embedded)?;
        if let Some(t) = transcript {
            out.errors.push(problem(format!("MetaPost errors:
{t}")));
        }
        if figures.is_empty() {
            out.warnings.push(problem("no figure shipped out (beginfig ... endfig)".into()));
        }
        let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let single = figures.len() == 1;
        for fig in &figures {
            let Some(name) = glyph_name(fig, &stem, single) else {
                out.errors.push(problem(format!("figure {}: no glyph name (add special \"glyph:NAME\")", fig.charcode)));
                continue;
            };
            if let Some(first) = origin.get(&name) {
                out.errors.push(problem(format!("glyph {name:?} already defined in {}; skipped", first.display())));
                continue;
            }
            origin.insert(name.clone(), file.clone());
            let mut data = ufo::glyph_data(fig);
            data.translate(run.shift.0, run.shift.1);
            for w in &data.warnings {
                out.warnings.push(problem(format!("{name}: {w}")));
            }
            let codepoints = codepoints(fig, &name);
            out.glyphs.push(GlyphOut { name, codepoints, file: file.clone(), data });
        }
    }
    Ok(out)
}

pub fn build(opts: BuildOptions) -> Result<ExitCode, String> {
    let files = collect_inputs(&opts.inputs)?;
    check_output(&opts.output, &files)?;
    let collected = collect(&opts.inputs, &opts.run)?;
    for w in &collected.warnings {
        eprintln!("{}: {}", w.file.display(), w.message);
    }
    for e in &collected.errors {
        eprintln!("{}: {}", e.file.display(), e.message);
    }

    let renamed = write_ufo(&opts.output, &opts.family, &opts.style, opts.upm, &collected.glyphs)?;
    println!("{} glyphs from {} files → {}", collected.glyphs.len(), collected.files, opts.output.display());
    print_renamed(renamed);
    if !collected.errors.is_empty() {
        eprintln!("{} error(s)", collected.errors.len());
        return Ok(ExitCode::from(1));
    }
    Ok(ExitCode::SUCCESS)
}

/// Writes one UFO (replacing `out`; see `check_output`). Non-ASCII glyph
/// names are written in their ASCII form (`ufo::ascii_names`); returns how
/// many.
pub fn write_ufo(out: &Path, family: &str, style: &str, upm: u32, glyphs: &[GlyphOut]) -> Result<usize, String> {
    let ascii: HashMap<String, String> = ufo::ascii_names(glyphs.iter().map(|g| g.name.as_str())).into_iter().collect();
    let mut font = norad::Font::new();
    font.font_info.family_name = Some(family.to_string());
    font.font_info.style_name = Some(style.to_string());
    font.font_info.units_per_em = Some(upm.into());
    for g in glyphs {
        let mut glyph = norad::Glyph::new(ascii.get(&g.name).unwrap_or(&g.name));
        glyph.width = g.data.width;
        glyph.contours = g.data.contours.clone();
        glyph.anchors = g.data.anchors.clone();
        glyph.codepoints = norad::Codepoints::new(g.codepoints.iter().copied());
        font.default_layer_mut().insert_glyph(glyph);
    }
    font.save(out).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(ascii.len())
}

pub fn print_renamed(renamed: usize) {
    if renamed > 0 {
        println!("{renamed} non-ASCII glyph name(s) written as uniXXXX names (fontmake needs ASCII names)");
    }
}

/// Directories contribute their *.mp files (not recursive), sorted by name.
pub fn collect_inputs(inputs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for input in inputs {
        if input.is_dir() {
            let mut found: Vec<PathBuf> = std::fs::read_dir(input)
                .map_err(|e| format!("{}: {e}", input.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "mp"))
                .collect();
            found.sort();
            files.extend(found);
        } else if input.is_file() {
            files.push(input.clone());
        } else {
            return Err(format!("{}: no such file or directory", input.display()));
        }
    }
    Ok(files)
}

/// norad replaces the output directory as a whole, so only an existing UFO
/// that holds none of the inputs may be replaced.
pub fn check_output(out: &Path, files: &[PathBuf]) -> Result<(), String> {
    if !out.exists() {
        return Ok(());
    }
    if !out.join("metainfo.plist").is_file() {
        return Err(format!("{} exists and is not a UFO; not replacing it", out.display()));
    }
    let out_abs = std::fs::canonicalize(out).map_err(|e| e.to_string())?;
    for f in files {
        if std::fs::canonicalize(f).map(|f| f.starts_with(&out_abs)).unwrap_or(false) {
            return Err(format!("input {} is inside the output {}", f.display(), out.display()));
        }
    }
    Ok(())
}

/// Runs one glyph file in its own MetaPost instance (like one mpost run per
/// file in Nupuram's Makefile). Returns the figures, and the MetaPost
/// transcript if there were errors.
fn run_file(file: &Path, opts: &RunOptions, embedded: &Path) -> Result<(Vec<Figure>, Option<String>), String> {
    let path = file.to_string_lossy().replace('\\', "/");
    if path.contains(';') || path.contains('%') || path.contains('"') {
        return Err(format!("{}: MetaPost cannot input a path containing ; % or \"", file.display()));
    }
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut include = vec![file.parent().map(Path::to_path_buf).unwrap_or_default()];
    include.extend(opts.include.iter().cloned());
    let finder = Finder { include, embedded: Some(embedded.to_path_buf()) };
    // mplib falls back to plain with only a terminal note; here that would
    // quietly build every glyph with the wrong macros.
    let mem_file = if opts.mem.ends_with(".mp") { opts.mem.clone() } else { format!("{}.mp", opts.mem) };
    if finder.find(&mem_file, "r").is_none() {
        return Err(format!("preload file {mem_file} not found (--mem {})", opts.mem));
    }
    let mut mp = Mp::new(Config {
        io: Io::Library,
        math: opts.numbersystem.clone(),
        ini: false,
        mem_name: Some(opts.mem.clone()),
        interaction: None,
        command_line: None,
        job_name: Some(stem),
        halt_on_error: false,
        file_line_error_style: true,
        error_line: None,
        half_error_line: None,
        max_print_line: None,
        finder,
    })?;
    if mp.status() > mp::WARNING_ISSUED {
        return Err(format!("MetaPost preload {:?} failed:\n{}", opts.mem, mp.term_out()));
    }
    // The first execute starts the job, which sets the `jobname` internal
    // from job_name; -s values go in after that, so `-s jobname=...` holds
    // (Nupuram selects its master with it), as with mpost.
    mp.execute("%");
    if opts.mem.trim_end_matches(".mp") == "mfplain" {
        // mfplain's charwd is in points (sharp units); the outlines are in
        // pixels scaled by bp_per_pixel. endchar sets chardx (the width in
        // pixels) just before shipit: pass it on as the advance.
        mp.execute(MFPLAIN_ADVANCE);
    }
    let mut transcript = mp.term_out();
    for (name, value, is_string) in &opts.sets {
        mp.set_internal(name, value, *is_string)?;
    }
    let history = mp.execute(&format!("input \"{path}\";"));
    transcript.push_str(&mp.term_out());
    let figures = mp.take_figures();
    mp.finish();
    let errors = (history > mp::WARNING_ISSUED).then(|| transcript.trim_end().to_string());
    Ok((figures, errors))
}

/// `special "glyph:NAME"`; else the file name if the file has one figure;
/// else uniXXXX from the charcode.
fn glyph_name(fig: &Figure, stem: &str, single: bool) -> Option<String> {
    if let Some(n) = special_value(fig, "glyph:") {
        return Some(n);
    }
    if single && !stem.is_empty() {
        return Some(stem.to_string());
    }
    (fig.charcode >= 0).then(|| format!("uni{:04X}", fig.charcode))
}

/// `special "unicode:0D15[,0D16]"` (hex); else from the glyph name.
fn codepoints(fig: &Figure, name: &str) -> Vec<char> {
    match special_value(fig, "unicode:") {
        Some(list) => list
            .split(',')
            .filter_map(|h| u32::from_str_radix(h.trim().trim_start_matches("U+"), 16).ok())
            .filter_map(char::from_u32)
            .collect(),
        None => ufo::codepoints_for_name(name),
    }
}

fn special_value(fig: &Figure, prefix: &str) -> Option<String> {
    fig.special_value(prefix)
}

/// Run after mfplain is loaded: every shipped character gets
/// `special "advance:W"` with its width in output units.
const MFPLAIN_ADVANCE: &str = "let mpfont_shipit_ = shipit; def shipit = if proofing>=0: special \"advance:\" & decimal (chardx*bp_per_pixel); fi mpfont_shipit_ enddef;";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_apply_after_job_start() {
        let dir = std::env::temp_dir().join(format!("mpfont-test-sets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("x.mp");
        std::fs::write(&file, "beginfig(1); fill unitsquare scaled 10; special \"glyph:\" & jobname; endfig;
").unwrap();
        let run = RunOptions {
            mem: "plain".into(),
            numbersystem: "scaled".into(),
            include: vec![],
            sets: vec![("jobname".into(), "config/Bold.mp".into(), true)],
            shift: (0.0, 0.0),
        };
        let c = collect(&[file], &run).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert!(c.errors.is_empty(), "{}", c.errors.iter().map(|e| e.message.as_str()).collect::<String>());
        assert_eq!(c.glyphs[0].name, "config/Bold.mp");
    }
}
