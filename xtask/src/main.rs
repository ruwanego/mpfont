//! Project tasks: `cargo xtask <command>`. Std only; runs natively on Linux
//! and Windows (no bash, no PowerShell).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, SystemTime};

type R<T = ()> = Result<T, String>;

const USAGE: &str = "\
usage: cargo xtask <command> [options]

commands:
  dist                 build Linux and Windows release binaries into build/dist/
                       (on Windows this runs in WSL, which has the mingw cross compiler)
  unit                 cargo test -p mpfont (unit + library-mode tests; on Windows in WSL,
                       because the C core is built with gcc/mingw)
  test   [--bin P] [--out DIR]
                       `mpfont run` samples from test/run
  trap   [--bin P | --mpost P] [--out DIR] [--against accepted|expected|DIR] [-- ARGS]
                       T1 MetaPost trap test; fails if any output differs from the baseline
                       (default baseline: test/trap/accepted). ARGS go to the program.
  manual [--bin P | --mpost P] [--out DIR] [--against DIR|FILE] [--update] [-- ARGS]
                       T2: MetaPost manual + tutorial figures (btex labels = empty
                       stub pictures); compares exit codes, error counts and
                       output hashes with test/manual/accepted.txt (--update rewrites it)
  mf     [--bin P] [--out DIR] [--update]
                       T3: METAFONT logo10 + cmr10 via mfplain.mp; TFM must match
                       TeX Live's; output hashes vs test/mf/accepted.txt
  ufo    [--bin P] [--out DIR] [--update]
                       `mpfont build` of test/build/glyphs; UFO file hashes
                       vs test/build/accepted.txt
  masters [--bin P] [--out DIR] [--update]
                       `mpfont build --designspace` of test/masters (2 masters);
                       file hashes vs test/masters/accepted.txt
  fetch-testdata [REV] export reference test data from TeX Live SVN into test/ref/
  check-all            dist, then test + trap with every binary this OS can run;
                       on Windows also the Linux binary (in WSL) and a byte-compare

  --bin P    mpfont binary (default: build/dist/mpfont[.exe] for this OS)
  --mpost P  an mpost-compatible program instead of mpfont (e.g. MiKTeX mpost)

environment:
  MPFONT_WSL_DISTRO  WSL distribution for dist/check-all on Windows (default Ubuntu-24.04)
  SVN                svn program for fetch-testdata (default: svn)
  TL_SVN_BASE        TeX Live SVN root (default: svn://tug.org/texlive/trunk)";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    let result = match args.first().map(String::as_str) {
        Some("dist") => dist(),
        Some("unit") => unit(),
        Some("test") => parse_opts(rest).and_then(|o| run_samples(&o)),
        Some("trap") => parse_opts(rest).and_then(|o| trap(&o)),
        Some("manual") => {
            let update = rest.iter().any(|a| a == "--update");
            let rest: Vec<String> = rest.iter().filter(|a| *a != "--update").cloned().collect();
            parse_opts(&rest).and_then(|o| manual(&o, update))
        }
        Some("mf") => {
            let update = rest.iter().any(|a| a == "--update");
            let rest: Vec<String> = rest.iter().filter(|a| *a != "--update").cloned().collect();
            parse_opts(&rest).and_then(|o| mf(&o, update))
        }
        Some("ufo") => {
            let update = rest.iter().any(|a| a == "--update");
            let rest: Vec<String> = rest.iter().filter(|a| *a != "--update").cloned().collect();
            parse_opts(&rest).and_then(|o| ufo(&o, update))
        }
        Some("masters") => {
            let update = rest.iter().any(|a| a == "--update");
            let rest: Vec<String> = rest.iter().filter(|a| *a != "--update").cloned().collect();
            parse_opts(&rest).and_then(|o| masters(&o, update))
        }
        Some("fetch-testdata") => fetch_testdata(rest.first().map(String::as_str)),
        Some("check-all") => check_all(),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}

// ---- common -----------------------------------------------------------------

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask has a parent").to_path_buf()
}

fn os_name() -> &'static str {
    if cfg!(windows) { "windows" } else { "linux" }
}

fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        env::current_dir().expect("current dir").join(p)
    }
}

#[derive(Default)]
struct Opts {
    bin: Option<PathBuf>,
    mpost: Option<PathBuf>,
    out: Option<PathBuf>,
    against: Option<String>,
    extra: Vec<String>,
}

fn parse_opts(args: &[String]) -> R<Opts> {
    let mut o = Opts::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--bin" => o.bin = Some(absolute(Path::new(&value()?))),
            "--mpost" => o.mpost = Some(absolute(Path::new(&value()?))),
            "--out" => o.out = Some(absolute(Path::new(&value()?))),
            "--against" => o.against = Some(value()?),
            "--" => {
                o.extra = it.by_ref().cloned().collect();
            }
            _ => return Err(format!("unknown option {a:?}\n\n{USAGE}")),
        }
    }
    Ok(o)
}

/// The program to test plus the arguments that come before the job's own.
struct Program {
    exe: PathBuf,
    pre: Vec<String>,
}

