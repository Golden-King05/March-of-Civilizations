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

# The admin-1 layer is only needed to regenerate the province map, so it is
# fetched beside the repository rather than committed to it.
ADMIN1_DESTINATION="$REPO_ROOT/ne_10m_admin_1_states_provinces.geojson"
ADMIN1_URL="https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_admin_1_states_provinces.geojson"

# The populated-places layer is only needed to regenerate the population table,
# and is fetched beside the repository for the same reason.
PLACES_DESTINATION="$REPO_ROOT/ne_10m_populated_places.geojson"
PLACES_URL="https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_populated_places.geojson"

# The four water layers the water generator reads, fetched beside the repository
# for the same reason again. Four rather than one because Natural Earth files
# water by kind, and this game needs all four kinds:
#
#   lakes            the lake polygons — Superior through the Sea of Galilee.
#   rivers           river centrelines worldwide, 1,083 of them named.
#   rivers_na        a denser North America supplement. The global layer stops
#                    well short of rivers like the Maumee, which are far too
#                    small for a world map but matter a great deal to whoever
#                    is playing the Great Lakes.
#   marine           named seas and gulfs. This is also the only layer with the
#                    Caspian in it: Natural Earth classes the Caspian as a sea
#                    rather than a lake, so it is absent from the lakes layer
#                    that every other large lake lives in.
WATER_URLS=(
    "$REPO_ROOT/ne_10m_lakes.geojson|https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_lakes.geojson"
    "$REPO_ROOT/ne_10m_rivers_lake_centerlines.geojson|https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_rivers_lake_centerlines.geojson"
    "$REPO_ROOT/ne_10m_rivers_north_america.geojson|https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_rivers_north_america.geojson"
    "$REPO_ROOT/ne_10m_geography_marine_polys.geojson|https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_geography_marine_polys.geojson"
)

# The Köppen-Geiger climate classification, used by the resource generator to
# decide what will grow where and how much of a province is worth farming.
# 92,416 points on a half-degree grid, which is coarse for a coastline and
# ample for a question as blunt as "is this desert".
CLIMATE_DESTINATION="$REPO_ROOT/Koeppen-Geiger-ASCII.txt"
CLIMATE_URL="http://koeppen-geiger.vu-wien.ac.at/data/Koeppen-Geiger-ASCII.zip"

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

case "${1:-}" in
    --with-admin1)
        echo "Downloading Natural Earth 1:10m admin-1 states and provinces..."
        curl --fail --location --silent --show-error --output "$ADMIN1_DESTINATION" "$ADMIN1_URL"
        echo "Wrote $ADMIN1_DESTINATION."
        echo
        echo "Regenerate the province map with:"
        echo "  cargo run --release --bin generate-map -- \\"
        echo "      --admin1 $ADMIN1_DESTINATION \\"
        echo "      --admin0 $DESTINATION --out $REPO_ROOT/assets/map"
        ;;
    --with-places)
        echo "Downloading Natural Earth 1:10m populated places..."
        curl --fail --location --silent --show-error --output "$PLACES_DESTINATION" "$PLACES_URL"
        echo "Wrote $PLACES_DESTINATION."
        echo
        echo "Regenerate the population table with:"
        echo "  cargo run --release --bin generate-population -- \\"
        echo "      --places $PLACES_DESTINATION \\"
        echo "      --admin0 $DESTINATION --map $REPO_ROOT/assets/map"
        ;;
    --with-water)
        for entry in "${WATER_URLS[@]}"; do
            destination="${entry%%|*}"
            url="${entry#*|}"
            echo "Downloading $(basename "$destination")..."
            curl --fail --location --silent --show-error --output "$destination" "$url"
            echo "Wrote $destination ($(wc -c < "$destination") bytes)."
        done
        echo
        echo "Regenerate the water layer with:"
        echo "  cargo run --release --bin generate-water -- \\"
        echo "      --lakes $REPO_ROOT/ne_10m_lakes.geojson \\"
        echo "      --rivers $REPO_ROOT/ne_10m_rivers_lake_centerlines.geojson \\"
        echo "      --rivers-na $REPO_ROOT/ne_10m_rivers_north_america.geojson \\"
        echo "      --marine $REPO_ROOT/ne_10m_geography_marine_polys.geojson \\"
        echo "      --map $REPO_ROOT/assets/map"
        ;;
    --with-climate)
        echo "Downloading the Köppen-Geiger climate classification..."
        temporary_zip="$(mktemp)"
        curl --fail --location --silent --show-error --output "$temporary_zip" "$CLIMATE_URL"
        # The archive holds one ASCII table; unzip it beside the repository.
        unzip -o -q -j "$temporary_zip" "*.txt" -d "$REPO_ROOT"
        rm -f "$temporary_zip"
        echo "Wrote $CLIMATE_DESTINATION."
        ;;
    "")
        echo "Pass --with-admin1 for the data the province generator needs,"
        echo "--with-places for the data the population generator needs,"
        echo "--with-water for the data the water generator needs,"
        echo "or --with-climate for the data the resource generator needs."
        ;;
    *)
        echo "Unrecognised option ${1}." >&2
        exit 1
        ;;
esac

echo "Natural Earth data is public domain: https://www.naturalearthdata.com/"
