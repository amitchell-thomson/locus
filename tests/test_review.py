"""Spec R, R1: the Review engine (queue, SM-2 grades, undo, statistics)."""

from __future__ import annotations

from datetime import date, datetime, timedelta, timezone

import pytest

from locus.heuris import db as hdb
from locus.heuris import learning as L
from locus.heuris import learning_record as R
from locus.heuris import review as V

DAY = date(2026, 12, 21)


@pytest.fixture(autouse=True)
def no_terms(monkeypatch):
    monkeypatch.setattr(L, "_terms_cache", [])
    monkeypatch.setattr(L, "_away_cache", [])


@pytest.fixture
def conn(tmp_path):
    c = hdb.connect(tmp_path / "h.db")
    V.ensure(c)
    L.add_goal(c, "cpp-oxdaq", "C++ alongside OXDAQ")
    L.add_goal(c, "interview-prep", "Quant interviews")
    with c:
        for tid, goal, track in ((1, "cpp-oxdaq", "python-data-model"), (2, "interview-prep", "fixed-income")):
            c.execute("INSERT INTO topics(id, goal, parent, ord, track, title, hours, state, created) "
                      "VALUES (?,?,NULL,0,?,?,2,'current','2026-11-19')", (tid, goal, track, track))
    yield c
    c.close()


def _cards(c, goal, track, n, start=0):
    w = R.add_cards(c, goal, [{"track": track, "prompt": f"{goal} q{i}", "answer": f"a{i}", "moment": "question"}
                              for i in range(start, start + n)])
    assert not w.refused
    return w.ids


def _at(d: date, hour=12) -> datetime:
    return datetime(d.year, d.month, d.day, hour, tzinfo=timezone.utc).astimezone()


def test_the_schedule_is_sm2_with_three_grades():
    # new: good 1 day, then 3, then x ease; hard x1.2; again back to today, lapse once graduated
    assert V.schedule(0, 2.5, 0, 0, 3) == (1.0, 2.5, 1, 0)
    assert V.schedule(1, 2.5, 1, 0, 3) == (3.0, 2.5, 2, 0)
    assert V.schedule(3, 2.5, 2, 0, 3) == (8.0, 2.5, 3, 0)
    assert V.schedule(10, 2.5, 3, 0, 2) == (12.0, 2.35, 4, 0)
    assert V.schedule(0, 2.5, 0, 0, 2) == (1.0, 2.35, 1, 0)
    assert V.schedule(10, 2.5, 3, 0, 1) == (0.0, 2.3, 0, 1)
    assert V.schedule(0, 2.5, 0, 0, 1) == (0.0, 2.5, 0, 0)          # a new card failing is no lapse
    assert V.schedule(10, 1.35, 3, 0, 1)[1] == V.EASE_MIN             # ease floor
    assert V.schedule(1, 1.3, 3, 0, 3)[0] == 2.0                      # always at least a day more


def test_twenty_new_a_day_alternating_goals_and_a_grade_introduces(conn):
    a = _cards(conn, "cpp-oxdaq", "python-data-model", 25)
    b = _cards(conn, "interview-prep", "fixed-income", 5)
    q = V.queue(conn, DAY)
    assert len(q["new"]) == 20 and q["new_waiting"] == 30
    goals = [c.goal for c in q["new"][:10]]
    assert goals[:4] == ["cpp-oxdaq", "interview-prep", "cpp-oxdaq", "interview-prep"]
    assert set(b) <= {c.id for c in q["new"]}
    g = V.grade(conn, a[0], 3, today=DAY)
    assert (g.interval, g.due, g.again) == (1.0, "2026-12-22", False)
    q = V.queue(conn, DAY)
    assert len(q["new"]) == 19 and not q["due"]                     # one used of today's twenty
    # tomorrow it is due, and the day's new cards are twenty again
    q2 = V.queue(conn, DAY + timedelta(days=1))
    assert [c.id for c in q2["due"]] == [a[0]] and len(q2["new"]) == 20