impl Program {
    fn from_opts(o: &Opts) -> R<Program> {
        let (exe, mut pre) = match &o.mpost {
            Some(p) => (p.clone(), vec![]),
            None => (
                o.bin.clone().unwrap_or_else(|| {
                    root().join("build/dist").join(format!("mpfont{}", env::consts::EXE_SUFFIX))
                }),
                vec!["run".to_string()],
            ),
        };
        if !exe.is_file() {
            return Err(format!("{} not found (run `cargo xtask dist` first?)", exe.display()));
        }
        pre.extend(o.extra.iter().cloned());
        Ok(Program { exe, pre })
    }

    /// Runs in `dir`; stdout+stderr go to `log` (or nowhere). Returns the exit code.
    fn run(&self, args: &[&str], dir: &Path, stdin: Stdio, log: Option<&Path>, env: &[(&str, &str)]) -> R<i32> {
        let mut cmd = Command::new(&self.exe);
        cmd.args(&self.pre).args(args).current_dir(dir).stdin(stdin);
        for (k, v) in env {
            cmd.env(k, v);
        }
        match log {
            Some(path) => {
                let f = fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
                let f2 = f.try_clone().map_err(|e| e.to_string())?;
                cmd.stdout(f).stderr(f2);
            }
            None => {
                cmd.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        let status = cmd.status().map_err(|e| format!("{}: {e}", self.exe.display()))?;
        Ok(status.code().unwrap_or(-1))
    }
}

fn fresh_dir(dir: &Path) -> R {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

fn copy(from: &Path, to: &Path) -> R {
    fs::copy(from, to).map(|_| ()).map_err(|e| format!("copy {}: {e}", from.display()))
}

fn run_tool(cmd: &mut Command) -> R {
    let status = cmd.status().map_err(|e| format!("{:?}: {e}", cmd.get_program()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{:?} failed: {status}", cmd.get_program()))
    }
}

// ---- dist -------------------------------------------------------------------

const WIN_TARGET: &str = "x86_64-pc-windows-gnu";

fn dist() -> R {
    if cfg!(windows) {
        return wsl("cargo xtask dist");
    }
    let root = root();
    let target_dir = env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| {
        // Outside /mnt/c: building on the Windows filesystem is slow.
        PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".cache/mpfont-target")
    });
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    for target in [None, Some(WIN_TARGET)] {
        let mut cmd = Command::new(&cargo);
        cmd.current_dir(&root)
            .env("CARGO_TARGET_DIR", &target_dir)
            .args(["build", "-q", "--release", "-p", "mpfont"]);
        if let Some(t) = target {
            cmd.args(["--target", t]);
        }
        run_tool(&mut cmd)?;
    }
    let dist = root.join("build/dist");
    fs::create_dir_all(&dist).map_err(|e| e.to_string())?;
    copy(&target_dir.join("release/mpfont"), &dist.join("mpfont"))?;
    copy(&target_dir.join(WIN_TARGET).join("release/mpfont.exe"), &dist.join("mpfont.exe"))?;
    for name in ["mpfont", "mpfont.exe"] {
        let len = fs::metadata(dist.join(name)).map(|m| m.len()).unwrap_or(0);
        println!("build/dist/{name}  {len} bytes");
    }
    Ok(())
}

fn unit() -> R {
    if cfg!(windows) {
        return wsl("cargo test -q -p mpfont");
    }
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    run_tool(Command::new(cargo).current_dir(root()).args(["test", "-q", "-p", "mpfont"]))
}

/// Windows only: runs `command` with bash in WSL, in the repo directory.
/// `--exec` skips wsl.exe's own shell, so `$HOME` is expanded by bash only.
fn wsl(command: &str) -> R {
    let distro = env::var("MPFONT_WSL_DISTRO").unwrap_or_else(|_| "Ubuntu-24.04".into());
    let full = format!("export CARGO_TARGET_DIR=\"${{CARGO_TARGET_DIR:-$HOME/.cache/mpfont-target}}\"; {command}");
    run_tool(Command::new("wsl").args(["-d", &distro, "--cd", &wsl_path(&root()), "--exec", "bash", "-lc", &full]))
}

/// C:\Users\x → /mnt/c/Users/x
fn wsl_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let b = s.as_bytes();
    if b.len() >= 2 && b[1] == b':' {
        format!("/mnt/{}{}", s[..1].to_ascii_lowercase(), &s[2..])
    } else {
        s
    }
}

// ---- test: `mpfont run` samples ---------------------------------------------

struct Sample {
    args: &'static [&'static str],
    /// Output file that must exist; None = the run must fail.
    output: Option<&'static str>,
}

const SAMPLES: &[Sample] = &[
    Sample { args: &["square"], output: Some("square-1.svg") },
    Sample { args: &["sets"], output: Some("sets.2") },
    Sample {
        args: &["-s", "outputformat=\"svg\"", "-s", "outputtemplate=\"%j-%c.svg\"", "sets"],
        output: Some("sets-2.svg"),
    },
    Sample { args: &["-I", "inc", "uses-include"], output: Some("uses-include-3.svg") },
    Sample { args: &["uses-include"], output: None }, // helper.mp only via -I
];

fn sample_dir(o: &Opts) -> PathBuf {
    o.out.clone().unwrap_or_else(|| root().join("build/xtask").join(format!("run-{}", os_name())))
}

