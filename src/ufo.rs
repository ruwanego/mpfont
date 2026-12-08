//! MetaPost figures → UFO glyphs.
//!
//! Rules (see README "mpfont build"):
//! - contours: every `fill` path; strokes are previews and are left out
//! - anchors: `label` text objects (Nupuram: `def anchor = label enddef`),
//!   placed where svgout puts the text (tx, ty)
//! - advance width: charwd; when charwd = 0 the glyph box is the picture's
//!   bounds (setbounds), as in MetaPost's SVG output: the outline is moved so
//!   the bounds start at x = 0, and the width is the bounds' width
//! - straight segments: controls on the chord (see is_curved)

use crate::figure::{Figure, Knot, Object, Path};

/// Straight-segment test: both control points on the chord and between its
/// ends (within LINE_EPS font units). MetaPost stores `a--b` as a cubic with
/// controls at the thirds; this finds those, and scaled ones, at any size.
///
/// Not svgout's mp_is_curved: that one wants controls at the exact thirds
/// within a fixed 0.002, so `unitsquare scaled 700` (thirds rounded in
/// 16.16 fixed point, off by 0.0036) becomes curves, and the same edge can
/// be a line in a small master and a curve in a big one.
pub fn is_curved(p: &Knot, q: &Knot) -> bool {
    const LINE_EPS: f64 = 0.01;
    let (cx, cy) = (q.x - p.x, q.y - p.y);
    let len = cx.hypot(cy);
    let on_chord = |c: (f64, f64)| {
        let (dx, dy) = (c.0 - p.x, c.1 - p.y);
        if len < LINE_EPS {
            return dx.hypot(dy) <= LINE_EPS; // zero-length segment
        }
        let off = (dx * cy - dy * cx).abs() / len; // distance from the line
        let along = (dx * cx + dy * cy) / len; // position along the chord
        off <= LINE_EPS && along >= -LINE_EPS && along <= len + LINE_EPS
    };
    !(on_chord(p.right) && on_chord(q.left))
}

/// One closed MetaPost path → UFO contour points: per segment either one
/// `line` point, or two off-curve points and a `curve` point.
pub fn contour(path: &Path) -> norad::Contour {
    contour_with(path, |_| false)
}

/// Segment k runs from knot k to knot k+1.
pub fn segment_is_curved(path: &Path, k: usize) -> bool {
    let n = path.knots.len();
    is_curved(&path.knots[k], &path.knots[(k + 1) % n])
}

/// Like `contour`, but segments where `force_curve(k)` stay curves even if
/// straight (masters must agree on every segment's type).
pub fn contour_with(path: &Path, force_curve: impl Fn(usize) -> bool) -> norad::Contour {
    use norad::{ContourPoint, PointType};
    let n = path.knots.len();
    let mut points = Vec::with_capacity(3 * n);
    for i in 0..n {
        let p = &path.knots[i];
        let q = &path.knots[(i + 1) % n];
        if force_curve(i) || is_curved(p, q) {
            points.push(ContourPoint::new(p.right.0, p.right.1, PointType::OffCurve, false, None, None));
            points.push(ContourPoint::new(q.left.0, q.left.1, PointType::OffCurve, false, None, None));
            points.push(ContourPoint::new(q.x, q.y, PointType::Curve, false, None, None));
        } else {
            points.push(ContourPoint::new(q.x, q.y, PointType::Line, false, None, None));
        }
    }
    norad::Contour::new(points, None)
}

/// What one figure contributes to a glyph, plus notes for the user.
pub struct GlyphData {
    pub width: f64,
    pub contours: Vec<norad::Contour>,
    /// The closed fill paths the contours come from, one per contour.
    pub fills: Vec<Path>,
    pub anchors: Vec<norad::Anchor>,
    /// `draw` paths: not exported, shown by `mpfont preview`.
    pub strokes: Vec<Path>,
    pub warnings: Vec<String>,
}

impl GlyphData {
    /// Moves outlines, anchors and strokes (not the advance width).
    pub fn translate(&mut self, dx: f64, dy: f64) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        for c in &mut self.contours {
            for p in &mut c.points {
                p.x += dx;
                p.y += dy;
            }
        }
        for a in &mut self.anchors {
            a.x += dx;
            a.y += dy;
        }
        for s in self.strokes.iter_mut().chain(&mut self.fills) {
            for k in &mut s.knots {
                k.x += dx;
                k.y += dy;
                k.left = (k.left.0 + dx, k.left.1 + dy);
                k.right = (k.right.0 + dx, k.right.1 + dy);
            }
        }
    }
}

