"""Activity: what he did each day, across everything locus records (spec R, R6).

His words (22 Dec): "a nice widget medium size that is like the medium github widget showing
activity ... bundled in together with activity across all of what locus records learning etc, in a
neat consistent nice looking visualisation".

Only what HE did counts, never what arrived: a mail sent, not a mail received; his turns in a
chat, not Claude's; an event in the calendar is not activity. The categories:

- learn: Review grades (`card_reviews`, kind 'grade') and moments of learning sessions
  (`observations`);
- chat: his turns in Claude chats (heuris items, kind chat, role 'you');
- code: commits in his repos;
- mail: mail he sent;
- notes: notes written that day (library notes, counted per document);
- reading: documents he marked on the tablet that day, and answers to his margin questions he
  said Understood or Still unclear to (spec A, A7: "evenings with marks on the tablet"). A mark's
  `captured_at` is set when capture first sees it and never rewritten, so it dates the writing to
  within a capture tick. Needs the library (`lib`); without it the kind is zero.

One square per day carries all of them. Each category is scaled by its own busy day (the 75th
percentile of its active days in the window, at least 1), so a day of 150 chat turns does not drown
a day of 30 reviews; a day's score is the sum of its scaled categories (each capped at 1), halved and
capped at 1, so two categories at full stretch fill the square. Levels 0 to 4 as GitHub draws them:
0 is nothing at all, so a quiet day that did one thing still shows.

Days are the server's local days, as Review's are. Derived on every read from the ledger and the
index; nothing is stored.
"""

from __future__ import annotations

import json
import math
import sqlite3
from datetime import date, datetime, timedelta

CATEGORIES = ("learn", "chat", "code", "mail", "notes", "reading")
DAYS = 365
BUSY_PERCENTILE = 0.75


def _day(at: str | None) -> date | None:
    if not at:
        return None
    try:
        d = datetime.fromisoformat(at.replace("Z", "+00:00"))
    except ValueError:
        try:
            return date.fromisoformat(at[:10])
        except ValueError:
            return None
    return (d.astimezone() if d.tzinfo else d).date()


def _has(conn: sqlite3.Connection, table: str) -> bool:
    return conn.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", (table,)).fetchone() is not None


def _reading(conn: sqlite3.Connection, lib: sqlite3.Connection | None, since: str) -> list[tuple[str, str | None]]:
    """(at, key): one per document marked a day, and every answer he decided on."""
    out: list[tuple[str, str | None]] = []
    if lib is not None and _has(lib, "pdf_annotations"):
        out += [(a, f"doc:{u}") for a, u in lib.execute(
            "SELECT captured_at, source_uri FROM pdf_annotations WHERE captured_at >= ?", (since,))]
    if _has(conn, "answers"):
        out += [(a, None) for (a,) in conn.execute(
            "SELECT decided_at FROM answers WHERE decided_at >= ? AND state IN ('understood','unclear')", (since,))]
    return out


def _rows(conn: sqlite3.Connection, since: str, lib: sqlite3.Connection | None = None) -> dict[str, list[tuple[str, str | None]]]:
    """(at, key) per category; `key` de-duplicates where one thing has several rows (a note's
    sections), None counts every row."""
    out: dict[str, list[tuple[str, str | None]]] = {c: [] for c in CATEGORIES}
    if _has(conn, "card_reviews"):
        cols = {r[1] for r in conn.execute("PRAGMA table_info(card_reviews)")}
        kind = "AND kind='grade'" if "kind" in cols else ""
        out["learn"] += [(a, None) for (a,) in conn.execute(
            f"SELECT at FROM card_reviews WHERE grade > 0 {kind} AND at >= ?", (since,))]
    if _has(conn, "observations"):
        out["learn"] += [(a, None) for (a,) in conn.execute("SELECT at FROM observations WHERE at >= ?", (since,))]
    if _has(conn, "items"):
        q = ("SELECT at, kind, json_extract(meta,'$.role'), json_extract(meta,'$.why'), json_extract(meta,'$.doc') "
             "FROM items WHERE kind IN ('chat','commit','mail','note') AND at >= ?")
        for at, kind, role, why, doc in conn.execute(q, (since,)):
            if kind == "chat" and role == "you":
                out["chat"].append((at, None))
            elif kind == "commit":
                out["code"].append((at, None))
            elif kind == "mail" and why == "you sent it":
                out["mail"].append((at, None))
            elif kind == "note":
                out["notes"].append((at, f"doc:{doc}"))
    out["reading"] = _reading(conn, lib, since)
    return out