fn run_samples(o: &Opts) -> R {
    if o.mpost.is_some() {
        return Err("test checks mpfont options (-I); use --bin".into());
    }
    let prog = Program::from_opts(o)?;
    let src = root().join("test/run");
    let work = sample_dir(o);
    fresh_dir(&work)?;
    fs::create_dir_all(work.join("inc")).map_err(|e| e.to_string())?;
    for name in ["square.mp", "sets.mp", "uses-include.mp", "inc/helper.mp"] {
        copy(&src.join(name), &work.join(name))?;
    }
    let mut failed = 0;
    for s in SAMPLES {
        let rc = prog.run(s.args, &work, Stdio::null(), None, &[("SOURCE_DATE_EPOCH", "1700000000")])?;
        let ok = match s.output {
            Some(out) => rc == 0 && work.join(out).is_file(),
            None => rc != 0,
        };
        let want = s.output.map_or("exit != 0".to_string(), |o| format!("exit 0 + {o}"));
        println!("{}  mpfont run {}  (want {want}, got exit {rc})", if ok { "ok  " } else { "FAIL" }, s.args.join(" "));
        failed += !ok as usize;
    }
    if failed > 0 {
        return Err(format!("{failed} of {} samples failed", SAMPLES.len()));
    }
    println!("all {} samples passed ({})", SAMPLES.len(), work.display());
    Ok(())
}

const SAMPLE_OUTPUTS: &[&str] = &["square-1.svg", "sets.2", "sets-2.svg", "uses-include-3.svg"];

// ---- trap: T1 ---------------------------------------------------------------

const TRAP_FILES: &[&str] = &["mtrap.log", "mtrap.0", "mtrap.1", "writeo", "writeo.2", "mptrapin.log"];

fn trap_dir(o: &Opts) -> PathBuf {
    o.out.clone().unwrap_or_else(|| root().join("build/xtask").join(format!("trap-{}", os_name())))
}

/// Procedure of TeX Live mplibdir/mptraptest.test.
fn trap(o: &Opts) -> R {
    let prog = Program::from_opts(o)?;
    let refdir = root().join("test/ref/trap");
    let work = trap_dir(o);
    fresh_dir(&work)?;
    for name in ["trapf.tfm", "mtrap.mp", "trap.mp", "trap.mpx"] {
        copy(&refdir.join(name), &work.join(name))?;
    }
    // trap.mpx must be newer than trap.mp, else MetaPost regenerates it.
    // (fs::copy keeps the source mtime on Windows.)
    fs::File::options()
        .write(true)
        .open(work.join("trap.mpx"))
        .and_then(|f| f.set_modified(SystemTime::now() + Duration::from_secs(2)))
        .map_err(|e| format!("trap.mpx: {e}"))?;

    let rc1 = prog.run(&["--ini", "mtrap"], &work, Stdio::null(), Some(&work.join("mtrap.fot")), &[])?;
    let input = fs::File::open(refdir.join("mptrap1.in")).map_err(|e| format!("mptrap1.in: {e}"))?;
    let rc2 = prog.run(&["--ini", "--jobname=trap"], &work, input.into(), Some(&work.join("mptrapin.fot")), &[])?;
    // Both stages end with errors on purpose (history 2).
    println!("mtrap exit {rc1}, trap exit {rc2}");
    if work.join("trap.log").is_file() {
        fs::rename(work.join("trap.log"), work.join("mptrapin.log")).map_err(|e| e.to_string())?;
    }

    let (against, label) = match o.against.as_deref() {
        None | Some("accepted") => (root().join("test/trap/accepted"), "test/trap/accepted".to_string()),
        Some("expected") => (refdir.clone(), "test/ref/trap (MetaPost 1.203)".to_string()),
        Some(dir) => (absolute(Path::new(dir)), dir.to_string()),
    };
    let total = judge(&work, &against, &label);
    println!("TOTAL remaining changed lines: {total}  ({})", work.display());
    if total > 0 {
        return Err(format!("trap: {total} changed lines vs {label}"));
    }
    Ok(())
}

/// Compares the trap outputs after removing the differences mptrap.readme
/// allows. Returns the number of changed lines.
fn judge(work: &Path, against: &Path, label: &str) -> usize {
    let mut total = 0;
    for name in TRAP_FILES {
        let (Ok(ours), Ok(theirs)) = (fs::read(work.join(name)), fs::read(against.join(name))) else {
            println!("== {name}: MISSING");
            total += 1;
            continue;
        };
        let a = normalize(&String::from_utf8_lossy(&theirs));
        let b = normalize(&String::from_utf8_lossy(&ours));
        let changes = diff(&a, &b);
        println!("== {name}: {} changed lines vs {label}", changes.len());
        for line in changes.iter().take(60) {
            println!("{line}");
        }
        total += changes.len();
    }
    total
}

