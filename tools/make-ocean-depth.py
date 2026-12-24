#!/usr/bin/env python3
"""Makes assets/map/ocean_depth.jpg, the depth of the sea that the map is shaded by.

The source is NOAA's ETOPO 2022 global relief, 60 arc-second surface grid (public domain), about 470 MB:
https://www.ngdc.noaa.gov/mgg/global/relief/ETOPO2022/data/60s/60s_surface_elev_gtif/ETOPO_2022_v1_60s_N90W180_surface.tif

Needs Pillow and numpy. Usage: python3 -I tools/make-ocean-depth.py <etopo.tif> assets/map/ocean_depth.jpg
"""
import sys

import numpy as np
from PIL import Image

Image.MAX_IMAGE_PIXELS = None
source, out = sys.argv[1], sys.argv[2]
heights = np.asarray(Image.open(source), dtype=np.float32)
# Depth below sea level, land at nought, brought down to the size of the other map pictures.
depth = np.clip(-heights, 0, None)
small = np.asarray(Image.fromarray(depth, mode="F").resize((8192, 4096), Image.BOX))
# A square root keeps the shallows apart; 8000 m and deeper is full.
grey = np.sqrt(np.clip(small / 8000.0, 0, 1))
Image.fromarray(np.round(grey * 255).astype(np.uint8), mode="L").save(out, quality=85, optimize=True)
