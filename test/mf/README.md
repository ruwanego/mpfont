# T3: METAFONT sources through mfplain.mp

`logo10` (the METAFONT logo font) and `cmr10` (Computer Modern Roman 10pt)
run unchanged from their METAFONT sources, with MetaPost's `mfplain.mp` as
the preload, as in METAFONT itself:

```sh
mpfont run --mem mfplain '\mode=localfont; input cmr10'
```

```sh
cargo xtask mf            # check (also part of check-all)
cargo xtask mf --update   # rewrite test/mf/accepted.txt (review the diff!)
```

Pass criteria:

1. Exit 0, no errors.
2. The TFM file MetaPost writes matches TeX Live's (`test/ref/mf/*.tfm`,
   made by METAFONT): same checksum and design size, and every byte after
   the header identical: character set, widths, heights, depths, italic
   corrections, lig/kern program, kerns and parameters.
3. Glyph output hashes equal `test/mf/accepted.txt` (regression baseline).

## Result (2026-12-07)

| Font | Glyphs | TFM |
|---|---|---|
| logo10 | 9 | byte-identical |
| cmr10 | 128 | identical after the header |

The `cmr10` header is 2 words instead of 18 because METAFONT's `plain.mf`
writes the coding scheme ("TeX text") and family ("CMR") into the header at
the end of the job, and MetaPost's `mfplain.mp` does not. Linux and Windows
TFMs are byte-identical.

The UFO checks (glyph set, advance widths compared with the TFM) come with
`mpfont build`.
