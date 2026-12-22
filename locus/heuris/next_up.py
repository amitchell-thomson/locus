"""What is next on his calendar, for the phone's "Next block" widget (22 Dec: "the next work block or
learning session from kairos, with its topic and a countdown ... lets do 4").

Read-only: one GET of kairosd's events. Kept: his own timed events and work blocks, the imported
feeds (lectures) included; left out: the family's events (they are the family's, never his plans),
all-day entries, and anything over. A work block of a learning goal's task names its goal and
topic (`goal_tasks`), so the widget can say "C++ · Classes, constructors, destructors and RAII".
"""

from __future__ import annotations

import sqlite3
from collections.abc import Callable
from datetime import datetime, timedelta, timezone

Kairos = Callable[..., object]
LIMIT = 8
BOXES = ("☐ ", "☑ ", "☒ ")


def _ts(s: str) -> datetime:
    return datetime.fromisoformat(s.replace("Z", "+00:00"))


def _clean(title: str) -> str:
    t = (title or "").strip()
    for b in BOXES:
        if t.startswith(b):
            return t[len(b):].strip()
    return t


def _learning(conn: sqlite3.Connection | None) -> dict[str, tuple[str, str, str]]:
    """kairos task id -> (goal id, goal title, topic title)."""
    if conn is None:
        return {}
    try:
        rows = conn.execute("SELECT gt.task_id, gt.goal, COALESCE(g.title, gt.goal), t.title FROM goal_tasks gt "
                            "JOIN topics t ON t.id = gt.topic LEFT JOIN goals g ON g.id = gt.goal").fetchall()
    except sqlite3.Error:
        return {}
    return {tid: (goal, gtitle, ttitle) for tid, goal, gtitle, ttitle in rows}


def next_up(kairos: Kairos, conn: sqlite3.Connection | None = None, *, now: datetime | None = None,
            hours: int = 36) -> dict:
    """{now, items: [{title, start, end, kind: learning|block|event, goal, goal_title, topic}]},
    soonest first, at most LIMIT; an item under way stays first until it ends."""
    now = now or datetime.now(timezone.utc)
    to = now + timedelta(hours=hours)
    evs = kairos("GET", f"/api/events?from={now.date().isoformat()}&to={(to.date() + timedelta(days=1)).isoformat()}")
    learn = _learning(conn)
    items = []
    for e in (evs or {}).get("events", []) if isinstance(evs, dict) else []:
        span, meta = e.get("span") or {}, e.get("meta") or {}
        if span.get("type") != "timed" or e.get("overlay") == "family" or e.get("not_going"):
            continue
        start, end = _ts(span["start"]), _ts(span["end"])
        if end <= now or start >= to:
            continue
        tid = meta.get("task_id")
        kind = meta.get("kind")
        goal = learn.get(tid) if tid else None
        items.append({"title": _clean(e.get("title", "")), "start": start.isoformat(), "end": end.isoformat(),
                      "kind": "learning" if goal else "block" if kind == "task_block" else "event",
                      "goal": goal[0] if goal else None, "goal_title": goal[1] if goal else None,
                      "topic": goal[2] if goal else None})
    items.sort(key=lambda i: (i["start"], i["end"]))
    return {"now": now.isoformat(), "items": items[:LIMIT]}