/// Allowed differences (mptrap.readme): 1. dates and the banner; 2./3.
/// memory/string usage and capacity statistics. Also: CRs and the "./"
/// kpathsea prints before file names.
fn normalize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut skipping = false;
    for (i, raw) in text.split('\n').enumerate() {
        let mut l = raw.replace('\r', "");
        if skipping {
            // Ends with the line " NNN symbolic tokens" (inclusive).
            let t = l.trim_start();
            let digits = t.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 && t[digits..].starts_with(" symbolic tokens") {
                skipping = false;
            }
            continue;
        }
        if l.starts_with("Here is how much of MetaPost") && l.contains("memory you used:") {
            skipping = true;
            continue;
        }
        if i == 0 && l.starts_with("This is MetaPost") {
            l = "<banner>".into();
        } else if l.starts_with("Memory usage ") {
            l = "<Memory usage>".into();
        } else if l.starts_with("String usage ") {
            l = "<String usage>".into();
        }
        if let Some(p) = l.find("%%CreationDate:") {
            l = format!("{}%%CreationDate: <date>", &l[..p]);
        }
        out.push(mask_dates(&l).replace("(./", "("));
    }
    if out.last().is_some_and(String::is_empty) {
        out.pop(); // trailing newline
    }
    out
}

/// Byte-exact except the banner line, dates and CR (for Linux vs Windows:
/// terminal transcripts get CRLF on Windows because stdout is text mode).
fn dates_masked(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .replace('\r', "")
        .split('\n')
        .enumerate()
        .map(|(i, l)| if i == 0 && l.starts_with("This is MetaPost") { "<banner>".into() } else { mask_dates(l) })
        .collect()
}

