//! mpfont: standalone MetaPost compiler for type design.

mod ffi;
mod figure;
mod finder;
mod fontbuild;
mod masters;
mod mp;
mod preview;
mod resources;
mod ufo;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use finder::Finder;
use mp::{Config, Io, Mp};

#[derive(Parser)]
#[command(name = "mpfont", version, about = "Standalone MetaPost compiler for type design")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run MetaPost like `mpost`: terminal, log file, EPS/SVG output.
    Run(RunArgs),
    /// Build a UFO font from MetaPost glyph files (one glyph per beginfig).
    Build(BuildArgs),
    /// Draw the glyphs as `build` would write them, in an HTML page.
    Preview(PreviewArgs),
}

#[derive(Args)]
struct PreviewArgs {
    /// HTML file to write (default preview.html; with --watch only if given).
    #[arg(short = 'o', long, value_name = "FILE.html")]
    output: Option<PathBuf>,
    /// Rebuild when the glyph files change and serve the page on
    /// 127.0.0.1, which reloads itself.
    #[arg(long)]
    watch: bool,
    /// Port for --watch.
    #[arg(long, default_value_t = 8090)]
    port: u16,
    /// Extra horizontal guide lines, e.g. --guide 500 --guide 700.
    #[arg(long = "guide", value_name = "Y", allow_negative_numbers = true)]
    guides: Vec<f64>,
    /// Preload file.
    #[arg(long, value_name = "NAME", default_value = "plain")]
    mem: String,
    /// Number system.
    #[arg(long, value_name = "NAME", default_value = "scaled",
          value_parser = ["scaled", "double", "decimal"])]
    numbersystem: String,
    /// Move every glyph by DX,DY font units after conversion
    /// (e.g. 0,-200 when the sources draw the baseline at y = 200).
    #[arg(long, value_name = "DX,DY", value_parser = parse_shift, allow_hyphen_values = true, default_value = "0,0")]
    shift: (f64, f64),
    /// Extra directory to search for input files (repeatable).
    #[arg(short = 'I', value_name = "DIR")]
    include: Vec<PathBuf>,
    /// Set an internal: NAME=NUMBER or NAME="STRING" (repeatable).
    #[arg(short = 's', value_name = "NAME=VALUE")]
    set: Vec<String>,
    /// Glyph files (.mp) and/or directories of them.
    #[arg(required = true, value_name = "FILE|DIR")]
    inputs: Vec<PathBuf>,
}

#[derive(Args)]
struct BuildArgs {
    /// Output UFO directory (replaced if it is an existing UFO). With
    /// --designspace: the directory for the master UFOs and the designspace.
    #[arg(short = 'o', long, value_name = "DIR.ufo|DIR")]
    output: PathBuf,
    /// Build one UFO per source of this designspace (masters), check they
    /// are compatible, and write the designspace into -o. Use {source} in -s
    /// values for the source name, e.g. -s 'jobname="config/{source}.mp"'.
    #[arg(long, value_name = "FILE")]
    designspace: Option<PathBuf>,
    /// Family name (fontinfo.plist).
    #[arg(long, default_value = "Untitled")]
    family: String,
    /// Style name (fontinfo.plist).
    #[arg(long, default_value = "Regular")]
    style: String,
    /// Units per em (fontinfo.plist); draw glyphs in these units.
    #[arg(long, default_value_t = 1000)]
    upm: u32,
    /// Preload file (library mode: plain; mpost.mp ends with dump).
    #[arg(long, value_name = "NAME", default_value = "plain")]
    mem: String,
    /// Number system.
    #[arg(long, value_name = "NAME", default_value = "scaled",
          value_parser = ["scaled", "double", "decimal"])]
    numbersystem: String,
    /// Move every glyph by DX,DY font units after conversion
    /// (e.g. 0,-200 when the sources draw the baseline at y = 200).
    #[arg(long, value_name = "DX,DY", value_parser = parse_shift, allow_hyphen_values = true, default_value = "0,0")]
    shift: (f64, f64),
    /// Extra directory to search for input files (repeatable).
    #[arg(short = 'I', value_name = "DIR")]
    include: Vec<PathBuf>,
    /// Set an internal: NAME=NUMBER or NAME="STRING" (repeatable).
    #[arg(short = 's', value_name = "NAME=VALUE")]
    set: Vec<String>,
    /// Glyph files (.mp) and/or directories of them.
    #[arg(required = true, value_name = "FILE|DIR")]
    inputs: Vec<PathBuf>,
}

