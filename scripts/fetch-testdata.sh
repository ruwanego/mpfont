#!/usr/bin/env bash
# Fetch reference test data from TeX Live SVN into test/ref/.
#
# Usage: scripts/fetch-testdata.sh [REVISION]   (default: HEAD)
#
# The data is committed to the repo so tests and CI need no svn; rerun this
# script to update it. test/ref/REVISION records what was fetched.
# Requires: svn.
set -euo pipefail

BASE="${TL_SVN_BASE:-svn://tug.org/texlive/trunk}"
REV="${1:-HEAD}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/test/ref"

REV="$(svn info --show-item revision -r "$REV" "$BASE" | tr -d '[:space:]')"

fetch() { # fetch <svn path> <dest dir> <file>...
  local path="$1" dir="$2"; shift 2
  mkdir -p "$DEST/$dir"
  for f in "$@"; do
    svn export -q --force -r "$REV" "$BASE/$path/$f" "$DEST/$dir/$f"
  done
}

# T1: MetaPost trap test (Build/source/texk/web2c/mplibdir/mptraptest.test)
fetch Build/source/texk/web2c/triptrap trap \
  mtrap.mp mtrap.log mtrap.0 mtrap.1 writeo writeo.2 \
  trap.mp trap.mpx trapf.pl mptrap1.in mptrapin.log \
  mptrap.diffs mptrap.readme

# trapf.tfm is not fetched: it is built once from trapf.pl with
# `pltotf trapf.pl trapf.tfm` (any TeX distribution) and committed, so tests
# need no TeX tools. Rebuild it if trapf.pl changes.

cat > "$DEST/REVISION" <<EOF
source: $BASE
revision: $REV
EOF
echo "$REV"
