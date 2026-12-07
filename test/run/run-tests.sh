#!/usr/bin/env bash
# Integration tests for `mpfont run`. Usage: run-tests.sh <path-to-mpfont> <outdir>
# Writes outputs to <outdir> so Linux and Windows results can be compared.
set -u
MPF="$1"; OUT="$2"
export SOURCE_DATE_EPOCH=1700000000
cd "$(dirname "$0")"
rm -rf "$OUT"; mkdir -p "$OUT"
fail=0
check() { if [ -e "$1" ]; then echo "ok   $1"; cp "$1" "$OUT/"; else echo "FAIL $1 missing"; fail=1; fi; }
"$MPF" run square >/dev/null;                                   echo "rc=$? square";  check square-1.svg
"$MPF" run sets >/dev/null;                                     echo "rc=$? sets";    check sets.2
"$MPF" run -s 'outputformat="svg"' -s 'outputtemplate="%j-%c.svg"' sets >/dev/null; echo "rc=$? sets -s"; check sets-2.svg
"$MPF" run -I inc uses-include >/dev/null;                      echo "rc=$? include"; check uses-include-3.svg
"$MPF" run uses-include >/dev/null 2>&1 </dev/null;             echo "rc=$? include without -I (expect !=0)"
rm -f square-1.svg sets.2 sets-2.svg uses-include-3.svg ./*.log
exit $fail