#[derive(Args)]
struct RunArgs {
    /// Start without a preload file (mpost -ini).
    #[arg(long)]
    ini: bool,
    /// Preload file used when not --ini.
    #[arg(long, value_name = "NAME", default_value = "mpost")]
    mem: String,
    /// Number system.
    #[arg(long, value_name = "NAME", default_value = "scaled",
          value_parser = ["scaled", "double", "decimal"])]
    numbersystem: String,
    /// batchmode, nonstopmode, scrollmode or errorstopmode.
    #[arg(long, value_name = "MODE")]
    interaction: Option<String>,
    /// Job name (default: first input file).
    #[arg(long, value_name = "NAME")]
    jobname: Option<String>,
    /// Stop at the first error.
    #[arg(long)]
    halt_on_error: bool,
    /// Errors as file:line:error.
    #[arg(long)]
    file_line_error: bool,
    /// Width of error context lines (texmf.cnf error_line; mplib minimum 79).
    #[arg(long, value_name = "N")]
    error_line: Option<i32>,
    /// First half of error context lines (texmf.cnf half_error_line; minimum 50).
    #[arg(long, value_name = "N")]
    half_error_line: Option<i32>,
    /// Maximum length of terminal and log lines (texmf.cnf max_print_line; minimum 79).
    #[arg(long, value_name = "N")]
    max_print_line: Option<i32>,
    /// Set an internal: NAME=NUMBER or NAME="STRING" (repeatable, like mpost -s).
    #[arg(short = 's', value_name = "NAME=VALUE")]
    set: Vec<String>,
    /// Extra directory to search for input files (repeatable).
    #[arg(short = 'I', value_name = "DIR")]
    include: Vec<PathBuf>,
    /// File to run and/or MetaPost text (joined with spaces, like mpost).
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, value_name = "FILE|TEXT")]
    input: Vec<String>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Run(args) => run(args),
        Command::Build(args) => build(args),
        Command::Preview(args) => preview(args),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("mpfont: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: RunArgs) -> Result<ExitCode, String> {
    let sets: Vec<_> = args.set.iter().map(|s| mp::parse_set(s)).collect::<Result<_, _>>()?;
    let embedded = resources::materialize()
        .map_err(|e| format!("cannot write embedded MetaPost files: {e}"))?;
    let mut command_line = (!args.input.is_empty()).then(|| args.input.join(" "));
    let mut mem_name = args.mem;
    if let Some((mem, rest)) = command_line.as_deref().and_then(split_mem_prefix) {
        mem_name = mem;
        command_line = rest;
    }
    let job_name = args
        .jobname
        .unwrap_or_else(|| discover_job_name(command_line.as_deref(), args.ini, &mem_name));
    let cfg = Config {
        io: Io::Files,
        math: args.numbersystem,
        ini: args.ini,
        mem_name: (!args.ini).then_some(mem_name),
        interaction: args.interaction,
        command_line,
        job_name: Some(job_name),
        halt_on_error: args.halt_on_error,
        file_line_error_style: args.file_line_error,
        error_line: args.error_line,
        half_error_line: args.half_error_line,
        max_print_line: args.max_print_line,
        finder: Finder { include: args.include, embedded: Some(embedded) },
    };
    let mut mp = Mp::new(cfg)?;
    // Same sequence and exit status as mpost's main().
    let history = mp.status();
    if history != mp::SPOTLESS && history != mp::WARNING_ISSUED {
        return Ok(exit(history));
    }
    for (name, value, is_string) in &sets {
        mp.set_internal(name, value, *is_string)?;
    }
    let history = mp.run();
    mp.finish();
    if history != mp::SPOTLESS && history != mp::WARNING_ISSUED {
        return Ok(exit(history));
    }
    Ok(ExitCode::SUCCESS)
}

