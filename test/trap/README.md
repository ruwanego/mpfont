# T1: MetaPost trap test

Procedure from TeX Live `mplibdir/mptraptest.test`; inputs and expected
files in `test/ref/trap/` (revision in `test/ref/REVISION`).

```sh
cargo xtask trap                        # build/dist/mpfont[.exe] vs test/trap/accepted
cargo xtask trap --against expected     # show the diff vs TeX Live's 2009 files

# against another MetaPost (MiKTeX/TeX Live mpost uses line width 100):
cargo xtask trap --mpost path/to/mpost --out build/trap-mpost --against accepted
cargo xtask trap --against build/trap-mpost -- --max-print-line 100
```

Needs only cargo (no bash, no TeX tools). `trapf.tfm` is committed (built
once with `pltotf`).

## Baselines

- `test/ref/trap/` = TeX Live's expected files, written by MetaPost 1.203
  (2009). TeX Live's own test only prints the diff against them and never
  fails. `cargo xtask trap --against expected` shows that diff after
  removing the allowed differences (dates, banner, memory statistics).
  Remaining differences come from MetaPost changes since 1.203, for example
  the "safety range" message and rounding such as 0.5 → 0.49998.
- `test/trap/accepted/` = mpfont's output, used as the regression baseline.
  It was checked against MiKTeX `mpost` 2.11 run with `--max-print-line 100`
  (MiKTeX's line width). The only differences left were:
  - `%%Creator: MetaPost 2.11` vs `3.00`
  - mpost opens `psfonts.map` and mpfont does not (it ships no map file), so
    mpfont prints a warning there.
- Linux and Windows builds produce byte-identical trap output.