pub fn glyph_data(fig: &Figure) -> GlyphData {
    let mut contours = Vec::new();
    let mut fills = Vec::new();
    let mut anchors = Vec::new();
    let mut warnings = Vec::new();
    let mut strokes = Vec::new();
    let mut clips = 0;
    for obj in &fig.objects {
        match obj {
            Object::Fill { path, pen, .. } => {
                if *pen {
                    warnings.push("filldraw: the pen around the outline is not included".into());
                }
                if !path.closed {
                    warnings.push("open fill path skipped".into());
                    continue;
                }
                contours.push(contour(path));
                fills.push(path.clone());
            }
            Object::Stroke { path, .. } => strokes.push(path.clone()),
            Object::Text { text, transform, .. } => match norad::Name::new(text) {
                Ok(name) => anchors.push(norad::Anchor::new(transform[0], transform[1], Some(name), None, None)),
                Err(_) => warnings.push(format!("label {text:?} is not a valid anchor name")),
            },
            Object::StartClip(_) => clips += 1,
            _ => {}
        }
    }
    if clips > 0 {
        warnings.push(format!("{clips} clip(s) ignored: outlines are written unclipped"));
    }
    let advance = fig.special_value("advance:").and_then(|v| v.parse::<f64>().ok());
    let (width, dx) = if let Some(a) = advance {
        (a, 0.0)
    } else if fig.metrics[0] != 0.0 {
        (fig.metrics[0], 0.0)
    } else {
        (fig.bbox[2] - fig.bbox[0], -fig.bbox[0])
    };
    let mut data = GlyphData { width, contours, fills, anchors, strokes, warnings };
    data.translate(dx, 0.0);
    data
}

/// Unicode code points for a glyph name (Nupuram's rule plus uniXXXX/uXXXXX):
/// a one-character name is that character; `.suffix` names (alternates)
/// get none.
pub fn codepoints_for_name(name: &str) -> Vec<char> {
    if name.contains('.') && name.chars().count() > 1 {
        return vec![];
    }
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return vec![c];
    }
    let hex = |s: &str| u32::from_str_radix(s, 16).ok().and_then(char::from_u32);
    if let Some(h) = name.strip_prefix("uni").filter(|h| h.len() == 4) {
        return hex(h).into_iter().collect();
    }
    if let Some(h) = name.strip_prefix('u').filter(|h| (4..=6).contains(&h.len())) {
        return hex(h).into_iter().collect();
    }
    vec![]
}

