"""The action log reader (spec T, T1): moments become actions, and problems are named."""

from __future__ import annotations

import json
from datetime import datetime, timezone

from locus.observe import actions


def _write(path, events):
    path.write_text("\n".join(json.dumps(e) for e in events) + "\nnot json\n")


def test_moments_become_one_action_and_a_put_back_is_a_problem(tmp_path):
    p = tmp_path / "a.jsonl"
    _write(
        p,
        [
            {"ts": "2026-12-03T10:00:00+00:00", "app": "keryx", "id": "k1", "phase": "key",
             "what": "archive", "target": ["oxford:t1"]},
            {"ts": "2026-12-03T10:00:01+00:00", "app": "keryx", "id": "k1", "phase": "answer",
             "status": "applied", "ms": 1200},
            {"ts": "2026-12-03T10:00:03+00:00", "app": "keryx", "id": "k1", "phase": "seen", "ms": 3100},
            {"ts": "2026-12-03T10:00:09+00:00", "app": "keryx", "id": "k1", "phase": "back"},
            {"ts": "2026-12-03T10:01:00+00:00", "app": "approve", "id": "a1", "phase": "key",
             "what": "decide:accept", "target": ["p-1"]},
            {"ts": "2026-12-03T10:01:01+00:00", "app": "approve", "id": "a1", "phase": "answer",
             "status": "applied"},
        ],
    )
    acts = actions.read(p)
    assert [a.id for a in acts] == ["k1", "a1"]
    assert acts[0].seen_ms == 3100 and acts[0].back
    assert acts[0].problem == "came back after it was shown done"
    assert acts[1].problem is None, "Approve's answer is final"
    out = actions.render(acts, problems_only=True)
    assert "archive" in out and "decide:accept" not in out


def test_since_and_lag(tmp_path):
    now = datetime(2026, 12, 3, 12, tzinfo=timezone.utc)
    assert actions.parse_since("2h", now) == datetime(2026, 12, 3, 10, tzinfo=timezone.utc)
    p = tmp_path / "a.jsonl"
    _write(
        p,
        [
            {"ts": "2026-12-03T11:00:00+00:00", "app": "kairos", "id": f"c{i}", "phase": "paint",
             "what": "key:shiftdown", "ms": ms}
            for i, ms in enumerate([5, 7, 9, 40])
        ],
    )
    assert actions.lag_table(actions.read(p)) == [("kairos", 4, 9, 40)]
    assert actions.read(p, since=datetime(2026, 12, 3, 11, 30, tzinfo=timezone.utc)) == []


def test_key_paints_are_not_listed_as_actions(tmp_path):
    p = tmp_path / "a.jsonl"
    _write(p, [{"ts": "2026-12-03T11:00:00+00:00", "app": "keryx", "id": "x", "phase": "paint",
                "what": "key:j", "ms": 3}])
    acts = actions.read(p)
    assert acts[0].paint_ms == 3
    assert "key:j" not in actions.render(acts)


def test_a_move_overtaken_by_the_next_nudge_is_no_problem(tmp_path):
    """kairos keeps one pending copy per item, so in a run of nudges only the last is seen."""
    p = tmp_path / "a.jsonl"
    uid = ["e1@kairos"]
    ev = []
    for i, (t, seen) in enumerate([("10:00:00", False), ("10:00:05", True), ("10:05:00", False)]):
        aid = f"m{i}"
        ev += [{"ts": f"2026-12-12T{t}+00:00", "app": "kairos", "id": aid, "phase": "key", "what": "move", "target": uid},
               {"ts": f"2026-12-12T{t}+00:00", "app": "kairos", "id": aid, "phase": "answer", "status": "applied", "ms": 600}]
        if seen:
            ev.append({"ts": f"2026-12-12T{t}+00:00", "app": "kairos", "id": aid, "phase": "seen", "ms": 900})
    _write(p, ev)
    a, b, c = actions.read(p)
    assert a.superseded and a.problem is None
    assert b.problem is None
    assert not c.superseded and c.problem == "answered, not yet seen", "a lone unseen move is still a problem"
