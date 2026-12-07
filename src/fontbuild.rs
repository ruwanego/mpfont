//! `mpfont build`: MetaPost glyph files → one UFO.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::figure::{Figure, Object};
use crate::finder::Finder;
use crate::mp::{self, Config, Io, Mp};
use crate::{resources, ufo};

pub struct BuildOptions {
    pub inputs: Vec<PathBuf>,
    pub output: PathBuf,
    pub family: String,
    pub style: String,
    pub upm: u32,
    pub mem: String,
    pub numbersystem: String,
    pub include: Vec<PathBuf>,
    pub sets: Vec<(String, String, bool)>,
}

pub fn build(opts: BuildOptions) -> Result<ExitCode, String> {
    let files = collect_inputs(&opts.inputs)?;
    if files.is_empty() {
        return Err("no .mp files in the inputs".into());
    }
    check_output(&opts.output, &files)?;
    let embedded =
        resources::materialize().map_err(|e| format!("cannot write embedded MetaPost files: {e}"))?;

    let mut font = norad::Font::new();
    font.font_info.family_name = Some(opts.family.clone());
    font.font_info.style_name = Some(opts.style.clone());
    font.font_info.units_per_em = Some(opts.upm.into());

    let mut origin: HashMap<String, PathBuf> = HashMap::new();
    let mut failed_files = 0;
    let mut glyph_count = 0;
    for file in &files {
        let (figures, ok) = run_file(file, &opts, &embedded)?;
        if !ok {
            failed_files += 1;
        }
        let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if figures.is_empty() {
            eprintln!("{}: no figure shipped out (beginfig ... endfig)", file.display());
        }
        let single = figures.len() == 1;
        for fig in &figures {
            let Some(name) = glyph_name(fig, &stem, single) else {
                eprintln!("{}: figure {}: no glyph name (add special \"glyph:NAME\")", file.display(), fig.charcode);
                failed_files += 1;
                continue;
            };
            if let Some(first) = origin.insert(name.clone(), file.clone()) {
                return Err(format!("glyph {name:?} defined twice: {} and {}", first.display(), file.display()));
            }
            let data = ufo::glyph_data(fig);
            for w in &data.warnings {
                eprintln!("{}: {name}: {w}", file.display());
            }
            let mut glyph = norad::Glyph::new(&name);
            glyph.width = data.width;
            glyph.contours = data.contours;
            glyph.anchors = data.anchors;
            glyph.codepoints = norad::Codepoints::new(codepoints(fig, &name));
            font.default_layer_mut().insert_glyph(glyph);
            glyph_count += 1;
        }
    }

    font.save(&opts.output).map_err(|e| format!("{}: {e}", opts.output.display()))?;
    println!("{glyph_count} glyphs from {} files → {}", files.len(), opts.output.display());
    if failed_files > 0 {
        eprintln!("{failed_files} file(s) had errors");
        return Ok(ExitCode::from(1));
    }
    Ok(ExitCode::SUCCESS)
}

/// Directories contribute their *.mp files (not recursive), sorted by name.
fn collect_inputs(inputs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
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
fn check_output(out: &Path, files: &[PathBuf]) -> Result<(), String> {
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
/// file in Nupuram's Makefile). Returns the figures and whether it ran
/// without errors; the MetaPost transcript is printed when it did not.
fn run_file(file: &Path, opts: &BuildOptions, embedded: &Path) -> Result<(Vec<Figure>, bool), String> {
    let path = file.to_string_lossy().replace('\\', "/");
    if path.contains(';') || path.contains('%') || path.contains('"') {
        return Err(format!("{}: MetaPost cannot input a path containing ; % or \"", file.display()));
    }
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut include = vec![file.parent().map(Path::to_path_buf).unwrap_or_default()];
    include.extend(opts.include.iter().cloned());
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
        finder: Finder { include, embedded: Some(embedded.to_path_buf()) },
    })?;
    if mp.status() > mp::WARNING_ISSUED {
        return Err(format!("MetaPost preload {:?} failed:\n{}", opts.mem, mp.term_out()));
    }
    for (name, value, is_string) in &opts.sets {
        mp.set_internal(name, value, *is_string)?;
    }
    let history = mp.execute(&format!("input \"{path}\";"));
    let transcript = mp.term_out();
    let figures = mp.take_figures();
    mp.finish();
    let ok = history <= mp::WARNING_ISSUED;
    if !ok {
        eprintln!("{}: MetaPost errors:\n{}", file.display(), transcript.trim_end());
    }
    Ok((figures, ok))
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
    fig.objects.iter().find_map(|o| match o {
        Object::Special(s) => s.strip_prefix(prefix).map(|v| v.trim().to_string()),
        _ => None,
    })
}