/// Replaces dates like 2026.12.07:1258 with <date>.
fn mask_dates(l: &str) -> String {
    const PAT: &[u8] = b"dddd.dd.dd:dddd";
    let b = l.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let hit = b.len() - i >= PAT.len()
            && PAT.iter().zip(&b[i..]).all(|(p, c)| if *p == b'd' { c.is_ascii_digit() } else { p == c });
        if hit {
            out.push_str("<date>");
            i += PAT.len();
        } else {
            let ch = l[i..].chars().next().expect("char boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Minimal line diff (LCS): "<N old" / ">N new" lines, in order.
fn diff(a: &[String], b: &[String]) -> Vec<String> {
    let (n, m) = (a.len(), b.len());
    // lcs[i][j] = LCS length of a[i..] and b[j..]
    let mut lcs = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[at(i, j)] =
                if a[i] == b[j] { lcs[at(i + 1, j + 1)] + 1 } else { lcs[at(i + 1, j)].max(lcs[at(i, j + 1)]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            i += 1;
            j += 1;
        } else if j == m || (i < n && lcs[at(i + 1, j)] >= lcs[at(i, j + 1)]) {
            out.push(format!("<{:>5} {}", i + 1, a[i]));
            i += 1;
        } else {
            out.push(format!(">{:>5} {}", j + 1, b[j]));
            j += 1;
        }
    }
    out
}

// ---- manual: T2 -------------------------------------------------------------

/// Figure files of the MetaPost manual and tutorial (test/ref/{manual,tutorial}).
/// charts.mp is only input by mpman-charts.mp.
const MANUAL_JOBS: &[(&str, &str)] = &[
    ("manual", "mpman"),
    ("manual", "mpman-charts"),
    ("manual", "mpboxes"),
    ("manual", "mpgraph"),
    ("manual", "figs"),
    ("manual", "grdemo"),
    ("tutorial", "annulus"),
    ("tutorial", "circles"),
    ("tutorial", "data"),
    ("tutorial", "draw"),
    ("tutorial", "fill"),
    ("tutorial", "label"),
    ("tutorial", "parabola"),
    ("tutorial", "paperclip"),
];

/// Macro packages from test/ref/base copied next to the jobs, so mpfont and
/// a reference mpost read the same versions (not the preload files).
const MANUAL_MACROS: &[&str] = &[
    "boxes.mp", "rboxes.mp", "graph.mp", "sarith.mp", "marith.mp", "string.mp", "format.mp",
    "texnum.mp", "troffnum.mp", "TEX.mp",
];

fn manual(o: &Opts, update: bool) -> R {
    let prog = Program::from_opts(o)?;
    let refdir = root().join("test/ref");
    let work = o.out.clone().unwrap_or_else(|| root().join("build/xtask").join(format!("manual-{}", os_name())));
    fresh_dir(&work)?;
    for dir in ["manual", "tutorial"] {
        let to = work.join(dir);
        fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(refdir.join(dir)).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_file() {
                copy(&path, &to.join(path.file_name().unwrap()))?;
            }
        }
        for m in MANUAL_MACROS {
            copy(&refdir.join("base").join(m), &to.join(m))?;
        }
        write_stub_mpx(&to)?;
    }

    let mut manifest = String::new();
    for (dir, job) in MANUAL_JOBS {
        let jobdir = work.join(dir);
        let before = list_files(&jobdir)?;
        let log = jobdir.join(format!("{job}.fot"));
        let rc = prog.run(
            &["--interaction=nonstopmode", job],
            &jobdir,
            Stdio::null(),
            Some(&log),
            &[("SOURCE_DATE_EPOCH", "1700000000")],
        )?;
        let fot = String::from_utf8_lossy(&fs::read(&log).unwrap_or_default()).into_owned();
        let errors = fot.lines().filter(|l| l.starts_with('!')).count();
        let mut outputs: Vec<String> = list_files(&jobdir)?
            .into_iter()
            .filter(|f| !before.contains(f) && !f.ends_with(".log") && !f.ends_with(".fot"))
            .collect();
        outputs.sort_by_key(|f| natural_key(f));
        manifest.push_str(&format!("{dir}/{job} exit={rc} errors={errors} outputs={}\n", outputs.len()));
        for f in &outputs {
            let bytes = fs::read(jobdir.join(f)).map_err(|e| e.to_string())?;
            manifest.push_str(&format!("  {f} {:016x}\n", fnv1a(&normalize_output(&bytes))));
        }
        println!("{dir}/{job}: exit {rc}, {errors} errors, {} outputs", outputs.len());
    }
    fs::write(work.join("manifest.txt"), &manifest).map_err(|e| e.to_string())?;

    let accepted = root().join("test/manual/accepted.txt");
    if update {
        fs::create_dir_all(accepted.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&accepted, &manifest).map_err(|e| e.to_string())?;
        println!("wrote {}", accepted.display());
        return Ok(());
    }
    let (against, label) = match o.against.as_deref() {
        None | Some("accepted") => (accepted, "test/manual/accepted.txt".to_string()),
        Some(p) => {
            let p = absolute(Path::new(p));
            (if p.is_dir() { p.join("manifest.txt") } else { p }, p_label(o))
        }
    };
    let theirs = fs::read_to_string(&against).map_err(|e| format!("{}: {e}", against.display()))?;
    let a: Vec<String> = theirs.lines().map(String::from).collect();
    let b: Vec<String> = manifest.lines().map(String::from).collect();
    let changes = diff(&a, &b);
    for c in &changes {
        println!("{c}");
    }
    println!("manifest: {} changed lines vs {label}  ({})", changes.len(), work.display());
    if !changes.is_empty() {
        return Err(format!("manual: {} changed lines vs {label}", changes.len()));
    }
    Ok(())
}

fn p_label(o: &Opts) -> String {
    o.against.clone().unwrap_or_default()
}

/// Writes NAME.mpx for every NAME.mp in `dir` that has btex blocks: one empty
/// picture per btex (the format DVItoMP writes), dated after the sources so
/// both mpfont and mpost use it instead of running TeX.
fn write_stub_mpx(dir: &Path) -> R {
    for f in list_files(dir)? {
        let Some(stem) = f.strip_suffix(".mp") else { continue };
        let text = String::from_utf8_lossy(&fs::read(dir.join(&f)).map_err(|e| e.to_string())?).into_owned();
        let n = count_btex(&text);
        if n == 0 {
            continue;
        }
        let mut mpx = String::from("% mpfont test stub: one empty picture per btex\n");
        for _ in 0..n {
            mpx.push_str("begingroup save _p; picture _p; _p=nullpicture;\n_p endgroup\nmpxbreak\n");
        }
        let path = dir.join(format!("{stem}.mpx"));
        fs::write(&path, mpx).map_err(|e| e.to_string())?;
        fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|h| h.set_modified(SystemTime::now() + Duration::from_secs(5)))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Counts `btex` tokens the way MetaPost's scanner meets them: not in
/// comments or strings, not part of a longer name.
fn count_btex(text: &str) -> usize {
    let mut n = 0;
    for line in text.lines() {
        let b = line.as_bytes();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'%' => break,
                b'"' => {
                    i += 1;
                    while i < b.len() && b[i] != b'"' {
                        i += 1;
                    }
                    i += 1;
                }
                c if c.is_ascii_alphabetic() || c == b'_' => {
                    let start = i;
                    while i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'_') {
                        i += 1;
                    }
                    if &line[start..i] == "btex" {
                        n += 1;
                    }
                }
                _ => i += 1,
            }
        }
    }
    n
}

fn list_files(dir: &Path) -> R<Vec<String>> {
    let mut v = Vec::new();
    for e in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let e = e.map_err(|e| e.to_string())?;
        if e.path().is_file() {
            v.push(e.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(v)
}

/// "mpman.10" sorts after "mpman.9".
fn natural_key(s: &str) -> (String, u64, String) {
    let digits_at = s.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |p| p + 1);
    let num = s[digits_at..].parse().unwrap_or(0);
    (s[..digits_at].to_string(), num, s.to_string())
}

/// Output text without lines that name the program or the date.
fn normalize_output(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes).replace('\r', "");
    text.split('\n')
        .filter(|l| !l.starts_with("%%Creator:") && !l.starts_with("%%CreationDate:") && !l.contains("Created by MetaPost"))
        .collect::<Vec<_>>()
        .join("\n")
        .into_bytes()
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3))
}

// ---- mf: T3 -----------------------------------------------------------------

/// METAFONT fonts run through mfplain.mp; their TFM files from TeX Live are
/// the reference.
const MF_FONTS: &[&str] = &["logo10", "cmr10"];

