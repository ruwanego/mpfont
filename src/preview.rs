//! `mpfont preview`: a page with every glyph as `mpfont build` would write
//! it. The Rust side writes the glyph data as JSON; the page
//! (`src/preview/page.*`, embedded) draws the grid, a detail view with
//! points, handles and anchors, and a text proof. `--watch` rebuilds on file
//! changes and serves the page on 127.0.0.1; the page fetches new data
//! without a reload and keeps its state.

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use crate::figure::Path as MpPath;
use crate::fontbuild::{self, Collected, Problem, RunOptions};

const PAGE: &str = include_str!("preview/page.html");
const CSS: &str = include_str!("preview/page.css");
const JS: &str = include_str!("preview/page.js");

pub struct PreviewOptions {
    pub inputs: Vec<PathBuf>,
    pub output: Option<PathBuf>,
    pub watch: bool,
    pub port: u16,
    /// Horizontal guides besides the baseline (e.g. x-height, cap height).
    pub guides: Vec<f64>,
    /// `-s` settings as given, shown in the page header.
    pub settings: Vec<String>,
    pub run: RunOptions,
}

pub fn preview(opts: PreviewOptions) -> Result<ExitCode, String> {
    if !opts.watch {
        let out = opts.output.clone().unwrap_or_else(|| PathBuf::from("preview.html"));
        let collected = fontbuild::collect(&opts.inputs, &opts.run)?;
        let html = page_html(&data_json(&collected, &opts, None));
        std::fs::write(&out, html).map_err(|e| format!("{}: {e}", out.display()))?;
        println!("{} glyphs → {}", collected.glyphs.len(), out.display());
        return Ok(if collected.errors.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(1) });
    }
    watch(opts)
}

/// The page with its data. DATA goes in last, so nothing in it is replaced.
fn page_html(json: &str) -> String {
    PAGE.replace("{{CSS}}", CSS).replace("{{JS}}", JS).replace("{{DATA}}", json)
}

// ---- watch + server ---------------------------------------------------------

struct Page {
    version: u64,
    json: String,
}

fn watch(opts: PreviewOptions) -> Result<ExitCode, String> {
    let listener = TcpListener::bind(("127.0.0.1", opts.port))
        .map_err(|e| format!("cannot listen on 127.0.0.1:{}: {e}", opts.port))?;
    let first = failure_json("building…", &opts, 0);
    let page = Arc::new(Mutex::new(Page { version: 0, json: first }));
    {
        let page = Arc::clone(&page);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = serve(stream, &page);
            }
        });
    }
    println!("preview: http://127.0.0.1:{}/  (watching; Ctrl+C to stop)", opts.port);
    let mut last = None;
    loop {
        let sig = signature(&opts);
        if last.as_ref() != Some(&sig) {
            last = Some(sig);
            let start = std::time::Instant::now();
            // The page refetches when /version changes, so version and data
            // are published together, after the build.
            let version = page.lock().unwrap().version + 1;
            let json = match fontbuild::collect(&opts.inputs, &opts.run) {
                Ok(c) => {
                    println!(
                        "[{version}] {} glyphs, {} errors, {} warnings ({} ms)",
                        c.glyphs.len(),
                        c.errors.len(),
                        c.warnings.len(),
                        start.elapsed().as_millis()
                    );
                    data_json(&c, &opts, Some(version))
                }
                Err(e) => {
                    println!("[{version}] {e}");
                    failure_json(&e, &opts, version)
                }
            };
            if let Some(out) = &opts.output {
                let _ = std::fs::write(out, page_html(&json));
            }
            *page.lock().unwrap() = Page { version, json };
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Modification times and sizes of the inputs (directories re-listed, so new
/// files count) and of .mp files in -I directories.
fn signature(opts: &PreviewOptions) -> Vec<(PathBuf, Option<SystemTime>, u64)> {
    let mut paths = Vec::new();
    for dir_or_file in opts.inputs.iter().chain(&opts.run.include) {
        if dir_or_file.is_dir() {
            if let Ok(rd) = std::fs::read_dir(dir_or_file) {
                paths.extend(rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "mp")));
            }
        } else {
            paths.push(dir_or_file.clone());
        }
    }
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            let m = std::fs::metadata(&p).ok();
            let t = m.as_ref().and_then(|m| m.modified().ok());
            let len = m.map(|m| m.len()).unwrap_or(0);
            (p, t, len)
        })
        .collect()
}

/// GET / → the page; /version → the build number; /data → the glyph data.
fn serve(stream: TcpStream, page: &Mutex<Page>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(&stream);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut line = String::new();
    while reader.read_line(&mut line)? > 2 {
        line.clear();
    }
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    let (status, ctype, body) = {
        let p = page.lock().unwrap();
        match path.split('?').next().unwrap_or("/") {
            "/" | "/index.html" => ("200 OK", "text/html; charset=utf-8", page_html(&p.json)),
            "/version" => ("200 OK", "text/plain", p.version.to_string()),
            "/data" => ("200 OK", "application/json", p.json.clone()),
            _ => ("404 Not Found", "text/plain", "not found".to_string()),
        }
    };
    let mut s = &stream;
    write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(body.as_bytes())
}