/// ASCII names for glyph names that are not ASCII (Nupuram names glyph
/// files by their text: `ക്ക.mp`). ufo2ft writes UFO glyph names into the
/// `post` table, which cannot hold them, before it applies production
/// names, so the UFO itself gets these names. Each run of
/// non-ASCII characters becomes `uniXXXX...` (AGL ligature form), or
/// `uXXXXX` parts joined by `_` if it has characters outside the BMP; ASCII
/// stays: `ക്ക` → `uni0D150D4D0D15`, `ക.alt` → `uni0D15.alt`. A name that
/// would clash gets `.1`, `.2`, ...
pub fn ascii_names<'a>(names: impl Iterator<Item = &'a str> + Clone) -> Vec<(String, String)> {
    let mut taken: std::collections::HashSet<String> = names.clone().map(str::to_string).collect();
    let mut out = Vec::new();
    for name in names.filter(|n| !n.is_ascii()) {
        let mut prod = String::new();
        let mut run: Vec<char> = Vec::new();
        let flush = |run: &mut Vec<char>, prod: &mut String| {
            if run.is_empty() {
                return;
            }
            if run.iter().all(|&c| (c as u32) <= 0xFFFF) {
                prod.push_str("uni");
                for &c in run.iter() {
                    prod.push_str(&format!("{:04X}", c as u32));
                }
            } else {
                let parts: Vec<String> = run
                    .iter()
                    .map(|&c| if (c as u32) <= 0xFFFF { format!("uni{:04X}", c as u32) } else { format!("u{:X}", c as u32) })
                    .collect();
                prod.push_str(&parts.join("_"));
            }
            run.clear();
        };
        for c in name.chars() {
            if c.is_ascii() {
                flush(&mut run, &mut prod);
                prod.push(c);
            } else {
                run.push(c);
            }
        }
        flush(&mut run, &mut prod);
        let mut unique = prod.clone();
        let mut n = 0;
        while taken.contains(&unique) {
            n += 1;
            unique = format!("{prod}.{n}");
        }
        taken.insert(unique.clone());
        out.push((name.to_string(), unique));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(x: f64, y: f64, l: (f64, f64), r: (f64, f64)) -> Knot {
        Knot { x, y, left: l, right: r }
    }

    #[test]
    fn ascii_names_for_non_ascii() {
        let names = ["a", "ക്ക", "ക.alt", "ß", "😀x", "uni00DF"];
        let got = ascii_names(names.iter().copied());
        assert_eq!(
            got,
            [
                ("ക്ക".to_string(), "uni0D150D4D0D15".to_string()),
                ("ക.alt".into(), "uni0D15.alt".into()),
                ("ß".into(), "uni00DF.1".into()), // uni00DF is taken
                ("😀x".into(), "u1F600x".into()),
            ]
        );
    }

    #[test]
    fn straight_segments() {
        // a--b: controls at the thirds
        let a = k(0.0, 0.0, (0.0, 0.0), (10.0 / 3.0, 0.0));
        let b = k(10.0, 0.0, (20.0 / 3.0, 0.0), (10.0, 0.0));
        assert!(!is_curved(&a, &b));
        // unitsquare yscaled 700: thirds rounded in fixed point (233.3298)
        let a = k(160.0, 0.0, (160.0, 0.0), (160.0, 233.32977294921875));
        let b = k(160.0, 700.0, (160.0, 466.67022705078125), (160.0, 700.0));
        assert!(!is_curved(&a, &b));
        // diagonal line
        let a = k(0.0, 0.0, (0.0, 0.0), (100.0, 50.0));
        let b = k(300.0, 150.0, (200.0, 100.0), (300.0, 150.0));
        assert!(!is_curved(&a, &b));
        // controls on the endpoints
        assert!(!is_curved(&k(0.0, 0.0, (0.0, 0.0), (0.0, 0.0)), &k(5.0, 5.0, (5.0, 5.0), (5.0, 5.0))));
        // a real curve
        assert!(is_curved(&k(0.0, 0.0, (0.0, 0.0), (0.0, 5.0)), &k(10.0, 0.0, (10.0, 5.0), (10.0, 0.0))));
        // collinear but overshooting the end: a curve that doubles back
        let a = k(0.0, 0.0, (0.0, 0.0), (20.0, 0.0));
        let b = k(10.0, 0.0, (5.0, 0.0), (10.0, 0.0));
        assert!(is_curved(&a, &b));
    }

    #[test]
    fn width_from_bounds_or_charwd() {
        use crate::figure::{Figure, Object};
        let sq = |x0: f64| Path {
            knots: [(x0, 0.0), (x0 + 100.0, 0.0), (x0 + 100.0, 100.0), (x0, 100.0)]
                .iter()
                .map(|&(x, y)| k(x, y, (x, y), (x, y)))
                .collect(),
            closed: true,
        };
        let fig = |charwd: f64| Figure {
            charcode: 0,
            bbox: [40.0, 0.0, 240.0, 1000.0],
            metrics: [charwd, 0.0, 0.0, 0.0],
            objects: vec![Object::Fill { path: sq(80.0), pen: false, pre: None, post: None }],
        };
        // charwd = 0: the bounds are the glyph box, as in MetaPost's SVG output
        let d = glyph_data(&fig(0.0));
        assert_eq!(d.width, 200.0);
        assert_eq!(d.contours[0].points.iter().map(|p| p.x).fold(f64::MAX, f64::min), 40.0);
        // charwd set: origin kept
        let d = glyph_data(&fig(300.0));
        assert_eq!(d.width, 300.0);
        assert_eq!(d.contours[0].points.iter().map(|p| p.x).fold(f64::MAX, f64::min), 80.0);
    }

    #[test]
    fn names_to_codepoints() {
        assert_eq!(codepoints_for_name("a"), ['a']);
        assert_eq!(codepoints_for_name("ക"), ['ക']);
        assert_eq!(codepoints_for_name("uni0D15"), ['\u{0D15}']);
        assert_eq!(codepoints_for_name("u1F600"), ['😀']);
        assert!(codepoints_for_name("a.alt").is_empty());
        assert!(codepoints_for_name("ka_virama").is_empty());
    }
}