fn mf(o: &Opts, update: bool) -> R {
    if o.mpost.is_some() {
        return Err("mf runs mpfont (`--mem mfplain`); use --bin".into());
    }
    let prog = Program::from_opts(o)?;
    let refdir = root().join("test/ref/mf");
    let work = o.out.clone().unwrap_or_else(|| root().join("build/xtask").join(format!("mf-{}", os_name())));
    fresh_dir(&work)?;
    for f in list_files(&refdir)? {
        if f.ends_with(".mf") {
            copy(&refdir.join(&f), &work.join(&f))?;
        }
    }
    copy(&root().join("test/ref/base/mfplain.mp"), &work.join("mfplain.mp"))?;

    let mut manifest = String::new();
    let mut failures = Vec::new();
    for font in MF_FONTS {
        let before = list_files(&work)?;
        let log = work.join(format!("{font}.fot"));
        let cmd = format!("\\mode=localfont; input {font}");
        let rc = prog.run(
            &["--mem", "mfplain", "--interaction=nonstopmode", &cmd],
            &work,
            Stdio::null(),
            Some(&log),
            &[("SOURCE_DATE_EPOCH", "1700000000")],
        )?;
        let fot = String::from_utf8_lossy(&fs::read(&log).unwrap_or_default()).into_owned();
        let errors = fot.lines().filter(|l| l.starts_with('!')).count();
        let mut outputs: Vec<String> = list_files(&work)?
            .into_iter()
            .filter(|f| !before.contains(f) && !f.ends_with(".log") && !f.ends_with(".fot"))
            .collect();
        outputs.sort_by_key(|f| natural_key(f));
        manifest.push_str(&format!("{font} exit={rc} errors={errors} outputs={}\n", outputs.len()));
        for f in &outputs {
            let bytes = fs::read(work.join(f)).map_err(|e| e.to_string())?;
            manifest.push_str(&format!("  {f} {:016x}\n", fnv1a(&normalize_output(&bytes))));
        }
        let tfm = match (fs::read(work.join(format!("{font}.tfm"))), fs::read(refdir.join(format!("{font}.tfm")))) {
            (Ok(ours), Ok(knuth)) => compare_tfm(&ours, &knuth),
            _ => Err("TFM missing".to_string()),
        };
        let chars = outputs.len().saturating_sub(1); // minus the .tfm
        match &tfm {
            Ok(note) => println!("{font}: exit {rc}, {errors} errors, {chars} glyphs; TFM matches TeX Live's {note}"),
            Err(e) => println!("{font}: exit {rc}, {errors} errors, {chars} glyphs; TFM: {e}"),
        }
        if rc != 0 || errors > 0 || tfm.is_err() {
            failures.push(font.to_string());
        }
    }
    fs::write(work.join("manifest.txt"), &manifest).map_err(|e| e.to_string())?;

    let accepted = root().join("test/mf/accepted.txt");
    if update {
        fs::create_dir_all(accepted.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&accepted, &manifest).map_err(|e| e.to_string())?;
        println!("wrote {}", accepted.display());
    } else {
        let theirs = fs::read_to_string(&accepted).map_err(|e| format!("{}: {e}", accepted.display()))?;
        let a: Vec<String> = theirs.lines().map(String::from).collect();
        let b: Vec<String> = manifest.lines().map(String::from).collect();
        let changes = diff(&a, &b);
        for c in &changes {
            println!("{c}");
        }
        println!("manifest: {} changed lines vs test/mf/accepted.txt  ({})", changes.len(), work.display());
        if !changes.is_empty() {
            failures.push("manifest".into());
        }
    }
    if !failures.is_empty() {
        return Err(format!("mf: failed: {}", failures.join(", ")));
    }
    Ok(())
}

/// TFM check against the reference: same checksum and design size, and the
/// whole file after the header byte-identical. Header bytes 9.. (coding
/// scheme, family) may be missing: METAFONT's plain.mf writes them at the
/// end of the job, MetaPost's mfplain.mp does not.
fn compare_tfm(ours: &[u8], reference: &[u8]) -> R<String> {
    fn parts(b: &[u8]) -> R<(usize, &[u8], &[u8])> {
        if b.len() < 32 {
            return Err("TFM too short".into());
        }
        let lh = u16::from_be_bytes([b[2], b[3]]) as usize;
        let body_at = 24 + 4 * lh;
        if lh < 2 || b.len() < body_at {
            return Err("bad TFM header".into());
        }
        Ok((lh, &b[24..32], &b[body_at..]))
    }
    let (lh_a, head_a, body_a) = parts(ours)?;
    let (lh_b, head_b, body_b) = parts(reference)?;
    if head_a != head_b {
        return Err("checksum or design size differs".into());
    }
    if ours[4..24] != reference[4..24] {
        return Err("character ranges or table sizes differ".into());
    }
    if body_a != body_b {
        return Err("metrics, lig/kern or parameters differ".into());
    }
    Ok(if ours == reference {
        "byte for byte".into()
    } else {
        format!("except header length ({lh_a} vs {lh_b} words: coding scheme/family not written)")
    })
}

// ---- ufo: mpfont build ------------------------------------------------------

/// Builds test/build/glyphs into a UFO and compares a manifest (every file
/// of the UFO with its hash) with test/build/accepted.txt.
fn ufo(o: &Opts, update: bool) -> R {
    let glyphs = root().join("test/build/glyphs");
    build_check(o, update, "ufo", "test/build", &["--family", "Sample", "-o", "Sample.ufo", &glyphs.to_string_lossy()], "Sample.ufo")
}

