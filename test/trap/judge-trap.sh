#!/usr/bin/env bash
# Judge a trap run (see run-trap.sh): remove the differences mptrap.readme
# allows, then show what is left.
#
# Usage: test/trap/judge-trap.sh <workdir> [<other workdir>]
#   One workdir: compare against the expected files (test/ref/trap).
#   Two workdirs: compare the runs with each other (e.g. mpfont vs mpost).
#
# Allowed (mptrap.readme): 1. time/date lines and the banner;
# 2./3. memory/string usage and capacity statistics. Also normalized: the
# "./" kpathsea prints before file names, and CR line ends.
set -u
REF="$(cd "$(dirname "$0")/../ref/trap" && pwd)"
A="$1"
B="${2:-}"

normalize() {
  tr -d '\r' <"$1" | sed -E \
    -e '1s/^This is MetaPost.*/<banner>/' \
    -e 's/^(Memory|String) usage .*/<\1 usage>/' \
    -e '/^Here is how much of MetaPost.s memory you used:/,/^ *[0-9]+ symbolic tokens/d' \
    -e 's/%%CreationDate:.*/%%CreationDate: <date>/' \
    -e 's/[0-9]{4}\.[0-9]{2}\.[0-9]{2}:[0-9]{4}/<date>/g' \
    -e 's/\(\.\//(/g'
}

total=0
for f in mtrap.log mtrap.0 mtrap.1 writeo writeo.2 mptrapin.log; do
  left="$A/$f"
  if [ -n "$B" ]; then right="$B/$f"; label="$B"; else
    right="$REF/$f"; [ "$f" = mptrapin.log ] && right="$REF/mptrapin.log"; label=expected
  fi
  if [ ! -e "$left" ] || [ ! -e "$right" ]; then
    echo "== $f: MISSING"; total=$((total + 1)); continue
  fi
  d="$(diff <(normalize "$right") <(normalize "$left"))"
  n=$(printf '%s' "$d" | grep -c '^[<>]')
  echo "== $f: $n remaining changed lines vs $label"
  [ "$n" -gt 0 ] && printf '%s\n' "$d" | head -60
  total=$((total + n))
done
echo "TOTAL remaining changed lines: $total"
[ "$total" -eq 0 ]
