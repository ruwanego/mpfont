#!/usr/bin/env bash
# Sync vendor/mplib with TeX Live's upstream mplibdir (SVN).
#
# Usage: scripts/sync-mplib.sh [REVISION]
#   REVISION defaults to HEAD.
#
# Writes the exported tree to vendor/mplib/ (replacing its contents) and
# records URL + revision in vendor/mplib/UPSTREAM. Prints the synced revision
# on the last line of stdout. Requires: svn.
#
# Uses svn:// (plain TCP 3690) because the https endpoint
# (svn.tug.org:8369) only accepts post-quantum TLS key exchange that many
# svn builds cannot negotiate.
set -euo pipefail

URL="${MPLIB_SVN_URL:-svn://tug.org/texlive/trunk/Build/source/texk/web2c/mplibdir}"
REV="${1:-HEAD}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/vendor/mplib"

# Resolve the revision that last changed this directory.
LAST_CHANGED="$(svn info --show-item last-changed-revision -r "$REV" "$URL" | tr -d '[:space:]')"
if [ -z "$LAST_CHANGED" ]; then
  echo "error: could not resolve revision for $URL@$REV" >&2
  exit 1
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

svn export -q -r "$LAST_CHANGED" "$URL" "$TMP/mplib"

rm -rf "$DEST"
mkdir -p "$(dirname "$DEST")"
mv "$TMP/mplib" "$DEST"

cat > "$DEST/UPSTREAM" <<EOF
url: $URL
revision: $LAST_CHANGED
EOF

echo "$LAST_CHANGED"
