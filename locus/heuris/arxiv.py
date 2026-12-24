"""arXiv's search API, for the evening brief and for answers (spec A, A-D3: papers outside his
library, "definitely"). Atom over HTTPS, no key; degrades to [] on any failure."""

from __future__ import annotations

import logging
import re
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET

log = logging.getLogger("locus.heuris.arxiv")
ARXIV = "https://export.arxiv.org/api/query"


def search(query: str | None, n: int = 4, *, fetch=None, raw: bool = False) -> list[dict]:
    """arXiv's Atom API, relevance order. `raw` passes a built query ("all:x AND cat:q-fin.*").
    Degrades to [] on any network or parse failure, and on no query."""
    if not query:
        return []
    url = ARXIV + "?" + urllib.parse.urlencode({"search_query": query if raw else f"all:{query}", "start": 0, "max_results": n,
                                                 "sortBy": "relevance"})
    try:
        if fetch is not None:
            body = fetch(url)
        else:
            req = urllib.request.Request(url, headers={"User-Agent": "locus-reading/1.0"})
            with urllib.request.urlopen(req, timeout=20) as r:
                body = r.read().decode("utf-8", "replace")
        root = ET.fromstring(body)
    except Exception as e:  # noqa: BLE001
        log.warning("arxiv search %r failed: %s", query, e)
        return []
    ns = {"a": "http://www.w3.org/2005/Atom"}
    out = []
    for e in root.findall("a:entry", ns):
        aid = (e.findtext("a:id", "", ns) or "").rsplit("/abs/", 1)[-1]
        out.append({"arxiv_id": re.sub(r"v\d+$", "", aid), "title": " ".join((e.findtext("a:title", "", ns) or "").split()),
                    "authors": ", ".join(a.findtext("a:name", "", ns) for a in e.findall("a:author", ns)[:4]),
                    "summary": " ".join((e.findtext("a:summary", "", ns) or "").split()),
                    "published": (e.findtext("a:published", "", ns) or "")[:10],
                    "link": f"https://arxiv.org/abs/{re.sub(r'v[0-9]+$', '', aid)}"})
    return [p for p in out if p["arxiv_id"] and p["title"]]