fn build(args: BuildArgs) -> Result<ExitCode, String> {
    let sets = args.set.iter().map(|s| mp::parse_set(s)).collect::<Result<_, _>>()?;
    let run = fontbuild::RunOptions { mem: args.mem, numbersystem: args.numbersystem, include: args.include, sets, shift: args.shift };
    if let Some(designspace) = args.designspace {
        return masters::build(masters::MastersOptions {
            designspace,
            output: args.output,
            inputs: args.inputs,
            family: args.family,
            upm: args.upm,
            run,
        });
    }
    fontbuild::build(fontbuild::BuildOptions {
        inputs: args.inputs,
        output: args.output,
        family: args.family,
        style: args.style,
        upm: args.upm,
        run,
    })
}

fn preview(args: PreviewArgs) -> Result<ExitCode, String> {
    let sets = args.set.iter().map(|s| mp::parse_set(s)).collect::<Result<_, _>>()?;
    preview::preview(preview::PreviewOptions {
        inputs: args.inputs,
        output: args.output,
        watch: args.watch,
        port: args.port,
        guides: args.guides,
        settings: args.set.clone(),
        run: fontbuild::RunOptions { mem: args.mem, numbersystem: args.numbersystem, include: args.include, sets, shift: args.shift },
    })
}

fn parse_shift(s: &str) -> Result<(f64, f64), String> {
    let (x, y) = s.split_once(',').ok_or("expected DX,DY")?;
    let num = |v: &str| v.trim().parse::<f64>().map_err(|e| format!("{v:?}: {e}"));
    Ok((num(x)?, num(y)?))
}

/// mpost "Discover the mem name": `&NAME rest` selects preload NAME.
/// Returns (mem name, remaining command line).
fn split_mem_prefix(cmd: &str) -> Option<(String, Option<String>)> {
    let body = cmd.strip_prefix('&')?;
    let (mem, rest) = match body.split_once(' ') {
        Some((m, r)) => (m, r.trim_start()),
        None => (body, ""),
    };
    if mem.is_empty() {
        return None;
    }
    Some((mem.to_string(), (!rest.is_empty()).then(|| rest.to_string())))
}

/// mpost "Discover the job name" (mpost.w), quirks included: first word of
/// the command line, or the file after `input ` if it starts with `\`; else
/// the mem name in ini mode; else "mpout". The extension is cut at the last
/// `.` of the whole string, then any directory part is dropped.
fn discover_job_name(cmd: Option<&str>, ini: bool, mem_name: &str) -> String {
    let mut job: Option<String> = None;
    if let Some(cmd) = cmd {
        if !cmd.starts_with('\\') {
            let first = cmd.split(' ').next().unwrap_or("");
            if !first.is_empty() {
                job = Some(first.to_string());
            }
        } else if let Some(pos) = cmd.find("input ") {
            let rest = &cmd[pos + 6..];
            let end = rest.find([' ', ';']).unwrap_or(rest.len());
            if end > 0 {
                job = Some(rest[..end].to_string());
            }
        }
    }
    if job.is_none() && ini && !mem_name.is_empty() {
        job = Some(mem_name.to_string());
    }
    let Some(mut job) = job else {
        return "mpout".to_string();
    };
    if let Some(dot) = job.rfind('.') {
        job.truncate(dot);
    }
    let is_sep = |c: char| c == '/' || (cfg!(windows) && c == '\\');
    match job.rfind(is_sep) {
        Some(pos) if job.len() - pos > 1 => job[pos + 1..].to_string(),
        _ => job,
    }
}

fn exit(history: i32) -> ExitCode {
    ExitCode::from(u8::try_from(history).unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_name_like_mpost() {
        assert_eq!(discover_job_name(Some("square"), false, "mpost"), "square");
        assert_eq!(discover_job_name(Some("square.mp end"), false, "mpost"), "square");
        assert_eq!(discover_job_name(Some("glyphs/a.mp"), false, "mpost"), "a");
        assert_eq!(discover_job_name(Some("\\relax input trap; end"), true, "x"), "trap");
        assert_eq!(discover_job_name(None, true, "trap"), "trap");
        assert_eq!(discover_job_name(None, false, "mpost"), "mpout");
    }

    #[test]
    fn mem_prefix() {
        assert_eq!(split_mem_prefix("&mfplain logo10"), Some(("mfplain".into(), Some("logo10".into()))));
        assert_eq!(split_mem_prefix("&plain"), Some(("plain".into(), None)));
        assert_eq!(split_mem_prefix("square"), None);
    }
}
