//! MetaPost figures → UFO glyphs.
//!
//! Rules (see README "mpfont build"):
//! - contours: every `fill` path; strokes are previews and are left out
//! - anchors: `label` text objects (Nupuram: `def anchor = label enddef`),
//!   placed where svgout puts the text (tx, ty)
//! - advance width: charwd, or the right edge of the bounds when charwd = 0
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
    use norad::{ContourPoint, PointType};
    let n = path.knots.len();
    let mut points = Vec::with_capacity(3 * n);
    for i in 0..n {
        let p = &path.knots[i];
        let q = &path.knots[(i + 1) % n];
        if is_curved(p, q) {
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
    pub anchors: Vec<norad::Anchor>,
    /// `draw` paths: not exported, shown by `mpfont preview`.
    pub strokes: Vec<Path>,
    pub warnings: Vec<String>,
}

pub fn glyph_data(fig: &Figure) -> GlyphData {
    let mut contours = Vec::new();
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
    let width = if fig.metrics[0] != 0.0 { fig.metrics[0] } else { fig.bbox[2] };
    GlyphData { width, contours, anchors, strokes, warnings }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn k(x: f64, y: f64, l: (f64, f64), r: (f64, f64)) -> Knot {
        Knot { x, y, left: l, right: r }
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
    fn names_to_codepoints() {
        assert_eq!(codepoints_for_name("a"), ['a']);
        assert_eq!(codepoints_for_name("ക"), ['ക']);
        assert_eq!(codepoints_for_name("uni0D15"), ['\u{0D15}']);
        assert_eq!(codepoints_for_name("u1F600"), ['😀']);
        assert!(codepoints_for_name("a.alt").is_empty());
        assert!(codepoints_for_name("ka_virama").is_empty());
    }
}
