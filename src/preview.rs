//! `mpfont preview`: an HTML page with every glyph as `mpfont build` would
//! write it (points, handles, anchors, advance width), plus the `draw`
//! strokes and MetaPost errors. `--watch` rebuilds on file changes and
//! serves the page on 127.0.0.1, which reloads itself.

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use crate::figure::Path as MpPath;
use crate::fontbuild::{self, Collected, GlyphOut, RunOptions};

pub struct PreviewOptions {
    pub inputs: Vec<PathBuf>,
    pub output: Option<PathBuf>,
    pub watch: bool,
    pub port: u16,
    /// Vertical guides besides the baseline (e.g. x-height, cap height).
    pub guides: Vec<f64>,
    pub run: RunOptions,
}

pub fn preview(opts: PreviewOptions) -> Result<ExitCode, String> {
    if !opts.watch {
        let out = opts.output.clone().unwrap_or_else(|| PathBuf::from("preview.html"));
        let collected = fontbuild::collect(&opts.inputs, &opts.run)?;
        let html = render(&collected, &opts, None);
        std::fs::write(&out, html).map_err(|e| format!("{}: {e}", out.display()))?;
        println!("{} glyphs → {}", collected.glyphs.len(), out.display());
        return Ok(if collected.errors.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(1) });
    }
    watch(opts)
}

// ---- watch + server ---------------------------------------------------------

struct Page {
    version: u64,
    html: String,
}

