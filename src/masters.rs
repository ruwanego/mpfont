//! `mpfont build --designspace`: one UFO per designspace source (master),
//! a compatibility check (what interpolation needs), then the designspace
//! itself, written next to the UFOs with their new paths.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use norad::designspace::{Axis, DesignSpaceDocument, Source};
use norad::PointType;

use crate::fontbuild::{self, GlyphOut, RunOptions};

/// Replaced by the source's name in every `-s` value.
pub const SOURCE_PLACEHOLDER: &str = "{source}";

pub struct MastersOptions {
    pub designspace: PathBuf,
    /// Directory for the UFOs and the designspace.
    pub output: PathBuf,
    pub inputs: Vec<PathBuf>,
    /// Family name for sources without `familyname`.
    pub family: String,
    pub upm: u32,
    pub run: RunOptions,
}

pub fn build(opts: MastersOptions) -> Result<ExitCode, String> {
    let ds_path = &opts.designspace;
    let mut doc = DesignSpaceDocument::load(ds_path).map_err(|e| format!("{}: {e}", ds_path.display()))?;
    if doc.sources.is_empty() {
        return Err(format!("{}: no sources", ds_path.display()));
    }
    if opts.output.exists() && !opts.output.is_dir() {
        return Err(format!("{} exists and is not a directory", opts.output.display()));
    }
    let ds_name = ds_path.file_name().ok_or("designspace path has no file name")?;
    let ds_out = opts.output.join(ds_name);
    if same_file(&ds_out, ds_path) {
        return Err(format!("{} would replace the input designspace; choose another -o", ds_out.display()));
    }

    // Names and output files, all checked before anything runs.
    let mut masters = Vec::new();
    let mut used = BTreeSet::new();
    for (i, s) in doc.sources.iter().enumerate() {
        let name = s.name.clone().or_else(|| s.stylename.clone()).ok_or(format!("source {} has no name", i + 1))?;
        let file = Path::new(&s.filename)
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .ok_or(format!("source {name}: filename {:?} has no file name", s.filename))?;
        if !used.insert(file.to_lowercase()) {
            return Err(format!("two sources write {file}"));
        }
        masters.push((name, file));
    }
    let files = fontbuild::collect_inputs(&opts.inputs)?;
    for (_, file) in &masters {
        fontbuild::check_output(&opts.output.join(file), &files)?;
    }
    std::fs::create_dir_all(&opts.output).map_err(|e| format!("{}: {e}", opts.output.display()))?;

    let default = default_source(&doc.axes, &doc.sources);
    let mut built: Vec<(String, Vec<GlyphOut>)> = Vec::new();
    let mut errors = 0;
    let mut files_read = 0;
    for (name, _) in &masters {
        let mut run = opts.run.clone();
        for set in &mut run.sets {
            set.1 = set.1.replace(SOURCE_PLACEHOLDER, name);
        }
        let collected = fontbuild::collect(&opts.inputs, &run)?;
        for w in &collected.warnings {
            eprintln!("[{name}] {}: {}", w.file.display(), w.message);
        }
        for e in &collected.errors {
            eprintln!("[{name}] {}: {}", e.file.display(), e.message);
        }
        errors += collected.errors.len();
        files_read = collected.files;
        built.push((name.clone(), collected.glyphs));
    }

    let kept = harmonize(&mut built);
    if kept > 0 {
        println!("{kept} straight segment(s) kept as curves: they are curves in another master");
    }
    let mut renamed = 0;
    for (source, ((name, file), (_, glyphs))) in doc.sources.iter().zip(masters.iter().zip(&built)) {
        let family = source.familyname.clone().unwrap_or_else(|| opts.family.clone());
        let style = source.stylename.clone().unwrap_or_else(|| name.clone());
        let out = opts.output.join(file);
        renamed = fontbuild::write_ufo(&out, &family, &style, opts.upm, glyphs)?;
        println!("{name}: {} glyphs from {files_read} files → {}", glyphs.len(), out.display());
    }
    fontbuild::print_renamed(renamed);

    let problems = compatibility(&built, default);
    for p in &problems {
        eprintln!("incompatible: {p}");
    }
    for (s, (_, file)) in doc.sources.iter_mut().zip(&masters) {
        s.filename = file.clone();
    }
    doc.save(&ds_out).map_err(|e| format!("{}: {e}", ds_out.display()))?;
    println!(
        "{} masters, default {} → {}{}",
        built.len(),
        built[default].0,
        ds_out.display(),
        if problems.is_empty() { ", compatible" } else { "" }
    );
    if errors > 0 || !problems.is_empty() {
        eprintln!("{errors} error(s), {} incompatible glyph(s)", problems.len());
        return Ok(ExitCode::from(1));
    }
    Ok(ExitCode::SUCCESS)
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The source at every axis default (in design coordinates), else the first.
pub fn default_source(axes: &[Axis], sources: &[Source]) -> usize {
    let design_default = |a: &Axis| {
        a.map
            .as_ref()
            .and_then(|m| m.iter().find(|m| m.input == a.default).map(|m| m.output))
            .unwrap_or(a.default)
    };
    sources
        .iter()
        .position(|s| {
            axes.iter().all(|a| {
                let v = s.location.iter().find(|d| d.name == a.name).and_then(|d| d.xvalue);
                v.unwrap_or(design_default(a)) == design_default(a)
            })
        })
        .unwrap_or(0)
}

/// A straight segment becomes a `line` point, a curve two off-curve points
/// and a `curve` point. Where one master has a curve and another a straight
/// segment, the straight one is written as a curve too (its own MetaPost
/// controls, so the shape is the same). Returns how many segments that kept.
/// Glyphs whose paths do not match (contour or knot counts) are left alone:
/// `compatibility` reports them.
pub fn harmonize(masters: &mut [(String, Vec<GlyphOut>)]) -> usize {
    let mut where_: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
    for (m, (_, glyphs)) in masters.iter().enumerate() {
        for (i, g) in glyphs.iter().enumerate() {
            where_.entry(g.name.clone()).or_default().push((m, i));
        }
    }
    let mut kept = 0;
    for places in where_.values() {
        if places.len() < 2 {
            continue;
        }
        let n = fills(masters, &places[0]).len();
        if places.iter().any(|p| fills(masters, p).len() != n) {
            continue;
        }
        for c in 0..n {
            let knots = fills(masters, &places[0])[c].knots.len();
            if places.iter().any(|p| fills(masters, p)[c].knots.len() != knots) {
                continue;
            }
            let curved: Vec<bool> = (0..knots)
                .map(|k| places.iter().any(|p| crate::ufo::segment_is_curved(&fills(masters, p)[c], k)))
                .collect();
            for &(m, i) in places {
                let data = &mut masters[m].1[i].data;
                let path = &data.fills[c];
                let changed = (0..knots).filter(|&k| curved[k] && !crate::ufo::segment_is_curved(path, k)).count();
                if changed > 0 {
                    data.contours[c] = crate::ufo::contour_with(path, |k| curved[k]);
                    kept += changed;
                }
            }
        }
    }
    kept
}

fn fills<'a>(masters: &'a [(String, Vec<GlyphOut>)], &(m, i): &(usize, usize)) -> &'a [crate::figure::Path] {
    &masters[m].1[i].data.fills
}