// ---- data -------------------------------------------------------------------

/// A JSON string literal; `<` is escaped so the data can sit in a <script>.
fn js(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '<' => o.push_str("\\u003c"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A number with at most 2 decimals (font units).
fn num(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if !r.is_finite() {
        return "0".into();
    }
    if r == r.trunc() {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn problems(list: &[Problem]) -> String {
    let items: Vec<String> =
        list.iter().map(|p| format!("{{\"file\":{},\"msg\":{}}}", js(&file_name(&p.file)), js(&p.message))).collect();
    format!("[{}]", items.join(","))
}

fn header(opts: &PreviewOptions, version: Option<u64>) -> String {
    let title: Vec<String> = opts.inputs.iter().map(|p| p.display().to_string()).collect();
    let mut settings = opts.settings.clone();
    if opts.run.shift != (0.0, 0.0) {
        settings.push(format!("shift {},{}", num(opts.run.shift.0), num(opts.run.shift.1)));
    }
    format!(
        "\"title\":{},\"settings\":[{}],\"guides\":[{}],\"version\":{}",
        js(&title.join(" ")),
        settings.iter().map(|s| js(s)).collect::<Vec<_>>().join(","),
        opts.guides.iter().map(|g| num(*g)).collect::<Vec<_>>().join(","),
        version.map(|v| v.to_string()).unwrap_or_else(|| "null".into())
    )
}

fn failure_json(message: &str, opts: &PreviewOptions, version: u64) -> String {
    format!(
        "{{{},\"files\":0,\"glyphs\":[],\"errors\":[{{\"file\":\"\",\"msg\":{}}}],\"warnings\":[]}}",
        header(opts, Some(version)),
        js(message)
    )
}

/// Per glyph: n name, f file, u code points, w width, c contours as flat
/// [x, y, type, …] (type 0 off-curve, 1 curve, 2 line, 3 other),
/// a anchors [name, x, y], s draw strokes as SVG path data.
fn data_json(c: &Collected, opts: &PreviewOptions, version: Option<u64>) -> String {
    let mut o = String::with_capacity(c.glyphs.len() * 4000);
    let _ = write!(o, "{{{},\"files\":{},\"glyphs\":[", header(opts, version), c.files);
    for (i, g) in c.glyphs.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        let u: Vec<String> = g.codepoints.iter().map(|c| (*c as u32).to_string()).collect();
        let _ = write!(
            o,
            "{{\"n\":{},\"f\":{},\"u\":[{}],\"w\":{},\"c\":[",
            js(&g.name),
            js(&file_name(&g.file)),
            u.join(","),
            num(g.data.width)
        );
        for (k, contour) in g.data.contours.iter().enumerate() {
            if k > 0 {
                o.push(',');
            }
            let pts: Vec<String> = contour
                .points
                .iter()
                .map(|p| {
                    let t = match p.typ {
                        norad::PointType::OffCurve => 0,
                        norad::PointType::Curve => 1,
                        norad::PointType::Line => 2,
                        _ => 3,
                    };
                    format!("{},{},{t}", num(p.x), num(p.y))
                })
                .collect();
            let _ = write!(o, "[{}]", pts.join(","));
        }
        o.push_str("],\"a\":[");
        let anchors: Vec<String> = g
            .data
            .anchors
            .iter()
            .map(|a| {
                let name = a.name.as_ref().map(|n| n.as_str()).unwrap_or("");
                format!("[{},{},{}]", js(name), num(a.x), num(a.y))
            })
            .collect();
        o.push_str(&anchors.join(","));
        o.push_str("],\"s\":[");
        let strokes: Vec<String> = g.data.strokes.iter().map(|s| js(&mp_path_d(s))).collect();
        o.push_str(&strokes.join(","));
        o.push_str("]}");
    }
    let _ = write!(o, "],\"errors\":{},\"warnings\":{}}}", problems(&c.errors), problems(&c.warnings));
    o
}

/// SVG path data for a MetaPost path (open or closed), as cubic curves.
fn mp_path_d(p: &MpPath) -> String {
    let Some(first) = p.knots.first() else { return String::new() };
    let mut d = format!("M{} {}", num(first.x), num(first.y));
    let n = p.knots.len();
    let segments = if p.closed { n } else { n - 1 };
    for i in 0..segments {
        let a = &p.knots[i];
        let b = &p.knots[(i + 1) % n];
        let _ = write!(
            d,
            "C{} {} {} {} {} {}",
            num(a.right.0),
            num(a.right.1),
            num(b.left.0),
            num(b.left.1),
            num(b.x),
            num(b.y)
        );
    }
    if p.closed {
        d.push('Z');
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_helpers() {
        assert_eq!(js("a\"b\\c</script>"), r#""a\"b\\c\u003c/script>""#);
        assert_eq!(js("ക\n"), "\"ക\\n\"");
        assert_eq!(num(1.0), "1");
        assert_eq!(num(-0.004), "0");
        assert_eq!(num(233.32977), "233.33");
        assert_eq!(num(-12.5), "-12.5");
    }
}