fn watch(opts: PreviewOptions) -> Result<ExitCode, String> {
    let listener = TcpListener::bind(("127.0.0.1", opts.port))
        .map_err(|e| format!("cannot listen on 127.0.0.1:{}: {e}", opts.port))?;
    let page = Arc::new(Mutex::new(Page { version: 0, html: error_page("building…", 0) }));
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
            // The page reloads when /version changes, so version and HTML
            // are published together, after the build.
            let version = page.lock().unwrap().version + 1;
            let html = match fontbuild::collect(&opts.inputs, &opts.run) {
                Ok(c) => {
                    let summary = format!(
                        "{} glyphs, {} errors, {} warnings",
                        c.glyphs.len(),
                        c.errors.len(),
                        c.warnings.len()
                    );
                    println!("[{version}] {summary} ({} ms)", start.elapsed().as_millis());
                    render(&c, &opts, Some(version))
                }
                Err(e) => {
                    println!("[{version}] {e}");
                    error_page(&e, version)
                }
            };
            if let Some(out) = &opts.output {
                let _ = std::fs::write(out, &html);
            }
            *page.lock().unwrap() = Page { version, html };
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

/// GET / → the page; GET /version → the build number (the page polls it).
fn serve(stream: TcpStream, page: &Mutex<Page>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(&stream);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    // drain headers
    let mut line = String::new();
    while reader.read_line(&mut line)? > 2 {
        line.clear();
    }
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    let (status, ctype, body) = {
        let p = page.lock().unwrap();
        match path.split('?').next().unwrap_or("/") {
            "/" | "/index.html" => ("200 OK", "text/html; charset=utf-8", p.html.clone()),
            "/version" => ("200 OK", "text/plain", p.version.to_string()),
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

// ---- rendering --------------------------------------------------------------

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn render(c: &Collected, opts: &PreviewOptions, live: Option<u64>) -> String {
    let mut h = String::new();
    let _ = write!(
        h,
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>mpfont preview</title><style>{CSS}</style></head><body>"
    );
    let _ = write!(
        h,
        "<header><b>mpfont preview</b> · {} glyphs from {} files · {} errors · {} warnings{}</header>",
        c.glyphs.len(),
        c.files,
        c.errors.len(),
        c.warnings.len(),
        if live.is_some() { " · <span class=\"live\">live</span>" } else { "" }
    );
    let _ = write!(
        h,
        "<p class=\"legend\"><span class=\"k-on\">●</span> curve point <span class=\"k-line\">■</span> line point \
         <span class=\"k-off\">○</span> handle <span class=\"k-anc\">+</span> anchor \
         <span class=\"k-stroke\">- -</span> draw stroke (not exported) · blue box = advance width</p>"
    );
    for e in &c.errors {
        let _ = write!(h, "<pre class=\"error\"><b>{}</b>\n{}</pre>", esc(&e.file.display().to_string()), esc(&e.message));
    }
    if !c.warnings.is_empty() {
        h.push_str("<ul class=\"warn\">");
        for w in &c.warnings {
            let _ = write!(h, "<li><b>{}</b>: {}</li>", esc(&file_name(&w.file)), esc(&w.message));
        }
        h.push_str("</ul>");
    }
    h.push_str("<div class=\"grid\">");
    for g in &c.glyphs {
        h.push_str(&card(g, &opts.guides));
    }
    h.push_str("</div>");
    if let Some(v) = live {
        let _ = write!(h, "<script>{}</script>", LIVE_JS.replace("VERSION", &v.to_string()));
    }
    h.push_str("</body></html>");
    h
}

fn error_page(e: &str, version: u64) -> String {
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>{CSS}</style></head><body>\
         <pre class=\"error\">{}</pre><script>{}</script></body></html>",
        esc(e),
        LIVE_JS.replace("VERSION", &version.to_string())
    )
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn card(g: &GlyphOut, guides: &[f64]) -> String {
    let d = &g.data;
    // View: advance box from -250 to 850 (a 1000-unit em), grown to fit
    // every point, stroke and anchor.
    let (mut x0, mut x1, mut y0, mut y1) = (0.0f64, d.width.max(1.0), -250.0f64, 850.0f64);
    let mut grow = |x: f64, y: f64| {
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    };
    for c in &d.contours {
        for p in &c.points {
            grow(p.x, p.y);
        }
    }
    for s in &d.strokes {
        for k in &s.knots {
            grow(k.x, k.y);
        }
    }
    for a in &d.anchors {
        grow(a.x, a.y);
    }
    let pad = 0.06 * (x1 - x0).max(y1 - y0);
    let (vx, vy, vw, vh) = (x0 - pad, -(y1 + pad), x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad);
    let r = 0.011 * vw.max(vh); // point size
    let sw = 0.004 * vw.max(vh); // line width

    let mut s = String::new();
    let _ = write!(s, "<figure><svg viewBox=\"{vx:.1} {vy:.1} {vw:.1} {vh:.1}\"><g transform=\"scale(1,-1)\">");
    let _ = write!(
        s,
        "<rect x=\"0\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" class=\"adv\" style=\"stroke-width:{sw:.2}\"/>",
        y0,
        d.width,
        y1 - y0
    );
    let _ = write!(s, "<line x1=\"{:.1}\" y1=\"0\" x2=\"{:.1}\" y2=\"0\" class=\"base\" style=\"stroke-width:{sw:.2}\"/>", x0 - pad, x1 + pad);
    for gy in guides {
        let _ = write!(
            s,
            "<line x1=\"{:.1}\" y1=\"{gy}\" x2=\"{:.1}\" y2=\"{gy}\" class=\"guide\" style=\"stroke-width:{sw:.2}\"/>",
            x0 - pad,
            x1 + pad
        );
    }
    // outline
    let mut path = String::new();
    for c in &d.contours {
        path.push_str(&contour_d(c));
    }
    let _ = write!(s, "<path d=\"{path}\" class=\"fill\"/>");
    // strokes (not exported)
    for st in &d.strokes {
        let _ = write!(s, "<path d=\"{}\" class=\"stroke\" style=\"stroke-width:{:.2};stroke-dasharray:{:.1}\"/>", mp_path_d(st), sw * 1.5, sw * 6.0);
    }
    // handles, then points
    for c in &d.contours {
        let pts = &c.points;
        let n = pts.len();
        for (i, p) in pts.iter().enumerate() {
            if p.typ == norad::PointType::OffCurve {
                let prev = &pts[(i + n - 1) % n];
                let q = if prev.typ != norad::PointType::OffCurve { prev } else { &pts[(i + 1) % n] };
                let _ = write!(
                    s,
                    "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" class=\"hl\" style=\"stroke-width:{sw:.2}\"/>",
                    q.x, q.y, p.x, p.y
                );
            }
        }
        for p in pts {
            match p.typ {
                norad::PointType::OffCurve => {
                    let _ = write!(s, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" class=\"off\" style=\"stroke-width:{sw:.2}\"/>", p.x, p.y, r * 0.75);
                }
                norad::PointType::Line => {
                    let _ = write!(s, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" class=\"line\"/>", p.x - r, p.y - r, 2.0 * r, 2.0 * r);
                }
                _ => {
                    let _ = write!(s, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{r:.2}\" class=\"on\"/>", p.x, p.y);
                }
            }
        }
    }
    for a in &d.anchors {
        let name = a.name.as_ref().map(|n| n.as_str()).unwrap_or("");
        let _ = write!(
            s,
            "<path d=\"M{:.1},{:.1}h{:.1}M{:.1},{:.1}v{:.1}\" class=\"anc\" style=\"stroke-width:{:.2}\"/>\
             <text x=\"{:.1}\" y=\"{:.1}\" transform=\"scale(1,-1)\" class=\"anct\" style=\"font-size:{:.1}px\">{}</text>",
            a.x - 2.0 * r,
            a.y,
            4.0 * r,
            a.x,
            a.y - 2.0 * r,
            4.0 * r,
            sw * 1.5,
            a.x + 2.5 * r,
            -a.y - r,
            5.0 * r,
            esc(name)
        );
    }
    s.push_str("</g></svg>");
    let unicode = if g.codepoints.is_empty() {
        "no unicode".to_string()
    } else {
        g.codepoints.iter().map(|c| format!("U+{:04X}", *c as u32)).collect::<Vec<_>>().join(" ")
    };
    let points: usize = d.contours.iter().map(|c| c.points.len()).sum();
    let _ = write!(
        s,
        "<figcaption><b>{}</b> <span class=\"file\">{}</span><br>{unicode} · width {}<br>{} contours · {points} points · {} anchors</figcaption></figure>",
        esc(&g.name),
        esc(&file_name(&g.file)),
        fmt_num(d.width),
        d.contours.len(),
        d.anchors.len()
    );
    s
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.2}") }
}

/// SVG path data for a UFO contour (closed; starts at an on-curve point).
fn contour_d(c: &norad::Contour) -> String {
    let pts = &c.points;
    let Some(k) = pts.iter().position(|p| p.typ != norad::PointType::OffCurve) else {
        return String::new();
    };
    let n = pts.len();
    let start = &pts[k];
    let mut d = format!("M{:.2},{:.2}", start.x, start.y);
    let mut pending: Vec<&norad::ContourPoint> = Vec::new();
    for i in 1..=n {
        let p = &pts[(k + i) % n];
        match p.typ {
            norad::PointType::OffCurve => pending.push(p),
            norad::PointType::Curve if pending.len() == 2 => {
                let _ = write!(
                    d,
                    "C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}",
                    pending[0].x, pending[0].y, pending[1].x, pending[1].y, p.x, p.y
                );
                pending.clear();
            }
            _ => {
                let _ = write!(d, "L{:.2},{:.2}", p.x, p.y);
                pending.clear();
            }
        }
    }
    d.push('Z');
    d
}

/// SVG path data for a MetaPost path (open or closed), as cubic curves.
fn mp_path_d(p: &MpPath) -> String {
    let Some(first) = p.knots.first() else { return String::new() };
    let mut d = format!("M{:.2},{:.2}", first.x, first.y);
    let n = p.knots.len();
    let segments = if p.closed { n } else { n - 1 };
    for i in 0..segments {
        let a = &p.knots[i];
        let b = &p.knots[(i + 1) % n];
        let _ = write!(d, "C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}", a.right.0, a.right.1, b.left.0, b.left.1, b.x, b.y);
    }
    if p.closed {
        d.push('Z');
    }
    d
}

const LIVE_JS: &str = "\
const v=VERSION;\
addEventListener('load',()=>{const y=sessionStorage.getItem('mpf-y');if(y)scrollTo(0,+y);});\
setInterval(async()=>{try{const r=await fetch('/version',{cache:'no-store'});\
if(+(await r.text())!==v){sessionStorage.setItem('mpf-y',scrollY);location.reload();}}catch(e){}},500);";

const CSS: &str = "\
body{font:14px system-ui,sans-serif;margin:1.2rem;color:#222;background:#fafafa}\
header{font-size:15px;margin-bottom:.4rem}.live{color:#27ae60;font-weight:600}\
.legend{color:#555;margin:.2rem 0 .8rem}.legend span{margin-left:.6rem}\
.k-on{color:#2e86de}.k-line{color:#27ae60}.k-off{color:#e67e22}.k-anc{color:#c0392b;font-weight:700}.k-stroke{color:#8e44ad}\
.grid{display:flex;flex-wrap:wrap;gap:.8rem}\
figure{margin:0;background:#fff;border:1px solid #ddd;border-radius:6px;padding:.4rem;width:240px}\
svg{width:100%;height:270px;display:block}figcaption{font-size:12.5px;line-height:1.45}.file{color:#888}\
.adv{fill:#f0f4ff;stroke:#9ab}.base{stroke:#c88}.guide{stroke:#bbb;stroke-dasharray:8 8}\
.fill{fill:#222;fill-opacity:.82}.stroke{fill:none;stroke:#8e44ad;stroke-opacity:.7}\
.hl{stroke:#e67e22}.on{fill:#2e86de}.line{fill:#27ae60}.off{fill:#fff;stroke:#e67e22}\
.anc{stroke:#c0392b}.anct{fill:#c0392b}\
.error{background:#fdecea;border:1px solid #e6a5a0;padding:.6rem;white-space:pre-wrap;font-size:12.5px}\
.warn{background:#fff8e1;border:1px solid #f0d58a;padding:.4rem 1.6rem;font-size:13px}";