/// Point structure of one glyph: per contour, the point types.
fn structure(g: &GlyphOut) -> Vec<Vec<char>> {
    g.data
        .contours
        .iter()
        .map(|c| {
            c.points
                .iter()
                .map(|p| match p.typ {
                    PointType::Move => 'm',
                    PointType::Line => 'l',
                    PointType::OffCurve => 'o',
                    PointType::Curve => 'c',
                    PointType::QCurve => 'q',
                })
                .collect()
        })
        .collect()
}

fn anchor_names(g: &GlyphOut) -> BTreeSet<String> {
    g.data.anchors.iter().filter_map(|a| a.name.as_ref().map(|n| n.to_string())).collect()
}

/// Every master against the default: same glyphs, and per glyph the same
/// contours, point counts, point types and anchor names. One message per
/// glyph and master, sorted by glyph name.
pub fn compatibility(masters: &[(String, Vec<GlyphOut>)], default: usize) -> Vec<String> {
    let index = |glyphs: &[GlyphOut]| -> BTreeMap<String, usize> {
        glyphs.iter().enumerate().map(|(i, g)| (g.name.clone(), i)).collect()
    };
    let (dname, dglyphs) = &masters[default];
    let dindex = index(dglyphs);
    let mut out: BTreeMap<(String, usize), String> = BTreeMap::new();
    for (m, (mname, mglyphs)) in masters.iter().enumerate() {
        if m == default {
            continue;
        }
        let mindex = index(mglyphs);
        for (name, &di) in &dindex {
            let Some(&mi) = mindex.get(name) else {
                out.insert((name.clone(), m), format!("{name}: missing in {mname}"));
                continue;
            };
            if let Some(why) = difference(&dglyphs[di], &mglyphs[mi], dname, mname) {
                out.insert((name.clone(), m), format!("{name}: {why}"));
            }
        }
        for name in mindex.keys().filter(|n| !dindex.contains_key(*n)) {
            out.insert((name.clone(), m), format!("{name}: only in {mname}, not in the default {dname}"));
        }
    }
    out.into_values().collect()
}

