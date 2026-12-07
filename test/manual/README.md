# T2: MetaPost manual and tutorial figures

Sources: `test/ref/manual` (mpman, mpboxes, mpgraph, …), `test/ref/tutorial`
(mpintro), and the macro packages they input (`test/ref/base`: boxes, graph,
…). All public domain, TeX Live revision in `test/ref/REVISION`.

```sh
cargo xtask manual             # vs test/manual/accepted.txt
cargo xtask manual --update    # rewrite the baseline (review the diff!)

# against another MetaPost (MiKTeX/TeX Live mpost uses line width 100):
cargo xtask manual --mpost path/to/mpost --out build/manual-mpost --against accepted
cargo xtask manual --against build/manual-mpost -- --max-print-line 100
```

The runner records, per figure file, the exit code, the number of `!` errors
and a hash of every output file. `%%Creator`, `%%CreationDate` and "Created
by MetaPost" lines are left out of the hash.

## TeX labels

mpfont has no TeX. Like mpost, it uses an existing `NAME.mpx` when the file
is newer than `NAME.mp`. The runner writes such a stub for every file with
`btex` blocks: one empty picture per block. mpfont and a reference mpost read
the same stub, so the rest of every figure can be compared exactly.

## Result against MiKTeX mpost 2.11 (2026-12-07)

78 of 82 output files are identical. The other 4 use fonts from a TeX
distribution that mpfont does not ship (it embeds only `cmr10.tfm`):

| Output | Font | Note |
|---|---|---|
| `mpman-20.mps` | `ptmr8r` (Times) | `"testing" infont "ptmr8r"` |
| `mpman-56.mps` | `ec-lmr10` (Latin Modern) | `glyph … of` also needs the Type 1 font file |
| `mpgraph-8.mps` | `cmr7` | `defaultfont := "cmr7"` |
| `data.mps` | `bchr8r` (Charter) | |

The higher error counts in `mpman`, `mpgraph` and `data` are the same
missing fonts ("TFM file not found"). Both programs report the other errors
in `mpgraph` and `data` (e.g. "Transform components aren't all known").
