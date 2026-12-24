"""`locus reading tick`, hourly on the server (spec A): the shelf, the margins, the evening brief.

One run, in this order, each step degrading on its own so a failure in one never stops the rest:
  1. the shelf: Jump's list seeded once, then brought in line with `Reading/In-Progress` and
     `Reading/Finished` from rmapi's tree cache (no cloud call: capture's tick keeps it fresh);
  2. the margins: batches collected, new marks classified, questions answered (`margin.run`);
  3. the brief, once a day after BRIEF_AFTER_HOUR local time.
A flock keeps two runs (the timer and one by hand) from sending two briefs.
"""

from __future__ import annotations

import fcntl
import json
import logging
import sqlite3
from contextlib import contextmanager
from datetime import date, datetime
from pathlib import Path

from locus.heuris import margin as M
from locus.heuris import reading_brief as B
from locus.heuris import shelf as S

log = logging.getLogger("locus.heuris.reading")


def library() -> tuple[sqlite3.Connection, Path]:
    from locus.config import load
    from locus.db.connection import get_connection

    cfg = load()
    lib = get_connection(cfg.paths.db)
    lib.execute("PRAGMA busy_timeout=10000")
    return lib, cfg.paths.raw_store


def tablet_docs(cache: Path | None = None) -> list:
    from locus.capture.device import DEFAULT_TREE_CACHE, parse_tree

    p = (cache or DEFAULT_TREE_CACHE).expanduser()
    if not p.exists():
        return []
    return parse_tree(json.loads(p.read_text()))


@contextmanager
def _lock():
    from locus.config import load

    p = load().paths.db.parent / "state" / "reading.lock"
    p.parent.mkdir(parents=True, exist_ok=True)
    with open(p, "w") as f:
        try:
            fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise SystemExit("another `locus reading tick` is running") from None
        yield


def sync_shelf(conn: sqlite3.Connection, lib: sqlite3.Connection, raw: Path, docs=None) -> dict:
    S.seed(conn)
    out = S.sync(conn, docs if docs is not None else tablet_docs(), lib=lib, raw_store=raw)
    out["linked"] = S.link_library(conn, lib)
    return out


def tick(conn: sqlite3.Connection, *, brief: bool = True, force_brief: bool = False, submit: bool = True,
         now: datetime | None = None) -> dict:
    now = now or datetime.now().astimezone()
    lib, raw = library()
    rep: dict = {}
    with _lock():
        try:
            rep["shelf"] = sync_shelf(conn, lib, raw)
        except Exception as e:  # noqa: BLE001
            rep["shelf"] = f"failed: {type(e).__name__}: {e}"
        try:
            rep["margins"] = M.run(conn, lib, submit_new=submit, gate_conn=lib)
        except Exception as e:  # noqa: BLE001
            rep["margins"] = f"failed: {type(e).__name__}: {e}"
        today = now.date()
        if brief and (force_brief or (now.hour >= B.BRIEF_AFTER_HOUR and not B.written_today(conn, today))):
            try:
                b = B.make(conn, lib, today=today, raw_store=raw, gate_conn=lib)
                rep["brief"] = {"parts": [p["kind"] for p in b.parts], "sources": len(b.sources),
                                "dropped": b.dropped, "book": b.book_line}
            except Exception as e:  # noqa: BLE001
                rep["brief"] = f"failed: {type(e).__name__}: {e}"
    lib.close()
    return rep


def status(conn: sqlite3.Connection, today: date | None = None) -> list[str]:
    """Problems worth a line in `locus status`: a brief that did not arrive today."""
    today = today or date.today()
    B.ensure(conn)
    out = []
    if datetime.now().hour >= 19:
        r = conn.execute("SELECT error FROM reading_briefs WHERE day=?", (today.isoformat(),)).fetchone()
        if r is None:
            out.append("reading: no evening brief today")
        elif r[0]:
            out.append(f"reading: today's brief failed: {r[0]}")
    return out