/// The first structural difference, worded for the user.
fn difference(d: &GlyphOut, m: &GlyphOut, dname: &str, mname: &str) -> Option<String> {
    let (ds, ms) = (structure(d), structure(m));
    if ds.len() != ms.len() {
        return Some(format!("{} contours in {dname}, {} in {mname}", ds.len(), ms.len()));
    }
    for (i, (dc, mc)) in ds.iter().zip(&ms).enumerate() {
        if dc.len() != mc.len() {
            return Some(format!("contour {}: {} points in {dname}, {} in {mname}", i + 1, dc.len(), mc.len()));
        }
        if let Some(j) = dc.iter().zip(mc).position(|(a, b)| a != b) {
            let t = |c: char| match c {
                'm' => "move",
                'l' => "line",
                'o' => "off-curve",
                'c' => "curve",
                _ => "qcurve",
            };
            return Some(format!(
                "contour {}, point {}: {} in {dname}, {} in {mname}",
                i + 1,
                j + 1,
                t(dc[j]),
                t(mc[j])
            ));
        }
    }
    let (da, ma) = (anchor_names(d), anchor_names(m));
    if da != ma {
        let only = |a: &BTreeSet<String>, b: &BTreeSet<String>| a.difference(b).cloned().collect::<Vec<_>>().join(", ");
        let (od, om) = (only(&da, &ma), only(&ma, &da));
        let mut parts = Vec::new();
        if !od.is_empty() {
            parts.push(format!("anchors only in {dname}: {od}"));
        }
        if !om.is_empty() {
            parts.push(format!("anchors only in {mname}: {om}"));
        }
        return Some(parts.join("; "));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ufo::GlyphData;
    use norad::{Anchor, Contour, ContourPoint, Name};

    fn glyph(name: &str, contours: &[&str], anchors: &[&str]) -> GlyphOut {
        let pt = |c: char| {
            let typ = match c {
                'l' => PointType::Line,
                'o' => PointType::OffCurve,
                _ => PointType::Curve,
            };
            ContourPoint::new(0.0, 0.0, typ, false, None, None)
        };
        GlyphOut {
            name: name.into(),
            codepoints: vec![],
            file: PathBuf::from(format!("{name}.mp")),
            data: GlyphData {
                width: 500.0,
                contours: contours.iter().map(|c| Contour::new(c.chars().map(pt).collect(), None)).collect(),
                fills: vec![],
                anchors: anchors.iter().map(|a| Anchor::new(0.0, 0.0, Some(Name::new(a).unwrap()), None, None)).collect(),
                strokes: vec![],
                warnings: vec![],
            },
        }
    }

    #[test]
    fn reports_each_kind_of_difference() {
        let reg = vec![
            glyph("a", &["lllooc"], &["top"]),
            glyph("b", &["llll"], &[]),
            glyph("c", &["llll", "llll"], &[]),
            glyph("d", &["looc"], &[]),
            glyph("e", &["llll"], &["top"]),
            glyph("same", &["looc"], &["top"]),
        ];
        let bold = vec![
            glyph("a", &["lllooc"], &["top"]),
            glyph("c", &["llll"], &[]),
            glyph("d", &["lool"], &[]),
            glyph("e", &["llll"], &["bottom"]),
            glyph("same", &["looc"], &["top"]),
            glyph("x", &[], &[]),
        ];
        let p = compatibility(&[("Regular".into(), reg), ("Bold".into(), bold)], 0);
        assert_eq!(
            p,
            [
                "b: missing in Bold",
                "c: 2 contours in Regular, 1 in Bold",
                "d: contour 1, point 4: curve in Regular, line in Bold",
                "e: anchors only in Regular: top; anchors only in Bold: bottom",
                "x: only in Bold, not in the default Regular",
            ]
        );
    }

    #[test]
    fn default_source_is_at_axis_defaults() {
        let doc = DesignSpaceDocument::load_from_reader(
            r#"<designspace format="5"><axes>
                <axis tag="wght" name="weight" minimum="100" maximum="900" default="400"/>
              </axes><sources>
                <source filename="Thin.ufo" name="Thin"><location><dimension name="weight" xvalue="100"/></location></source>
                <source filename="Reg.ufo" name="Regular"><location><dimension name="weight" xvalue="400"/></location></source>
              </sources></designspace>"#
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(default_source(&doc.axes, &doc.sources), 1);
    }

    /// A triangle; `bulge` moves the controls of the bottom edge (segment 0)
    /// off the chord. Controls of the straight edges are at the thirds.
    fn triangle(name: &str, bulge: f64) -> GlyphOut {
        use crate::figure::{Knot, Path};
        let pts = [(0.0, 0.0), (300.0, 0.0), (150.0, 300.0)];
        let knots = (0..3)
            .map(|i| {
                let (p, prev, next) = (pts[i], pts[(i + 2) % 3], pts[(i + 1) % 3]);
                let third = |a: (f64, f64), b: (f64, f64)| (a.0 + (b.0 - a.0) / 3.0, a.1 + (b.1 - a.1) / 3.0);
                let (mut left, mut right) = (third(p, prev), third(p, next));
                if i == 0 { right.1 -= bulge; }
                if i == 1 { left.1 -= bulge; }
                Knot { x: p.0, y: p.1, left, right }
            })
            .collect();
        let path = Path { knots, closed: true };
        let mut g = glyph(name, &[], &[]);
        g.data.contours = vec![crate::ufo::contour(&path)];
        g.data.fills = vec![path];
        g
    }

    #[test]
    fn straight_in_one_master_curved_in_another_stays_a_curve() {
        let mut masters = vec![
            ("Regular".to_string(), vec![triangle("t", 40.0)]),
            ("Thin".to_string(), vec![triangle("t", 0.0)]),
        ];
        let types = |m: &[(String, Vec<GlyphOut>)], i: usize| structure(&m[i].1[0]);
        assert_ne!(types(&masters, 0), types(&masters, 1), "test setup: Thin has a line");
        assert_eq!(harmonize(&mut masters), 1);
        assert_eq!(types(&masters, 0), types(&masters, 1));
        assert_eq!(types(&masters, 1), vec!["oocll".chars().collect::<Vec<_>>()]);
        assert!(compatibility(&masters, 0).is_empty());
        // Thin's kept curve uses its own (straight) controls: same shape.
        let c = &masters[1].1[0].data.contours[0];
        assert!(c.points[..3].iter().all(|p| p.y == 0.0));
    }
}
