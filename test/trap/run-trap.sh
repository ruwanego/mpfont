#!/usr/bin/env bash
# T1: MetaPost trap test, following TeX Live's mplibdir/mptraptest.test.
#
# Usage: test/trap/run-trap.sh <workdir> <command> [args...]
#   e.g. test/trap/run-trap.sh /tmp/trap-mpfont build/dist/mpfont run
#        test/trap/run-trap.sh /tmp/trap-ref mpost          (reference mpost)
#
# Runs both trap stages in <workdir> and writes the diffs against the
# expected files (test/ref/trap) to <workdir>/*.diff. Like TeX Live's test it
# does not decide pass/fail by itself; the diffs are judged separately.
set -u
WORK="$1"
shift
MP=("$@")
case "${MP[0]}" in /*) ;; */*) MP[0]="$(cd "$(dirname "${MP[0]}")" && pwd)/$(basename "${MP[0]}")" ;; esac
REF="$(cd "$(dirname "$0")/../ref/trap" && pwd)"
# triptrap/texmf.cnf asks for error_line=64, half_error_line=32,
# max_print_line=72, but mplib clamps them to at least 79/50/79 (the expected
# logs use 79), so no line-width options are needed. EXTRA_ARGS (split on
# spaces) adds options, e.g. EXTRA_ARGS="--max-print-line 100" to match a
# reference mpost configured that way.
read -r -a TRAPCNF <<<"${EXTRA_ARGS:-}"

rm -rf "$WORK"
mkdir -p "$WORK"
cd "$WORK"

cp "$REF/trapf.tfm" "$REF/mtrap.mp" "$REF/trap.mp" .
cp "$REF/trap.mpx" .
touch trap.mpx # must be newer than trap.mp, else MetaPost regenerates it

# Stage 1: mtrap
"${MP[@]}" "${TRAPCNF[@]}" --ini mtrap </dev/null >mtrap.fot 2>&1
echo "mtrap exit=$?" >status.txt
for f in mtrap.log mtrap.0 mtrap.1 writeo writeo.2; do
  if [ -e "$f" ]; then
    diff --strip-trailing-cr "$REF/$f" "$f" >"$f.diff"
  else
    echo "MISSING $f" >"$f.diff"
  fi
done

# Stage 2: trap with terminal input mptrap1.in
"${MP[@]}" "${TRAPCNF[@]}" --ini --jobname=trap <"$REF/mptrap1.in" >mptrapin.fot 2>&1
echo "trap exit=$?" >>status.txt
if [ -e trap.log ]; then
  mv trap.log mptrapin.log
  diff --strip-trailing-cr "$REF/mptrapin.log" mptrapin.log >mptrapin.log.diff
else
  echo "MISSING trap.log" >mptrapin.log.diff
fi

cat status.txt
for d in *.diff; do
  printf '%-22s %5d diff lines\n' "$d" "$(wc -l <"$d")"
done