def test_again_stays_in_todays_queue(conn):
    (cid,) = _cards(conn, "cpp-oxdaq", "python-data-model", 1)
    g = V.grade(conn, cid, 1, today=DAY)
    assert g.again and g.due == DAY.isoformat()
    assert [c.id for c in V.queue(conn, DAY)["due"]] == [cid]


def test_a_stale_grade_from_another_device_is_refused(conn):
    (cid,) = _cards(conn, "cpp-oxdaq", "python-data-model", 1)
    seen = V.queue(conn, DAY)["new"][0].changed
    V.grade(conn, cid, 3, seen=seen, today=DAY)                     # the phone
    with pytest.raises(V.ReviewError, match="already graded"):
        V.grade(conn, cid, 2, seen=seen, today=DAY)                 # the laptop, holding the old view


def test_undo_restores_the_exact_card(conn):
    (cid,) = _cards(conn, "cpp-oxdaq", "python-data-model", 1)
    before = V._image(conn, cid)
    V.grade(conn, cid, 3, today=DAY, took_ms=4000)
    assert "undone" in V.undo(conn)
    assert V._image(conn, cid) == before
    assert conn.execute("SELECT COUNT(*) FROM card_reviews").fetchone()[0] == 0
    with pytest.raises(V.ReviewError):
        V.undo(conn)


def test_wrong_suspend_and_edit_leave_the_queue_and_undo(conn):
    a, b, c = _cards(conn, "cpp-oxdaq", "python-data-model", 3)
    V.mark_wrong(conn, a, "the answer confuses __eq__ with __hash__")
    V.suspend(conn, b)
    V.edit(conn, c, answer="a better answer")
    ids = {x.id for x in V.queue(conn, DAY)["new"]}
    assert ids == {c}
    assert V._image(conn, c)["answer"] == "a better answer"
    # the brief sends the wrong card back to a session
    assert any("marked wrong in Review" in line for line in R._cards_line(conn, "python-data-model", DAY))
    V.undo(conn)                                                     # the edit
    assert V._image(conn, c)["answer"] == "a2"
    V.undo(conn, b)
    assert V._image(conn, b)["state"] == "new"
    # grade-0 rows are not reviews in the statistics
    assert V.stats(conn, DAY)["total_reviews"] == 0


def test_rework_sends_a_card_back_and_a_rewrite_returns_it_new(conn):
    """R5 (22 Dec): "send some cards back for rewording or reworking ... because I think they are
    unhelpful or poorly worded and confusing"."""
    (cid,) = _cards(conn, "cpp-oxdaq", "python-data-model", 1)
    V.grade(conn, cid, 3, now=_at(DAY))
    assert "sent back to reword" in V.act(conn, cid, "rework", note="too vague")
    assert V._image(conn, cid)["state"] == "rework"
    assert cid not in {x.id for x in V.queue(conn, DAY + timedelta(days=5))["due"]}
    line = next(x for x in R._cards_line(conn, "python-data-model", DAY) if f"card:{cid}" in x)
    assert "reword it with him" in line and "too vague" in line
    assert R.counts(conn, DAY)["flagged"] == 1
    # rewritten in a session: a new card again, schedule cleared; undo puts the old one back
    assert "back in Review as a new card" in V.edit(conn, cid, prompt="clearer prompt")
    img = V._image(conn, cid)
    assert (img["state"], img["reps"], img["due"], img["note"]) == ("new", 0, None, None)
    V.undo(conn, cid)
    assert V._image(conn, cid)["state"] == "rework"


def test_act_parses_what_the_cli_and_the_tool_send(conn):
    (cid,) = _cards(conn, "cpp-oxdaq", "python-data-model", 1)
    assert "next in 1 day" in V.act(conn, cid, "3")
    assert "undone" in V.act(conn, cid, "undo")
    with pytest.raises(V.ReviewError, match="unknown action"):
        V.act(conn, cid, "bury")


