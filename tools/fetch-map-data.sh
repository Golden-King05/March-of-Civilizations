#!/usr/bin/env bash
#
# Refreshes the base world map from Natural Earth.
#
# Natural Earth is public domain, so the data is committed to the repository and
# this script only needs running to pick up an upstream revision. It downloads
# to a temporary file and only replaces the asset once the download has been
# checked, so an interrupted run cannot leave a truncated map behind.

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DESTINATION="$REPO_ROOT/assets/map/ne_10m_admin_0_countries.geojson"
SOURCE_URL="https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_admin_0_countries.geojson"

# Anything much smaller than this is a truncated download or an error page.
MINIMUM_BYTES=$((5 * 1024 * 1024))

temporary="$(mktemp)"
trap 'rm -f "$temporary"' EXIT

echo "Downloading Natural Earth 1:10m admin-0 countries…"
curl --fail --location --silent --show-error --output "$temporary" "$SOURCE_URL"

size=$(wc -c < "$temporary")
if [ "$size" -lt "$MINIMUM_BYTES" ]; then
    echo "Download is only $size bytes, which is too small to be the map." >&2
    exit 1
fi

# Confirm it parses as a GeoJSON feature collection before trusting it.
if command -v python3 >/dev/null 2>&1; then
    python3 - "$temporary" <<'PYTHON'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as handle:
    document = json.load(handle)

if document.get("type") != "FeatureCollection":
    sys.exit("downloaded file is not a GeoJSON FeatureCollection")

features = document.get("features", [])
if len(features) < 200:
    sys.exit(f"expected at least 200 countries, found {len(features)}")

print(f"Validated {len(features)} features.")
PYTHON
else
    echo "python3 not found; skipping content validation."
fi

mkdir -p "$(dirname "$DESTINATION")"
mv "$temporary" "$DESTINATION"
trap - EXIT

echo "Wrote $DESTINATION ($size bytes)."
echo "Natural Earth data is public domain: https://www.naturalearthdata.com/"
