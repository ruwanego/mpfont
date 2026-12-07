# mpfont

A standalone MetaPost compiler for type design. It runs MetaPost glyph programs
on an embedded copy of mplib and writes UFO 3 fonts directly, so no TeX
installation, SVG round-trip or conversion scripts are needed. You then build
OTF/TTF or variable fonts from the UFOs with
[fontmake](https://github.com/googlefonts/fontmake).

Status: **in development**. Working: `mpfont run` (like `mpost`) and
`mpfont build` (one UFO), `mpfont preview` (with `--watch`). Not yet:
masters/designspace, features pass-through.

## Usage

```sh
mpfont run glyph.mp                        # like mpost: EPS/SVG, log, TFM
mpfont build glyphs/ -o MyFont.ufo --family "My Font"
mpfont preview glyphs/ --watch             # live page on http://127.0.0.1:8090/
fontmake -u MyFont.ufo -o otf              # then compile with fontmake
```

### How `mpfont build` maps MetaPost to UFO

Each `.mp` file (or each `.mp` file in a directory) runs in its own MetaPost
instance with `plain` preloaded. Each `beginfig … endfig` becomes one glyph.

| UFO | From |
|---|---|
| glyph name | `special "glyph:NAME"`; else the file name, if the file has one figure; else `uniXXXX` from the charcode |
| Unicode | `special "unicode:0D15[,…]"` (hex); else from the name: one-character names (`a`, `ക`), `uniXXXX`, `uXXXXX`. Names with a `.suffix` (alternates) get none |
| contours | every `fill` path, cubic Béziers as they are. A segment whose control points lie on its chord (`--`, scaled squares) becomes a line |
| anchors | `label("name", z)`: the label text is the anchor name, placed where MetaPost's SVG output puts the text, as in Nupuram's `def anchor = label enddef` |
| advance width | `charwd`. If it is 0, the picture's bounds (`setbounds`) are the glyph box, as in MetaPost's SVG output: the outline moves so the bounds start at x = 0, and the width is the bounds' width |
| position | `--shift DX,DY` moves every glyph after conversion, e.g. `--shift 0,-200` when the sources draw the baseline at y = 200 |
| fontinfo | `--family`, `--style`, `--upm` |

`-s NAME=VALUE` sets MetaPost internals after the job starts, as mpost
does, so `-s 'jobname="config/Bold.mp"'` works for sources that pick a
master by `jobname`.

`draw` strokes are previews and are left out. `filldraw` pens, clips and open
fill paths give warnings. MetaPost errors print the transcript and make the
exit status 1. The UFO is still written, as mpost writes its output.

An existing output directory is replaced only if it is a UFO and holds none
of the inputs.

### `mpfont preview`

Runs the glyph files exactly as `build` does (same options) and shows the
glyphs as they would go into the UFO, in one self-contained HTML page:

- a text proof: type text, glyphs are picked by name (longest first, so
  conjuncts named by their characters work) and Unicode value. No OpenType
  shaping or kerning;
- a grid of all glyphs at one scale, with search (name, character,
  `U+0D15`, file) and filters (with/without Unicode, anchors, problems,
  changed in the last build);
- a detail view: outline, curve/line/off-curve points, handles, start
  points, anchors, `draw` strokes (dashed, not exported), guides, side
  bearings and bounds; scroll to zoom, drag to pan, ← → to step;
- MetaPost errors with their transcript, and warnings, linked to the glyph.

Options:

- `-o preview.html` writes the page once (the default).
- `--watch` rebuilds when a glyph file (or a `.mp` file in an `-I` directory)
  changes, is added or removed, and serves the page on `127.0.0.1` (`--port`,
  default 8090). The open page loads the new data in place and keeps the
  selection, search, zoom and scroll position.
- `--guide 500 --guide -200` adds horizontal guide lines (x-height, descender).

Example, [Nupuram](https://gitlab.com/smc/fonts/Nupuram) Regular master
(481 glyphs, about 8 s), from its `sources` directory:

```sh
mpfont preview --watch -I . -s 'jobname="config/Regular.mp"' --shift 0,-200   --guide 533.33 --guide 600 --guide 800 --guide -200 glyphs
```

## Planned features (v1)

- One static `mpfont.exe` for Windows (cross-compiled with mingw-w64), plus a
  native Linux build.
- `double` and `decimal` number systems. No PNG backend, no TeX labels.
- Bundled `plain.mp` and MetaType1 `plain_ex.mp` (`pen_stroke`, `fix_nib`).
- UFO 3 output: contours from `fill`, anchors, advance widths, Unicode values
  derived from glyph names.
- Multiple masters plus a `.designspace` file, with a compatibility check
  (same contours, points and anchors in every master).
- Pass-through for `features.fea`, `kerning.plist` and `groups.plist`.
- Preview page with `--watch` (done).

This approach follows Santhosh Thottingal, *Parametric type design in the era of
variable and color fonts* (2025, arXiv:2502.07386), and the
[Nupuram](https://gitlab.com/smc/fonts/Nupuram) typeface sources.

## Layout

```
src/            mpfont (Rust) + glue.c, the C API over mplib
vendor/mplib/   upstream MetaPost library sources (TeX Live SVN snapshot)
vendor/cweb/    CWEB, used at build time to tangle the .w sources
mp/             bundled MetaPost macro files and fonts
xtask/          project tasks (cargo xtask)
test/           samples, reference data (test/ref), trap test baseline
scripts/        upstream sync script (used by GitHub Actions)
```

## Development

Project tasks are Rust (`xtask/`), so they run the same on Linux and Windows:

```sh
cargo xtask dist        # Linux + Windows binaries into build/dist/
cargo xtask test        # `mpfont run` samples
cargo xtask trap        # T1: MetaPost trap test (test/trap/README.md)
cargo xtask manual      # T2: manual + tutorial figures (test/manual/README.md)
cargo xtask mf          # T3: METAFONT logo10 + cmr10 via mfplain (test/mf/README.md)
cargo xtask ufo         # `mpfont build` of test/build/glyphs vs a baseline
cargo xtask unit        # unit + library-mode tests (in WSL on Windows)
cargo xtask check-all   # all of the above; on Windows also the Linux build
                        # in WSL and a Linux-vs-Windows output compare
cargo xtask fetch-testdata [REV]   # refresh test/ref from TeX Live SVN
```

The Windows exe is cross-compiled with mingw-w64 in Linux/WSL
(`dist` on Windows runs in WSL, distribution `MPFONT_WSL_DISTRO`, default
Ubuntu-24.04).

## Upstream sync

`vendor/mplib/` mirrors TeX Live's `Build/source/texk/web2c/mplibdir`. The
revision is recorded in `vendor/mplib/UPSTREAM`.

- **Automatic:** the workflow `.github/workflows/sync-mplib.yml` runs every
  Monday. When upstream has changed, it opens a PR from the branch
  `sync/mplib-r<rev>`. You can also run it manually from the Actions tab,
  optionally with a fixed revision.
- **Local:** `scripts/sync-mplib.sh [REV]` (needs `svn`).

Do not edit `vendor/mplib/` by hand. See [THIRD_PARTY.md](THIRD_PARTY.md).

## License

mpfont's own code is under the MIT license. Third-party files keep their own
licenses; see [THIRD_PARTY.md](THIRD_PARTY.md).