def test_stats_heat_streak_forecast_stages_and_retention(conn):
    ids = _cards(conn, "cpp-oxdaq", "python-data-model", 4)
    (fi,) = _cards(conn, "interview-prep", "fixed-income", 1)
    # three days in a row of reviews, ending yesterday
    for k in (3, 2, 1):
        d = DAY - timedelta(days=k)
        V.grade(conn, ids[0], 3, today=d, now=_at(d))
    # a true review passed and one failed in the window (interval before >= 1 after the first)
    s = V.stats(conn, DAY)
    assert s["streak"] == 3 and s["best_streak"] == 3            # today not yet reviewed: the run stands
    assert s["heat"][-1] == 0 and s["heat"][-2] == 1 and len(s["heat"]) == V.HEAT_DAYS
    assert s["retention"]["all"] == {"passed": 2, "of": 2}
    V.grade(conn, fi, 3, today=DAY, now=_at(DAY))
    s = V.stats(conn, DAY)
    assert s["streak"] == 4 and s["today"]["done"] == 1 and s["today"]["new_seen"] == 1
    assert sum(s["forecast"]) == 2 and s["forecast"][1] == 1      # fi tomorrow
    py = next(r for r in s["stages"] if r["track"] == "python-data-model")
    assert (py["new"], py["young"]) == (3, 1)
    assert s["totals"]["new"] == 3


def test_due_summary_and_export(conn):
    _cards(conn, "cpp-oxdaq", "python-data-model", 3)
    d = V.due_summary(conn, DAY)
    assert (d["due"], d["new"], d["left"], d["done"]) == (0, 3, 3, 0)
    e = V.export(conn, DAY)
    assert len(e["cards"]) == 3 and e["cards"][0]["is_new"] and "stats" in e


def test_card_reviews_columns_are_added_to_an_older_ledger(tmp_path):
    c = hdb.connect(tmp_path / "old.db")
    R.ensure(c)                                     # the L10 table, without R1's columns
    V.ensure(c)
    cols = {r[1] for r in c.execute("PRAGMA table_info(card_reviews)")}
    assert {"before", "took_ms", "kind"} <= cols
    V.ensure(c)                                     # idempotent


def test_the_mcp_tools_are_marked_for_the_phone_and_grade_through(tmp_path, monkeypatch):
    """The iPhone runs a widget's load() only on a tool marked read-only, and a write marked
    non-destructive at the first tap (spec R, R2)."""
    import asyncio
    import json as _json

    from locus import mcp_server

    p = tmp_path / "h.db"
    monkeypatch.setenv("LOCUS_HEURIS_DB", str(p))
    c = hdb.connect(p)
    V.ensure(c)
    L.add_goal(c, "cpp-oxdaq", "C++")
    with c:
        c.execute("INSERT INTO topics(id, goal, parent, ord, track, title, hours, state, created) "
                  "VALUES (1,'cpp-oxdaq',NULL,0,'python-data-model','t',2,'current','x')")
    (cid,) = _cards(c, "cpp-oxdaq", "python-data-model", 1)
    c.close()

    m = mcp_server._build()
    tools = {t.name: t for t in asyncio.run(m.list_tools())}
    assert tools["learning_due"].annotations.readOnlyHint is True
    assert tools["learning_queue"].annotations.readOnlyHint is True
    assert tools["learning_review"].annotations.readOnlyHint is False
    assert tools["learning_review"].annotations.destructiveHint is False

    def call(name, args):
        out = asyncio.run(m.call_tool(name, args))
        blocks = out[0] if isinstance(out, tuple) else out
        return _json.loads(blocks[0].text.split("\n\n")[-1] if blocks[0].text.startswith("[STALE") else blocks[0].text)

    assert call("learning_due", {})["new"] == 1
    q = call("learning_queue", {"limit": 5})
    card = q["cards"][0]
    r = call("learning_review", {"card": card["id"], "action": "3", "seen": card["changed"]})
    assert r["ok"] and r["due"]
    again = call("learning_review", {"card": card["id"], "action": "2", "seen": card["changed"]})
    assert not again["ok"] and "already graded" in again["said"]
    assert tools["activity"].annotations.readOnlyHint is True
    a = call("activity", {"days": 30})
    assert a["days"] == 30 and a["learn"][-1] >= 1 and a["level"][-1] >= 1