/// Builds the masters of test/masters/Sample.designspace into out/ and
/// compares a manifest of out/ (UFOs + designspace) with
/// test/masters/accepted.txt.
fn masters(o: &Opts, update: bool) -> R {
    let dir = root().join("test/masters");
    build_check(
        o,
        update,
        "masters",
        "test/masters",
        &[
            "--designspace",
            &dir.join("Sample.designspace").to_string_lossy(),
            "-o",
            "out",
            "-I",
            &dir.to_string_lossy(),
            "-s",
            "jobname=\"config/{source}.mp\"",
            &dir.join("glyphs").to_string_lossy(),
        ],
        "out",
    )
}

/// Runs `mpfont build ARGS` in a fresh work dir and compares a manifest
/// (exit code, every file under work/RESULT with its hash) with
/// TEST_DIR/accepted.txt.
fn build_check(o: &Opts, update: bool, what: &str, test_dir: &str, args: &[&str], result: &str) -> R {
    if o.mpost.is_some() {
        return Err(format!("{what} tests `mpfont build`; use --bin"));
    }
    let mut prog = Program::from_opts(o)?;
    prog.pre = vec!["build".into()]; // not `run`
    let work = o.out.clone().unwrap_or_else(|| root().join("build/xtask").join(format!("{what}-{}", os_name())));
    fresh_dir(&work)?;
    let log = work.join("build.fot");
    let rc = prog.run(args, &work, Stdio::null(), Some(&log), &[])?;
    let fot = String::from_utf8_lossy(&fs::read(&log).unwrap_or_default()).replace('\r', "");
    print!("{fot}");
    let mut manifest = format!("exit={rc}
");
    let out = work.join(result);
    let mut files = Vec::new();
    collect_rel(&out, &out, &mut files)?;
    files.sort();
    for f in &files {
        let bytes = fs::read(out.join(f)).map_err(|e| e.to_string())?;
        manifest.push_str(&format!("  {f} {:016x}
", fnv1a(&bytes)));
    }
    fs::write(work.join("manifest.txt"), &manifest).map_err(|e| e.to_string())?;
    let accepted = root().join(test_dir).join("accepted.txt");
    if update {
        fs::write(&accepted, &manifest).map_err(|e| e.to_string())?;
        println!("wrote {}", accepted.display());
        return Ok(());
    }
    let theirs = fs::read_to_string(&accepted).map_err(|e| format!("{}: {e}", accepted.display()))?;
    let changes = diff(
        &theirs.lines().map(String::from).collect::<Vec<_>>(),
        &manifest.lines().map(String::from).collect::<Vec<_>>(),
    );
    for c in &changes {
        println!("{c}");
    }
    println!("manifest: {} changed lines vs {test_dir}/accepted.txt  ({})", changes.len(), work.display());
    if rc != 0 || !changes.is_empty() {
        return Err(format!("{what}: exit {rc}, {} changed lines", changes.len()));
    }
    Ok(())
}

/// Relative paths (with /) of all files under `dir`.
fn collect_rel(base: &Path, dir: &Path, out: &mut Vec<String>) -> R {
    for e in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let p = e.map_err(|e| e.to_string())?.path();
        if p.is_dir() {
            collect_rel(base, &p, out)?;
        } else {
            out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

// ---- fetch-testdata ---------------------------------------------------------

fn fetch_testdata(rev: Option<&str>) -> R {
    let svn = env::var("SVN").unwrap_or_else(|_| "svn".into());
    let base = env::var("TL_SVN_BASE").unwrap_or_else(|_| "svn://tug.org/texlive/trunk".into());
    let out = Command::new(&svn)
        .args(["info", "--show-item", "revision", "-r", rev.unwrap_or("HEAD"), &base])
        .output()
        .map_err(|e| format!("{svn}: {e} (set SVN=path/to/svn)"))?;
    if !out.status.success() {
        return Err(format!("svn info: {}", String::from_utf8_lossy(&out.stderr)));
    }
    let rev = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let dest = root().join("test/ref");
    // T1: MetaPost trap test (mplibdir/mptraptest.test). trapf.tfm is not
    // fetched: it is built once with `pltotf trapf.pl trapf.tfm` and committed.
    let trap = [
        "mtrap.mp", "mtrap.log", "mtrap.0", "mtrap.1", "writeo", "writeo.2", "trap.mp", "trap.mpx",
        "trapf.pl", "mptrap1.in", "mptrapin.log", "mptrap.diffs", "mptrap.readme",
    ];
    // T2: MetaPost manual and tutorial figure sources, plus the standard
    // macro packages they input (boxes, graph, ...). Whole directories.
    let doc = "Master/texmf-dist/doc/metapost/base";
    let dirs = [
        (format!("{doc}/source-manual"), "manual"),
        (format!("{doc}/source-tutorial"), "tutorial"),
        ("Master/texmf-dist/metapost/base".to_string(), "base"),
    ];
    let export = |url: &str, to: &Path| {
        run_tool(Command::new(&svn).args(["export", "-q", "--force", "-r", &rev, url]).arg(to))
    };
    fs::create_dir_all(dest.join("trap")).map_err(|e| e.to_string())?;
    for f in trap {
        export(&format!("{base}/Build/source/texk/web2c/triptrap/{f}"), &dest.join("trap").join(f))?;
    }
    for (path, name) in &dirs {
        let to = dest.join(name);
        if to.exists() {
            fs::remove_dir_all(&to).map_err(|e| e.to_string())?; // drop files removed upstream
        }
        export(&format!("{base}/{path}"), &to)?;
        // Keep what the tests read (+ README/Makefile for license and
        // context); the .tex/.pdf/.png documentation is not needed.
        // In base, only the packages the tests use (all "Public domain").
        for f in list_files(&to)? {
            let keep = if *name == "base" {
                MANUAL_MACROS.contains(&f.as_str()) || f == "mfplain.mp" || f == "plain.mp" || f == "mpost.mp"
            } else {
                f.ends_with(".mp") || f.ends_with(".d") || f == "README" || f == "Makefile"
            };
            if !keep {
                fs::remove_file(to.join(&f)).map_err(|e| e.to_string())?;
            }
        }
    }
    // T3: METAFONT sources run through mfplain.mp, and Knuth's TFM files as
    // the reference (logo10 = METAFONT logo font, cmr10 = Computer Modern).
    let fonts = "Master/texmf-dist/fonts";
    let mf_files: &[(&str, &[&str])] = &[
        ("source/public/knuth-lib", &["logo.mf", "logo10.mf"]),
        (
            "source/public/cm",
            &[
                "cmr10.mf", "cmbase.mf", "roman.mf", "romanu.mf", "romanl.mf", "greeku.mf", "romand.mf",
                "romanp.mf", "romspl.mf", "romspu.mf", "punct.mf", "accent.mf", "romlig.mf", "comlig.mf",
                "romsub.mf",
            ],
        ),
        ("tfm/public/knuth-lib", &["logo10.tfm"]),
        ("tfm/public/cm", &["cmr10.tfm"]),
    ];
    let mf = dest.join("mf");
    if mf.exists() {
        fs::remove_dir_all(&mf).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&mf).map_err(|e| e.to_string())?;
    for (dir, files) in mf_files {
        for f in *files {
            export(&format!("{base}/{fonts}/{dir}/{f}"), &mf.join(f))?;
        }
    }

    fs::write(dest.join("REVISION"), format!("source: {base}\nrevision: {rev}\n")).map_err(|e| e.to_string())?;
    println!("test/ref at r{rev}");
    Ok(())
}

// ---- check-all --------------------------------------------------------------

fn check_all() -> R {
    dist()?;
    unit()?;
    let check = root().join("build/check");
    let opts_for = |os: &str, what: &str| Opts { out: Some(check.join(os).join(what)), ..Opts::default() };
    run_samples(&opts_for(os_name(), "run"))?;
    trap(&opts_for(os_name(), "trap"))?;
    manual(&opts_for(os_name(), "manual"), false)?;
    mf(&opts_for(os_name(), "mf"), false)?;
    ufo(&opts_for(os_name(), "ufo"), false)?;
    masters(&opts_for(os_name(), "masters"), false)?;
    if !cfg!(windows) {
        println!("Windows exe not run here: run `cargo xtask check-all` on Windows to check both.");
        return Ok(());
    }
    println!("--- Linux binary (WSL)");
    wsl("cargo xtask test --out build/check/linux/run && cargo xtask trap --out build/check/linux/trap          && cargo xtask manual --out build/check/linux/manual && cargo xtask mf --out build/check/linux/mf          && cargo xtask ufo --out build/check/linux/ufo && cargo xtask masters --out build/check/linux/masters")?;
    // Samples run with SOURCE_DATE_EPOCH: whole bytes must match. Trap runs
    // use the clock: compare after masking dates and the banner only.
    println!("--- Linux vs Windows outputs");
    let mut differ = 0;
    let trap_all: Vec<&str> = TRAP_FILES.iter().copied().chain(["mtrap.fot", "mptrapin.fot"]).collect();
    for (what, files) in [("run", SAMPLE_OUTPUTS), ("trap", trap_all.as_slice()), ("manual", &["manifest.txt"]), ("mf", &["manifest.txt", "logo10.tfm", "cmr10.tfm"]), ("ufo", &["manifest.txt"]), ("masters", &["manifest.txt"])] {
        for f in files {
            let l = fs::read(check.join("linux").join(what).join(f));
            let w = fs::read(check.join("windows").join(what).join(f));
            let same = match (&l, &w) {
                (Ok(a), Ok(b)) if what == "run" => a == b,
                (Ok(a), Ok(b)) => dates_masked(a) == dates_masked(b),
                _ => false,
            };
            println!("{}  {what}/{f}", if same { "identical" } else { "DIFFERS  " });
            differ += !same as usize;
        }
    }
    if differ > 0 {
        return Err(format!("{differ} outputs differ between Linux and Windows"));
    }
    println!("check-all passed: Linux and Windows builds, samples, trap, byte-identical outputs");
    Ok(())
}
