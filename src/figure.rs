//! Shipped-out figures, copied out of mplib's edge objects (library mode).

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};

use crate::ffi;

/// A Bézier knot: on-curve point plus incoming (`left`) and outgoing
/// (`right`) control points, as MetaPost stores them.
#[derive(Clone, Debug, PartialEq)]
pub struct Knot {
    pub x: f64,
    pub y: f64,
    pub left: (f64, f64),
    pub right: (f64, f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub knots: Vec<Knot>,
    /// false for an open path (first knot's left / last knot's right are
    /// endpoints and unused).
    pub closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Object {
    /// `fill`; `pen` = filled with a pen too (`filldraw`).
    Fill { path: Path, pen: bool, pre: Option<String>, post: Option<String> },
    Stroke { path: Path, pre: Option<String>, post: Option<String> },
    /// `infont` text (e.g. `label`); transform = tx, ty, txx, txy, tyx, tyy.
    Text { text: String, font: String, transform: [f64; 6], pre: Option<String>, post: Option<String> },
    StartClip(Path),
    StopClip,
    StartBounds(Path),
    StopBounds,
    Special(String),
}

impl Figure {
    /// Text after `prefix` of the first `special` starting with it.
    pub fn special_value(&self, prefix: &str) -> Option<String> {
        self.objects.iter().find_map(|o| match o {
            Object::Special(s) => s.strip_prefix(prefix).map(|v| v.trim().to_string()),
            _ => None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub charcode: i32,
    /// minx, miny, maxx, maxy (after setbounds)
    pub bbox: [f64; 4],
    /// width, height, depth, italic correction (charwd, charht, chardp, charic)
    pub metrics: [f64; 4],
    pub objects: Vec<Object>,
}

const FILL: c_int = 1;
const STROKED: c_int = 2;
const TEXT: c_int = 3;
const START_CLIP: c_int = 4;
const START_BOUNDS: c_int = 5;
const STOP_CLIP: c_int = 6;
const STOP_BOUNDS: c_int = 7;
const SPECIAL: c_int = 8;
const ENDPOINT: c_int = 0;

/// Copies a detached figure list (from `mpf_take_figures`). Does not free it.
///
/// # Safety
/// `list` must be a valid figure list from mplib or null.
pub unsafe fn copy_figures(list: *mut c_void) -> Vec<Figure> {
    let mut out = Vec::new();
    let mut fig = list;
    while !fig.is_null() {
        let mut bbox = [0.0; 4];
        let mut metrics = [0.0; 4];
        ffi::mpf_figure_bbox(fig, bbox.as_mut_ptr());
        ffi::mpf_figure_metrics(fig, metrics.as_mut_ptr());
        let mut objects = Vec::new();
        let mut obj = ffi::mpf_figure_objects(fig);
        while !obj.is_null() {
            if let Some(o) = copy_object(obj) {
                objects.push(o);
            }
            obj = ffi::mpf_object_next(obj);
        }
        out.push(Figure { charcode: ffi::mpf_figure_charcode(fig), bbox, metrics, objects });
        fig = ffi::mpf_figure_next(fig);
    }
    out
}

unsafe fn copy_object(obj: *mut c_void) -> Option<Object> {
    let pre = || opt_string(ffi::mpf_object_prescript(obj));
    let post = || opt_string(ffi::mpf_object_postscript(obj));
    let path = || copy_path(ffi::mpf_object_path(obj));
    Some(match ffi::mpf_object_type(obj) {
        FILL => Object::Fill { path: path(), pen: !ffi::mpf_object_pen(obj).is_null(), pre: pre(), post: post() },
        STROKED => Object::Stroke { path: path(), pre: pre(), post: post() },
        TEXT => {
            let mut len = 0usize;
            let mut font: *const c_char = std::ptr::null();
            let mut t = [0.0; 6];
            let data = ffi::mpf_text(obj, &mut len, &mut font, t.as_mut_ptr());
            let text = if data.is_null() {
                String::new()
            } else {
                String::from_utf8_lossy(std::slice::from_raw_parts(data.cast::<u8>(), len)).into_owned()
            };
            Object::Text { text, font: opt_string(font).unwrap_or_default(), transform: t, pre: pre(), post: post() }
        }
        START_CLIP => Object::StartClip(path()),
        STOP_CLIP => Object::StopClip,
        START_BOUNDS => Object::StartBounds(path()),
        STOP_BOUNDS => Object::StopBounds,
        SPECIAL => Object::Special(pre().unwrap_or_default()),
        _ => return None,
    })
}

unsafe fn copy_path(first: *mut c_void) -> Path {
    let mut knots = Vec::new();
    let mut closed = true;
    let mut k = first;
    while !k.is_null() {
        let mut v = [0.0; 6];
        let (mut lt, mut rt) = (0, 0);
        let next = ffi::mpf_knot(k, v.as_mut_ptr(), &mut lt, &mut rt);
        if knots.is_empty() && lt == ENDPOINT {
            closed = false;
        }
        knots.push(Knot { x: v[0], y: v[1], left: (v[2], v[3]), right: (v[4], v[5]) });
        if next == first || rt == ENDPOINT && !closed {
            break;
        }
        k = next;
    }
    Path { knots, closed }
}

unsafe fn opt_string(p: *const c_char) -> Option<String> {
    (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finder::Finder;
    use crate::mp::{Config, Io, Mp};

    pub(super) fn library_mp() -> Mp {
        library_mp_math("scaled")
    }

    pub(super) fn library_mp_math(math: &str) -> Mp {
        let embedded = crate::resources::materialize().expect("embedded files");
        Mp::new(Config {
            io: Io::Library,
            math: math.into(),
            ini: false,
            // mpost.mp ends with `dump`, which stops a library-mode job.
            mem_name: Some("plain".into()),
            // nonstopmode would abort when the source needs a second terminal
            // line; noninteractive mplib never stops on errors anyway.
            interaction: None,
            command_line: None,
            job_name: Some("test".into()),
            halt_on_error: false,
            file_line_error_style: false,
            error_line: None,
            half_error_line: None,
            max_print_line: None,
            finder: Finder { include: vec![], embedded: Some(embedded) },
        })
        .expect("mplib instance")
    }

    #[test]
    fn library_mode_figure_objects() {
        let mut mp = library_mp();
        let src = r#"beginfig(65);
            fill unitsquare scaled 100;
            draw (0,0)--(10,10);
            label("x", (50,120));
            special "glyph:A";
            setbounds currentpicture to (0,0)--(600,0)--(600,700)--(0,700)--cycle;
            endfig;"#;
        let history = mp.execute(src);
        assert!(history <= 1, "history {history}: {}", mp.term_out());
        let figs = mp.take_figures();
        assert_eq!(figs.len(), 1);
        let f = &figs[0];
        assert_eq!(f.charcode, 65);
        assert_eq!(f.bbox, [0.0, 0.0, 600.0, 700.0]);

        let fills: Vec<_> = f.objects.iter().filter(|o| matches!(o, Object::Fill { .. })).collect();
        let Object::Fill { path, pen, .. } = fills[0] else { unreachable!() };
        assert!(path.closed && !pen);
        let corners: Vec<_> = path.knots.iter().map(|k| (k.x, k.y)).collect();
        assert_eq!(corners, [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]);

        let Some(Object::Stroke { path, .. }) = f.objects.iter().find(|o| matches!(o, Object::Stroke { .. })) else {
            panic!("no stroke")
        };
        assert!(!path.closed);
        assert_eq!(path.knots.len(), 2);

        assert!(f.objects.iter().any(|o| matches!(o, Object::Text { text, font, .. } if text == "x" && font == "cmr10")));
        // mp_gr_export puts specials first, then the picture in drawing order.
        assert_eq!(f.objects[0], Object::Special("glyph:A".into()));
        assert!(matches!(f.objects[1], Object::StartBounds(_)));
        assert_eq!(f.objects.last(), Some(&Object::StopBounds));

        // Taken figures are gone; the next ones start fresh.
        assert!(mp.take_figures().is_empty());
        mp.execute("beginfig(66); fill fullcircle scaled 10; endfig;");
        assert_eq!(mp.take_figures()[0].charcode, 66);
    }
}

#[cfg(test)]
mod leak_tests {
    use super::tests::{library_mp, library_mp_math};

    /// mplib leaves macro and variable nodes allocated, and the preloaded
    /// mem file open, after mp_finish; src/alloc.c frees and closes them.
    /// Every tracked block and file must be gone afterwards.
    #[test]
    fn finished_instances_free_everything() {
        let live = || unsafe { crate::ffi::mpf_thread_live() };
        let before = live();
        for _ in 0..5 {
            let mut mp = library_mp();
            mp.execute("def f(expr a) = a*2 enddef; numeric q[]; q1 := f(3);");
            mp.execute("beginfig(1); fill fullcircle scaled 100; label(\"x\", (0,0)); endfig;");
            assert_eq!(mp.take_figures().len(), 1);
            assert!(live() > before, "nothing tracked: allocation hooks not active");
            mp.finish();
        }
        assert_eq!(live(), before);
        // and an instance dropped without finish()
        drop(library_mp());
        assert_eq!(live(), before);
    }

    /// The decimal number system is untracked: its factorial cache is
    /// process-wide and must survive the instance that filled it.
    #[test]
    fn decimal_cache_outlives_instances() {
        for _ in 0..3 {
            let mut mp = library_mp_math("decimal");
            let h = mp.execute("message decimal sind 30 & \" \" & decimal cosd 60; beginfig(1); fill fullcircle scaled 10; endfig;");
            assert!(h <= 1, "history {h}: {}", mp.term_out());
            assert!(mp.term_out().contains("0.5"), "{}", mp.term_out());
            assert_eq!(mp.take_figures().len(), 1);
            mp.finish();
        }
    }
}

