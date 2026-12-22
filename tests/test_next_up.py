"""The phone's "Next block": his own timed items from kairos, soonest first, learning named."""

from __future__ import annotations

from datetime import datetime, timezone

from locus.heuris import db as hdb
from locus.heuris import learning as L
from locus.heuris import learning_plan as LP
from locus.heuris import next_up as NU

NOW = datetime(2026, 12, 22, 15, 0, tzinfo=timezone.utc)


def _ev(title, start, end, *, overlay="personal", kind="task_block", task=None, span="timed"):
    return {"title": title, "overlay": overlay, "span": {"type": span, "start": start, "end": end},
            "meta": {"kind": kind, "task_id": task}}


def test_family_all_day_and_past_items_are_left_out_and_learning_is_named(tmp_path, monkeypatch):
    monkeypatch.setattr(L, "_terms_cache", [])
    monkeypatch.setattr(L, "_away_cache", [])
    c = hdb.connect(tmp_path / "h.db")
    L.add_goal(c, "cpp-oxdaq", "C++ alongside OXDAQ")
    LP.ensure(c)
    with c:
        c.execute("INSERT INTO topics(id, goal, parent, ord, track, title, hours, state, created) "
                  "VALUES (51,'cpp-oxdaq',NULL,0,'cpp','Classes and RAII',2,'current','x')")
        c.execute("INSERT INTO goal_tasks(topic, goal, task_id, created) VALUES (51,'cpp-oxdaq','t-1','x')")
    events = [
        _ev("☐ Classes and RAII", "2026-12-22T21:00:00Z", "2026-12-22T22:00:00Z", task="t-1"),
        _ev("☐ Build: ticks", "2026-12-22T14:30:00Z", "2026-12-22T16:00:00Z", task="t-2"),   # under way
        _ev("Exhibition", "2026-12-22T16:00:00Z", "2026-12-22T17:00:00Z", overlay="family", kind="event"),
        _ev("Done earlier", "2026-12-22T09:00:00Z", "2026-12-22T10:00:00Z", kind="event"),
        _ev("Holiday", "2026-12-22", "2026-12-23", kind="event", span="all_day"),
        _ev("Lecture", "2026-12-23T09:00:00Z", "2026-12-23T10:00:00Z", overlay="imported", kind="event"),
    ]
    out = NU.next_up(lambda m, p: {"events": events}, c, now=NOW)
    got = [(i["title"], i["kind"]) for i in out["items"]]
    assert got == [("Build: ticks", "block"), ("Classes and RAII", "learning"), ("Lecture", "event")]
    assert out["items"][1]["topic"] == "Classes and RAII" and out["items"][1]["goal"] == "cpp-oxdaq"
