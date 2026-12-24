"""Spec R, R6: each day's activity across locus, for the activity widget."""

from __future__ import annotations

import json
from datetime import date, datetime, timedelta, timezone

from locus.heuris import activity as A
from locus.heuris import db as hdb
from locus.heuris import review as V

DAY = date(2026, 12, 22)


def _at(d: date, hour: int = 12) -> str:
    return datetime(d.year, d.month, d.day, hour, tzinfo=timezone.utc).isoformat()


def _item(c, i, kind, at, meta):
    c.execute("INSERT INTO items(ref, source, kind, at, at_ts, title, text, meta, hash, indexed_at) VALUES (?,?,?,?,0,?,?,?,?,0)",
              (f"x:{i}", "t", kind, at, "t", "t", json.dumps(meta), f"h{i}"))


def test_only_what_he_did_counts_and_levels_follow_each_categorys_busy_day(tmp_path):
    c = hdb.connect(tmp_path / "h.db")
    V.ensure(c)
    c.execute("PRAGMA foreign_keys=OFF")              # review rows without their cards
    with c:
        n = 0
        for back, turns in ((0, 40), (1, 3), (3, 0)):
            for _ in range(turns):
                n += 1
                _item(c, n, "chat", _at(DAY - timedelta(days=back)), {"role": "you", "session": f"s{back}"})
        for _ in range(50):                              # Claude's turns are not his activity
            n += 1
            _item(c, n, "chat", _at(DAY), {"role": "claude"})
        n += 1
        _item(c, n, "mail", _at(DAY - timedelta(days=3)), {"why": "you sent it"})
        n += 1
        _item(c, n, "mail", _at(DAY - timedelta(days=3)), {"why": "an Oxford list or office"})
        for s in range(3):                               # one note, three sections: one note
            n += 1
            _item(c, n, "note", _at(DAY - timedelta(days=1)), {"doc": 7})
        n += 1
        _item(c, n, "commit", _at(DAY - timedelta(days=400)), {})   # outside the window
        c.execute("INSERT INTO card_reviews(card, at, grade, interval_before, interval_after, kind) "
                  "VALUES (1, ?, 3, 0, 1, 'grade')", (_at(DAY),))
        c.execute("INSERT INTO card_reviews(card, at, grade, interval_before, interval_after, kind) "
                  "VALUES (1, ?, 0, 0, 0, 'suspend')", (_at(DAY),))
    a = A.activity(c, today=DAY, days=30)
    assert len(a["level"]) == 30 and a["today"] == DAY.isoformat()
    assert a["chat"][-1] == 40 and a["chat"][-2] == 3
    assert a["learn"][-1] == 1 and a["notes"][-2] == 1
    assert a["mail"][-4] == 1 and sum(a["code"]) == 0
    assert a["level"][-1] > a["level"][-4] >= 1 and a["level"][-3] == 0
    assert a["week"]["chat"] == 43 and a["active_week"] == 3
    assert a["streak"] == 2
    # Tue 22 Dec: Monday and Tuesday count, in his own units
    w = a["this_week"]
    assert w["chats"] == 2                               # Monday's session and Tuesday's
    assert w["cards"] == 1 and w["mails"] == 0 and w["notes"] == 1 and w["commits"] == 0
    json.loads(A.dumps(c, days=30))


def test_reading_counts_documents_marked_a_day_and_answers_he_decided(tmp_path):
    """Spec A, A7: evenings with marks on the tablet are their own kind."""
    import sqlite3

    from locus.heuris import margin as M

    c = hdb.connect(tmp_path / "h.db")
    M.ensure(c)
    lib = sqlite3.connect(tmp_path / "l.db")
    lib.execute("CREATE TABLE pdf_annotations (id INTEGER PRIMARY KEY, source_uri TEXT, captured_at TEXT)")
    with lib:
        for i in range(30):                              # thirty marks on one book: one document
            lib.execute("INSERT INTO pdf_annotations(source_uri, captured_at) VALUES ('apm', ?)", (_at(DAY, 20),))
        lib.execute("INSERT INTO pdf_annotations(source_uri, captured_at) VALUES ('brief', ?)", (_at(DAY, 21),))
        lib.execute("INSERT INTO pdf_annotations(source_uri, captured_at) VALUES ('apm', ?)", (_at(DAY - timedelta(days=9)),))
    with c:
        c.execute("INSERT INTO answers(mark_id, question, asked_at, state, decided_at) VALUES (1, 'why?', ?, 'understood', ?)",
                  (_at(DAY - timedelta(days=1)), _at(DAY - timedelta(days=1))))
    a = A.activity(c, today=DAY, days=30, lib=lib)
    assert a["reading"][-1] == 2 and a["reading"][-2] == 1 and a["reading"][-10] == 1
    assert a["level"][-1] >= 1 and a["streak"] == 2
    assert a["this_week"]["reading"] == 2                # Monday and Tuesday: two evenings
    assert A.activity(c, today=DAY, days=30)["reading"][-1] == 0   # no library: zero, never an error
