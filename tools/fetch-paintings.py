#!/usr/bin/env python3
"""Fetches public-domain paintings for the title screen, fast.

Two sources, both of which work without being rate-limited into the ground (the thing that does *not* work is
`commons.wikimedia.org/wiki/Special:FilePath/...?width=...` or the Commons search API: those thumbnail and search
endpoints answer HTTP 429 after a handful of calls, and a 429 comes back as an HTML page that looks like a file).

  wiki   Takes the name of a Wikipedia article about a painting, asks the Wikipedia REST summary for the article's
         lead image, then downloads the 1920 px copy straight from upload.wikimedia.org (a standard, cached size:
         fractions of a second). A few seconds between articles is polite and enough.
  met    Takes a title and an artist, searches the Metropolitan Museum's Open Access API (v1.1 search; the old v1
         search was retired) for a public-domain object with an image, and downloads its full image.

Usage (run from anywhere; files are written to the output folder as <slot>.jpg):

  tools/fetch-paintings.py wiki OUT_DIR  slot=Article_Title[,Fallback_Title] ...
  tools/fetch-paintings.py met  OUT_DIR  slot="Title|Artist surname" ...

Then look at every picture (a lead image is sometimes a portrait of the painter, a detail, or has a black or paper
border), crop what needs it, scale to 1920 px wide, and add a line to assets/paintings/paintings.tsv:

  convert in.jpg -gravity center -crop 95%x95%+0+0 +repage -resize '1920x>' -strip -interlace Plane -quality 82 out.jpg

See CLAUDE.md ("Adding paintings") for the rest of the checklist.
"""
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

UA = "MarchOfCivilizationsGame/0.1 (open-source strategy game; title-screen backgrounds)"


RATE_LIMITED = b"rate limited"


def fetch(url, tries=3):
    """The body, None if there is no such thing (404), or RATE_LIMITED if the server kept saying 429."""
    limited = False
    for _ in range(tries):
        try:
            return urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": UA}), timeout=120).read()
        except urllib.error.HTTPError as error:
            if error.code == 404:
                return None
            limited = error.code == 429
            time.sleep(20 if limited else 5)
        except Exception:
            time.sleep(5)
    return RATE_LIMITED if limited else None


def wiki(out, slots):
    for slot, titles in slots:
        path = os.path.join(out, slot + ".jpg")
        if os.path.exists(path):
            continue
        for title in titles:
            raw = fetch("https://en.wikipedia.org/api/rest_v1/page/summary/" + urllib.parse.quote(title))
            for _ in range(4):
                if raw != RATE_LIMITED:
                    break
                print(slot, title, "rate limited, waiting a minute")
                time.sleep(60)
                raw = fetch("https://en.wikipedia.org/api/rest_v1/page/summary/" + urllib.parse.quote(title))
            time.sleep(4)
            if not raw or raw == RATE_LIMITED:
                print(slot, title, "no such article")
                continue
            summary = json.loads(raw)
            source = (summary.get("originalimage") or {}).get("source", "")
            found = re.search(r"/commons/(?:thumb/)?([0-9a-f]/[0-9a-f]{2})/([^/]+?\.(?:jpg|jpeg|JPG|JPEG))", source)
            if not found:
                print(slot, title, "lead image is not a jpg on Commons:", summary.get("title"))
                continue
            folder, name = found.groups()
            image = fetch(f"https://upload.wikimedia.org/wikipedia/commons/thumb/{folder}/{name}/1920px-{name}")
            if not image or image[:2] != b"\xff\xd8":
                # Small originals have no 1920 px copy: take the original.
                image = fetch(f"https://upload.wikimedia.org/wikipedia/commons/{folder}/{name}")
            if image and image[:2] == b"\xff\xd8":
                open(path, "wb").write(image)
                print(slot, "OK", summary.get("title"), "|", urllib.parse.unquote(name), len(image))
                break
            print(slot, title, "download failed")
        else:
            print(slot, "MISSING")


def met(out, slots):
    base = "https://collectionapi.metmuseum.org/public/collection"
    for slot, (title, artist) in slots:
        path = os.path.join(out, slot + ".jpg")
        if os.path.exists(path):
            continue
        query = urllib.parse.quote(f"{title} {artist}")
        found = json.loads(fetch(f"{base}/v1.1/search?hasImages=true&isPublicDomain=true&limit=15&q={query}") or "{}")
        for object_id in (found.get("objectIDs") or [])[:15]:
            item = json.loads(fetch(f"{base}/v1/objects/{object_id}") or "{}")
            time.sleep(0.3)
            if not item.get("primaryImage"):
                continue
            shown = (item.get("artistDisplayName", "") + " " + item.get("title", "")).lower()
            if artist.lower().split()[0] in shown and title.lower().split()[0] in item["title"].lower():
                image = fetch(item["primaryImage"])
                if image:
                    open(path, "wb").write(image)
                    print(slot, "OK", item["title"], "|", item["artistDisplayName"], "|", item["objectDate"], "|", item["objectURL"])
                    break
        else:
            print(slot, "NOT FOUND (list titles with the search API and pick the object id by hand)")


def main(argv):
    if len(argv) < 4 or argv[1] not in ("wiki", "met"):
        print(__doc__)
        return 1
    mode, out = argv[1], argv[2]
    os.makedirs(out, exist_ok=True)
    if mode == "wiki":
        wiki(out, [(arg.split("=", 1)[0], arg.split("=", 1)[1].split(",")) for arg in argv[3:]])
    else:
        met(out, [(arg.split("=", 1)[0], tuple(arg.split("=", 1)[1].split("|", 1))) for arg in argv[3:]])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
