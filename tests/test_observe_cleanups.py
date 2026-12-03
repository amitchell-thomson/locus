"""Cleanup acceptance per run (spec T, T4): withdrawn and keep proposals are not his decisions."""

from __future__ import annotations

import sqlite3

from locus.observe import cleanups


def test_rates_leave_out_keeps_and_withdrawals(tmp_path):
    p = tmp_path / "keryx.db"
    con = sqlite3.connect(p)
    con.executescript(
        """
        CREATE TABLE reviews (id TEXT, title TEXT, author TEXT, run_id TEXT, created_at INTEGER, status TEXT);
        CREATE TABLE proposals (id TEXT, review_id TEXT, position INTEGER, account TEXT, thread_id TEXT,
          action TEXT, reason TEXT, fingerprint TEXT, status TEXT, decided_at INTEGER, changeset_id TEXT);
        INSERT INTO reviews VALUES ('r1', 'Evening tidy', 'claude', NULL, 1764000000, 'done');
        """
    )
    rows = [
        ("p1", '{"action":"archive"}', "accepted"),
        ("p2", '{"action":"archive"}', "accepted"),
        ("p3", '{"action":"file","key":"Careers","item":"bh-2027"}', "accepted"),
        ("p4", '{"action":"archive"}', "changed"),
        ("p5", '{"action":"keep","why":"new","needs_reply":false}', "accepted"),
        ("p6", '{"action":"archive"}', "withdrawn"),
    ]
    for i, (pid, action, status) in enumerate(rows):
        con.execute(
            "INSERT INTO proposals VALUES (?, 'r1', ?, 'oxford', ?, ?, 'x', '', ?, NULL, NULL)",
            (pid, i, f"t{i}", action, status),
        )
    con.commit()
    con.close()
    [r] = cleanups.runs(p)
    assert (r.accepted, r.changed, r.declined, r.withdrawn) == (3, 1, 0, 1)
    assert r.rate == 0.75
    assert (r.filed, r.archived) == (1, 4)
    assert "accepted as proposed 3/4 (75%)" in cleanups.render([r])