def this_week(conn: sqlite3.Connection, today: date, lib: sqlite3.Connection | None = None) -> dict[str, int]:
    """Monday to today in things he would count himself, one per kind: cards reviewed, chats
    (sessions he wrote in, not messages), commits (distinct, so a worktree never doubles one),
    mails sent, notes. The phone widget puts each beside its icon (22 Dec: "84 whats, 74 whats?")."""
    monday = today - timedelta(days=today.weekday())
    since = (monday - timedelta(days=1)).isoformat()
    inside = lambda at: (d := _day(at)) is not None and monday <= d <= today  # noqa: E731
    out = {"cards": 0, "chats": 0, "commits": 0, "mails": 0, "notes": 0, "reading": 0}
    # reading: EVENINGS (days) with marks or answers decided, the habit A7 measures
    out["reading"] = len({d for at, _ in _reading(conn, lib, since) if inside(at) and (d := _day(at))})
    if _has(conn, "card_reviews"):
        cols = {r[1] for r in conn.execute("PRAGMA table_info(card_reviews)")}
        kind = "AND kind='grade'" if "kind" in cols else ""
        out["cards"] = sum(1 for (a,) in conn.execute(
            f"SELECT at FROM card_reviews WHERE grade > 0 {kind} AND at >= ?", (since,)) if inside(a))
    if _has(conn, "items"):
        sessions, shas, docs = set(), set(), set()
        q = ("SELECT at, kind, json_extract(meta,'$.role'), json_extract(meta,'$.session'), json_extract(meta,'$.sha'), "
             "json_extract(meta,'$.why'), json_extract(meta,'$.doc'), ref FROM items "
             "WHERE kind IN ('chat','commit','mail','note') AND at >= ?")
        for at, kind, role, session, sha, why, doc, ref in conn.execute(q, (since,)):
            if not inside(at):
                continue
            if kind == "chat" and role == "you":
                sessions.add(session or ref)
            elif kind == "commit":
                shas.add(sha or ref)
            elif kind == "mail" and why == "you sent it":
                out["mails"] += 1
            elif kind == "note":
                docs.add(doc or ref)
        out.update(chats=len(sessions), commits=len(shas), notes=len(docs))
    return out


def _busy(counts: list[int]) -> float:
    active = sorted(n for n in counts if n > 0)
    if not active:
        return 1.0
    return max(1.0, float(active[min(len(active) - 1, int(BUSY_PERCENTILE * len(active)))]))


def activity(conn: sqlite3.Connection, today: date | None = None, days: int = DAYS,
             lib: sqlite3.Connection | None = None) -> dict:
    """{start, today, days, level: [0..4 per day, oldest first], <category>: [count per day],
    week: {category: count over the last 7 days}, active_week, active_30, streak, busy,
    this_week: Monday to today in his own units (`this_week`)}."""
    today = today or date.today()
    start = today - timedelta(days=days - 1)
    since = (start - timedelta(days=1)).isoformat()   # a day's margin for time zones; binned below
    per = {c: [0] * days for c in CATEGORIES}
    for cat, rows in _rows(conn, since, lib).items():
        seen: set[tuple[int, str]] = set()
        for at, key in rows:
            d = _day(at)
            if d is None or not (start <= d <= today):
                continue
            i = (d - start).days
            if key is not None:
                if (i, key) in seen:
                    continue
                seen.add((i, key))
            per[cat][i] += 1
    busy = {c: _busy(per[c]) for c in CATEGORIES}
    level = []
    for i in range(days):
        if not any(per[c][i] for c in CATEGORIES):
            level.append(0)
            continue
        score = min(1.0, sum(min(1.0, per[c][i] / busy[c]) for c in CATEGORIES) / 2)
        level.append(max(1, min(4, math.ceil(score * 4))))
    streak = 0
    i = days - 1 if level[-1] else days - 2      # today not yet active does not break it
    while i >= 0 and level[i]:
        streak, i = streak + 1, i - 1
    return {"start": start.isoformat(), "today": today.isoformat(), "days": days, "level": level, **per,
            "week": {c: sum(per[c][-7:]) for c in CATEGORIES},
            "active_week": sum(1 for x in level[-7:] if x), "active_30": sum(1 for x in level[-30:] if x),
            "streak": streak, "busy": busy, "this_week": this_week(conn, today, lib)}


def dumps(conn: sqlite3.Connection, days: int = DAYS, lib: sqlite3.Connection | None = None) -> str:
    return json.dumps(activity(conn, days=days, lib=lib), separators=(",", ":"))
