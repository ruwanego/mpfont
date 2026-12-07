# T1: MetaPost trap test

Procedure from TeX Live `mplibdir/mptraptest.test`; inputs and expected
files in `test/ref/trap/` (revision in `test/ref/REVISION`).

```sh
test/trap/run-trap.sh /tmp/trap build/dist/mpfont run   # run both stages
test/trap/judge-trap.sh /tmp/trap test/trap/accepted     # exit 0 = pass
```

Needs only bash and diff. `trapf.tfm` is committed (built once with `pltotf`).

## Baselines

- `test/ref/trap/` = TeX Live's expected files, written by MetaPost 1.203
  (2009). TeX Live's own test only prints the diff against them and never
  fails. `judge-trap.sh <dir>` with no second argument shows that diff after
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
