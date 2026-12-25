"""Review (spec R; plan step 13, L12): the cards he made, scheduled and graded the way Anki does it.

His words (20 Dec): "review cards in an anki style way and see a nice anki style card reviewal
visualisation". The cards and their scheduling columns are `learning_record`'s (`cards`,
`card_reviews`, both in the ledger: `backup.LEDGER_TABLES`); this module is the only thing that
moves them.

**The scheduler (R-D1, replaced 25 Dec by R-D7)** is FSRS-5, the model Anki itself has shipped
since 23.10, with its published default parameters. His words (25 Dec): "the anki algorithm could
be more intelligent". SM-2 (2018 Anki) gave a new card the same day for Hard and Good, and grew
every card by one ease factor whatever its history; he had pressed Hard on 40 of his first 117
grades. FSRS keeps two numbers per card:

- stability S: the days until his chance of recalling it falls to 90%;
- difficulty D: 1 to 10, how hard the card is for him, moved by every grade.

Each grade updates S from how likely he was to recall the card when he saw it (retrievability R,
from the days since its last review): a card remembered when it was nearly forgotten grows
most. The next interval is the day R falls to `RETENTION` (90%), which at 90% is S itself.

- 1 again: the card goes back into TODAY's queue (`due` today, interval 0) and the screen shows it
  again a few cards later; a card that had graduated counts a lapse. Its stability falls.
- 2 hard / 3 good: next in `interval(S)` days; Good is always at least a day after Hard.
- A card forgotten `LEECH` times is a leech (Anki's word): it is sent back to be reworded with a
  note, since drilling a card that will not stick wastes the time a better card would save.
- Reviews the same day (a failed card shown again) use FSRS's short-term rule.
- No fuzz: the schedule is deterministic, so it is testable and a surprise is always a bug.
  `reps` counts successes since the last fail. `ease` is SM-2's and is no longer moved.

A card graded before R-D7 has no stability yet: its grades are replayed through FSRS the first
time it is needed (`_memory`), so its history counts.

**New cards (R-D2)**: `NEW_PER_DAY` a day, oldest first, taking goals in turn so one track does
not take the day. A card becomes `active` (and `introduced` that day) at its first grade, so a
day he does not review introduces nothing and the backlog never piles up behind his back.

**Every change is undoable.** Each grade writes a `card_reviews` row with the card's image before
it (`before`, JSON) and the time he took (`took_ms`); "this is wrong", "reword this", suspend and edit write a
row too, with grade 0, which the statistics leave out. `undo` restores the newest row's image
exactly and deletes the row.

**Two devices (spec R, edge cases).** A grade may carry the card's `changed` as the queue showed
it (`seen`); if the card moved on since (graded on the phone while the laptop held it), the grade
is refused with "already graded" rather than applied twice. `changed` is written to the
microsecond for this.

Dates are the server's local days (`date.today()`, `astimezone()`): a review at 00:30 counts for
the day it was done in, as he lived it.
"""

from __future__ import annotations

import json
import sqlite3
from dataclasses import asdict, dataclass
import math
from datetime import date, datetime, timedelta, timezone

from locus.heuris import learning_record as R

NEW_PER_DAY = 20
EASE_START = 2.5          # SM-2's, kept in the column for the cards' history; FSRS does not move it
# FSRS-5's default parameters (open-spaced-repetition, as Anki ships them). With a few hundred of
# his own reviews they could be fitted to him; until then the defaults are the population's.
W = (0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575, 0.1192, 1.01925,
     1.9395, 0.11, 0.29605, 2.2698, 0.2315, 2.9898, 0.51655, 0.6621)
DECAY, FACTOR = -0.5, 19 / 81
RETENTION = 0.9           # the chance of recall each interval aims for
MAX_INTERVAL = 3650
LEECH = 4                 # lapses before a card is sent back to be reworded
MATURE_DAYS = 21          # Anki's line between young and mature
FORECAST_DAYS = 30
HEAT_DAYS = 365
RETENTION_DAYS = 30
RELEARN_GAP = 4           # cards shown before a failed one comes back (a hint to the screens)
# What each grade-0 row records, in `card_reviews.kind`.
ACTIONS = ("grade", "wrong", "rework", "suspend", "edit", "delete")
# States a card is sent back in, out of Review until a session rewrites it (`edit` brings it back).
SENT_BACK = ("wrong", "rework")


class ReviewError(R.RecordError):
    pass


def ensure(conn: sqlite3.Connection) -> None:
    """The record's tables, plus R1's columns on `card_reviews` (added in place: nullable, so
    every older row stays valid and nothing is rebuilt; the ledger is never dropped)."""
    R.ensure(conn)
    have = {r[1] for r in conn.execute("PRAGMA table_info(card_reviews)")}
    cards = {r[1] for r in conn.execute("PRAGMA table_info(cards)")}
    with conn:
        for col, decl in (("before", "TEXT"), ("took_ms", "INTEGER"), ("kind", "TEXT NOT NULL DEFAULT 'grade'")):
            if col not in have:
                conn.execute(f"ALTER TABLE card_reviews ADD COLUMN {col} {decl}")
        for col in ("stability", "difficulty"):     # R-D7: FSRS's memory of each card
            if col not in cards:
                conn.execute(f"ALTER TABLE cards ADD COLUMN {col} REAL")


def _stamp(now: datetime | None = None) -> str:
    return (now or datetime.now(timezone.utc)).isoformat(timespec="microseconds")


def _local_day(at: str) -> date:
    return datetime.fromisoformat(at).astimezone().date()


# --- the queue -------------------------------------------------------------------------------------

_CARD_COLS = ("c.id, c.goal, c.track, c.topic, t.title, c.prompt, c.answer, c.moment, c.source, c.state, "
              "c.interval_days, c.ease, c.reps, c.lapses, c.due, c.changed, o.quote, c.stability, c.difficulty")


@dataclass
class Card:
    id: int
    goal: str
    track: str
    topic: int | None
    topic_title: str | None
    prompt: str
    answer: str
    moment: str
    source: str | None
    state: str
    interval: float
    ease: float
    reps: int
    lapses: int
    due: str | None
    changed: str
    quote: str | None       # his words at the moment it came from (only once checked as his)
    stability: float | None = None
    difficulty: float | None = None

    @property
    def is_new(self) -> bool:
        return self.state == "new"

    def as_json(self) -> dict:
        d = asdict(self)
        d["is_new"] = self.is_new
        return d


def _cards(conn: sqlite3.Connection, where: str, args: tuple = ()) -> list[Card]:
    sql = (f"SELECT {_CARD_COLS} FROM cards c LEFT JOIN topics t ON t.id = c.topic "
           f"LEFT JOIN observations o ON o.id = c.observation AND (o.checked IS NULL OR o.checked = 1) "
           f"WHERE {where}")
    return [Card(*r) for r in conn.execute(sql, args)]


def _card(conn: sqlite3.Connection, cid: int) -> Card:
    got = _cards(conn, "c.id = ?", (cid,))
    if not got:
        raise ReviewError(f"no card {cid}")
    return got[0]


def introduced_today(conn: sqlite3.Connection, today: date) -> int:
    return conn.execute("SELECT COUNT(*) FROM cards WHERE introduced = ?", (today.isoformat(),)).fetchone()[0]


def _interleave(cards: list[Card]) -> list[Card]:
    """Goals in turn, each oldest first: one track does not take the whole day's new cards."""
    by: dict[str, list[Card]] = {}
    for c in cards:
        by.setdefault(c.goal, []).append(c)
    out: list[Card] = []
    while any(by.values()):
        for g in sorted(by):
            if by[g]:
                out.append(by[g].pop(0))
    return out


def queue(conn: sqlite3.Connection, today: date | None = None, *, new_per_day: int = NEW_PER_DAY) -> dict:
    """Today's queue: every active card due (overdue first, then failed-today), then today's new
    cards. Reviews are uncapped (plan step 13)."""
    ensure(conn)
    today = today or date.today()
    t = today.isoformat()
    due = _cards(conn, "c.state = 'active' AND c.due <= ? ORDER BY c.due, c.interval_days = 0, c.id", (t,))
    # Most at risk first (lowest chance of recall now), failed-today cards last: an overdue
    # backlog is then worked from the cards about to be lost, as Anki's FSRS order does.
    last = _last_reviews(conn)
    def risk(c: Card) -> tuple:
        if c.interval == 0:
            return (1, 0.0, c.id)
        s_ = c.stability or max(1.0, c.interval)
        return (0, retrievability(_elapsed(last.get(c.id), today), s_), c.id)
    due.sort(key=risk)
    room = max(0, new_per_day - introduced_today(conn, today))
    waiting = _cards(conn, "c.state = 'new' ORDER BY c.created, c.id")
    new = _interleave(waiting)[:room]
    return {"today": t, "due": due, "new": new, "new_waiting": len(waiting), "new_room": room}


# --- grading ---------------------------------------------------------------------------------------

def retrievability(days: float, stability: float) -> float:
    """FSRS's forgetting curve: the chance of recall `days` after a review."""
    return (1 + FACTOR * max(0.0, days) / max(stability, 0.01)) ** DECAY


def interval(stability: float) -> int:
    """Days until the chance of recall falls to RETENTION (at 90% this is the stability)."""
    days = stability / FACTOR * (RETENTION ** (1 / DECAY) - 1)
    return int(min(MAX_INTERVAL, max(1, round(days))))


def _clamp_d(d: float) -> float:
    return min(10.0, max(1.0, d))


def _d0(g: int) -> float:
    return _clamp_d(W[4] - math.exp(W[5] * (g - 1)) + 1)


def memory(s: float | None, d: float | None, elapsed: int, g: int) -> tuple[float, float]:
    """One grade through FSRS-5: (stability, difficulty) after grade g (1 again .. 4 easy),
    `elapsed` whole days after the last review. A card with no memory yet starts from g."""
    if s is None or d is None:
        return W[g - 1], _d0(g)
    d2 = d + (-W[6] * (g - 3)) * (10 - d) / 9
    d2 = _clamp_d(W[7] * _d0(4) + (1 - W[7]) * d2)
    if elapsed <= 0:
        s2 = s * math.exp(W[17] * (g - 3 + W[18]))
    else:
        r = retrievability(elapsed, s)
        if g == 1:
            s2 = min(W[11] * d ** -W[12] * ((s + 1) ** W[13] - 1) * math.exp(W[14] * (1 - r)),
                     s / math.exp(W[17] * W[18]))
        else:
            s2 = s * (1 + math.exp(W[8]) * (11 - d) * s ** -W[9] * (math.exp(W[10] * (1 - r)) - 1)
                      * (W[15] if g == 2 else 1) * (W[16] if g == 4 else 1))
    return max(0.01, s2), d2


def intervals(s: float | None, d: float | None, elapsed: int) -> dict[int, int]:
    """What each grade would give, in days (0: again today). For the buttons' labels."""
    hard = interval(memory(s, d, elapsed, 2)[0])
    good = max(hard + 1, interval(memory(s, d, elapsed, 3)[0]))
    return {1: 0, 2: hard, 3: good}


def _elapsed(last: str | None, today: date) -> int:
    return 0 if not last else max(0, (today - _local_day(last)).days)


def _last_reviews(conn: sqlite3.Connection) -> dict[int, str]:
    return dict(conn.execute("SELECT card, MAX(at) FROM card_reviews WHERE kind = 'grade' AND grade > 0 "
                             "GROUP BY card"))


def _memory(conn: sqlite3.Connection, cid: int) -> tuple[float | None, float | None, str | None]:
    """The card's (stability, difficulty, last review). A card graded before R-D7 has its grades
    replayed through FSRS, in order, so its history counts."""
    row = conn.execute("SELECT stability, difficulty FROM cards WHERE id = ?", (cid,)).fetchone()
    grades = conn.execute("SELECT at, grade FROM card_reviews WHERE card = ? AND kind = 'grade' AND grade > 0 "
                          "ORDER BY at, id", (cid,)).fetchall()
    last = grades[-1][0] if grades else None
    if row and row[0] is not None:
        return row[0], row[1], last
    s = d = None
    prev: str | None = None
    for at, g in grades:
        s, d = memory(s, d, _elapsed(prev, _local_day(at)), min(4, max(1, g)))
        prev = at
    return s, d, last


def next_intervals(conn: sqlite3.Connection, cid: int, today: date) -> dict[int, int]:
    s, d, last = _memory(conn, cid)
    return intervals(s, d, _elapsed(last, today))


_IMAGE = ("state", "introduced", "due", "interval_days", "ease", "reps", "lapses", "note", "prompt", "answer",
          "changed", "stability", "difficulty")


def _image(conn: sqlite3.Connection, cid: int) -> dict:
    row = conn.execute(f"SELECT {', '.join(_IMAGE)} FROM cards WHERE id = ?", (cid,)).fetchone()
    if row is None:
        raise ReviewError(f"no card {cid}")
    return dict(zip(_IMAGE, row))


def _check_seen(img: dict, seen: str | None) -> None:
    if seen and img["changed"] != seen:
        raise ReviewError("already graded (changed since the queue was read, on another device?)")


@dataclass
class Graded:
    card: int
    grade: int
    interval: float
    due: str
    again: bool          # failed: show it again later in this session
    changed: str
    review: int
    leech: bool = False  # forgotten LEECH times: sent back to be reworded

    def line(self) -> str:
        if self.leech:
            return f"card:{self.card} forgotten {LEECH} times: sent back to be reworded"
        if self.again:
            return f"card:{self.card} again: back in today's queue"
        days = int(self.interval)
        return f"card:{self.card} graded {self.grade}: next in {days} day{'s' if days != 1 else ''} ({self.due})"


def grade(conn: sqlite3.Connection, cid: int, g: int, *, seen: str | None = None, took_ms: int | None = None,
          today: date | None = None, now: datetime | None = None) -> Graded:
    ensure(conn)
    today = today or date.today()
    img = _image(conn, cid)
    if img["state"] not in ("new", "active"):
        raise ReviewError(f"card {cid} is {img['state']}: only new and active cards are graded")
    _check_seen(img, seen)
    if g not in (1, 2, 3):
        raise ReviewError(f"grade {g!r}: 1 again, 2 hard or 3 good")
    s0, d0, last = _memory(conn, cid)
    s1, d1 = memory(s0, d0, _elapsed(last, today), g)
    if g == 1:
        ivl = 0.0
        lapses = img["lapses"] + (1 if img["interval_days"] >= 1 else 0)
        reps = 0
    else:
        ivl = float(intervals(s0, d0, _elapsed(last, today))[g])
        lapses, reps = img["lapses"], img["reps"] + 1
    leech = g == 1 and lapses >= LEECH and img["lapses"] < LEECH
    state = "rework" if leech else "active"
    note = f"forgotten {LEECH} times in Review (a leech): reword it, split it or drop it" if leech else img["note"]
    due = (today + timedelta(days=int(ivl))).isoformat()
    stamp = _stamp(now)
    with conn:
        conn.execute(
            "UPDATE cards SET state=?, introduced=COALESCE(introduced, ?), due=?, interval_days=?, reps=?, "
            "lapses=?, stability=?, difficulty=?, note=?, changed=? WHERE id=?",
            (state, today.isoformat(), due, ivl, reps, lapses, s1, d1, note, stamp, cid))
        cur = conn.execute(
            "INSERT INTO card_reviews(card, at, grade, interval_before, interval_after, before, took_ms, kind) "
            "VALUES (?,?,?,?,?,?,?, 'grade')",
            (cid, stamp, g, img["interval_days"], ivl, json.dumps(img), took_ms))
    return Graded(cid, g, ivl, due, g == 1 and not leech, stamp, cur.lastrowid, leech)


def _act(conn: sqlite3.Connection, cid: int, kind: str, sets: dict, seen: str | None, now: datetime | None) -> str:
    ensure(conn)
    img = _image(conn, cid)
    _check_seen(img, seen)
    stamp = _stamp(now)
    cols = ", ".join(f"{k}=?" for k in sets)
    with conn:
        conn.execute(f"UPDATE cards SET {cols}, changed=? WHERE id=?", (*sets.values(), stamp, cid))
        conn.execute("INSERT INTO card_reviews(card, at, grade, interval_before, interval_after, before, kind) "
                     "VALUES (?,?,0,?,?,?,?)",
                     (cid, stamp, img["interval_days"], img["interval_days"], json.dumps(img), kind))
    return stamp


def mark_wrong(conn: sqlite3.Connection, cid: int, note: str | None = None, *, seen: str | None = None,
               now: datetime | None = None) -> str:
    """"This is wrong": out of the queue, and into the next session's brief (`_cards_line`) to be
    fixed with him. A wrong answer drilled is worse than none."""
    _act(conn, cid, "wrong", {"state": "wrong", "note": (note or "").strip() or "marked wrong in Review"}, seen, now)
    return f"card:{cid} marked wrong: out of Review, and in the next session's brief to fix"


def mark_rework(conn: sqlite3.Connection, cid: int, note: str | None = None, *, seen: str | None = None,
                now: datetime | None = None) -> str:
    """"Reword this" (his words, 22 Dec: "send some cards back for rewording or reworking, not just
    because they are wrong but because I think they are unhelpful or poorly worded and
    confusing"): the answer may be right, but the card does not help. Out of the queue like a
    wrong card, and into the next session's brief (`_cards_line`) to be rewritten with him."""
    _act(conn, cid, "rework", {"state": "rework", "note": (note or "").strip() or "sent back to reword in Review"},
         seen, now)
    return f"card:{cid} sent back to reword: out of Review, and in the next session's brief"


def suspend(conn: sqlite3.Connection, cid: int, *, seen: str | None = None, now: datetime | None = None) -> str:
    _act(conn, cid, "suspend", {"state": "suspended"}, seen, now)
    return f"card:{cid} suspended"


def edit(conn: sqlite3.Connection, cid: int, prompt: str | None = None, answer: str | None = None, *,
         seen: str | None = None, now: datetime | None = None) -> str:
    """A new prompt and/or answer. A card sent back (wrong or rework) and rewritten is a new card:
    it goes back to `new` with its schedule cleared, so he learns the rewritten one from the start
    (undo puts the old card back exactly)."""
    sets = {k: v.strip() for k, v in (("prompt", prompt), ("answer", answer)) if v and v.strip()}
    if not sets:
        raise ReviewError("an edit needs a new prompt or a new answer")
    state = conn.execute("SELECT state FROM cards WHERE id=?", (cid,)).fetchone()
    back = bool(state and state[0] in SENT_BACK)
    fields = list(sets)
    if back:
        sets.update(state="new", introduced=None, due=None, interval_days=0, ease=EASE_START, reps=0, lapses=0,
                    note=None, stability=None, difficulty=None)
    _act(conn, cid, "edit", sets, seen, now)
    return f"card:{cid} edited ({', '.join(fields)})" + (": rewritten, back in Review as a new card" if back else "")


def undo(conn: sqlite3.Connection, cid: int | None = None) -> str:
    """Put back the newest change (of `cid`, or of any card): the card's exact image before it."""
    ensure(conn)
    where, args = ("WHERE card = ? AND before IS NOT NULL", (cid,)) if cid else ("WHERE before IS NOT NULL", ())
    row = conn.execute(f"SELECT id, card, kind, grade, before FROM card_reviews {where} ORDER BY id DESC LIMIT 1",
                       args).fetchone()
    if row is None:
        raise ReviewError("nothing to undo")
    rid, card, kind, g, before = row
    img = json.loads(before)
    # An image from before R-D7 has no FSRS memory: clear it, and `_memory` replays what is left.
    img.setdefault("stability", None)
    img.setdefault("difficulty", None)
    cols = ", ".join(f"{k}=?" for k in img)
    with conn:
        conn.execute(f"UPDATE cards SET {cols} WHERE id=?", (*img.values(), card))
        conn.execute("DELETE FROM card_reviews WHERE id=?", (rid,))
    what = f"grade {g}" if kind == "grade" else kind
    return f"card:{card}: {what} undone"


def act(conn: sqlite3.Connection, cid: int, action: str, *, grade_: int | None = None, note: str | None = None,
        prompt: str | None = None, answer: str | None = None, seen: str | None = None,
        took_ms: int | None = None) -> str:
    """One entry for the CLI and the MCP tool: grade 1 2 3, wrong, rework, suspend, edit, undo."""
    a = (action or "").strip().lower()
    if a in ("1", "2", "3"):
        a, grade_ = "grade", int(a)
    if a == "grade":
        if grade_ is None:
            raise ReviewError("grade needs 1, 2 or 3")
        return grade(conn, cid, int(grade_), seen=seen, took_ms=took_ms).line()
    if a == "wrong":
        return mark_wrong(conn, cid, note, seen=seen)
    if a in ("rework", "reword"):
        return mark_rework(conn, cid, note, seen=seen)
    if a == "suspend":
        return suspend(conn, cid, seen=seen)
    if a == "edit":
        return edit(conn, cid, prompt, answer, seen=seen)
    if a == "undo":
        return undo(conn, cid or None)
    raise ReviewError(f"unknown action {action!r}: 1, 2, 3, wrong, rework, suspend, edit or undo")


# --- the statistics --------------------------------------------------------------------------------

def stage(state: str, interval: float) -> str:
    if state == "new":
        return "new"
    if state == "active":
        return "learning" if interval < 1 else ("young" if interval < MATURE_DAYS else "mature")
    return {"suspended": "suspended", "deleted": "deleted"}.get(state, "flagged")


STAGES = ("new", "learning", "young", "mature", "suspended", "flagged")


def stats(conn: sqlite3.Connection, today: date | None = None) -> dict:
    """What the Review screen draws, Anki's statistics cut to what a glance needs:

    - `today`: done, again, new seen, minutes, due left, new left;
    - `streak`: days in a row with a review (today counts once he has reviewed; until then the
      run up to yesterday stands);
    - `heat`: reviews per day for the last year, oldest first (the heatmap);
    - `forecast`: cards due per day for the next 30 days, overdue in day 0;
    - `stages`: cards by stage (new, learning, young, mature, suspended, flagged), per track;
    - `retention`: share of true reviews (interval at least a day) passed, last 30 days, overall
      and per track.
    """
    ensure(conn)
    today = today or date.today()
    reviews = conn.execute(
        "SELECT r.at, r.grade, r.interval_before, r.took_ms, c.track, c.goal FROM card_reviews r "
        "JOIN cards c ON c.id = r.card WHERE r.kind = 'grade' AND r.grade > 0").fetchall()
    per_day: dict[date, int] = {}
    t_done = t_again = t_ms = 0
    ret: dict[str, list[int]] = {}
    for at, g, ivl_before, ms, track, _goal in reviews:
        d = _local_day(at)
        per_day[d] = per_day.get(d, 0) + 1
        if d == today:
            t_done += 1
            t_again += g == 1
            t_ms += ms or 0
        if (today - d).days < RETENTION_DAYS and (ivl_before or 0) >= 1:
            for k in ("all", track):
                p = ret.setdefault(k, [0, 0])
                p[0] += g >= 2
                p[1] += 1
    heat = [per_day.get(today - timedelta(days=i), 0) for i in range(HEAT_DAYS - 1, -1, -1)]
    streak = 0
    d = today if per_day.get(today) else today - timedelta(days=1)
    while per_day.get(d):
        streak += 1
        d -= timedelta(days=1)

    forecast = [0] * FORECAST_DAYS
    for (due,) in conn.execute("SELECT due FROM cards WHERE state = 'active' AND due IS NOT NULL"):
        off = (date.fromisoformat(due) - today).days
        if off < FORECAST_DAYS:
            forecast[max(0, off)] += 1

    by_track: dict[tuple[str, str], dict[str, int]] = {}
    for goal, track, state, ivl in conn.execute("SELECT goal, track, state, interval_days FROM cards"):
        s = stage(state, ivl)
        if s == "deleted":
            continue
        row = by_track.setdefault((goal, track), dict.fromkeys(STAGES, 0))
        row[s] += 1
    stages = [{"goal": g, "track": t, **v} for (g, t), v in sorted(by_track.items())]
    totals = {s: sum(r[s] for r in stages) for s in STAGES}

    q = queue(conn, today)
    return {
        "today": {"date": today.isoformat(), "done": t_done, "again": t_again,
                  "new_seen": introduced_today(conn, today), "minutes": round(t_ms / 60000, 1),
                  "due_left": len(q["due"]), "new_left": len(q["new"])},
        "streak": streak,
        "best_streak": _best_streak(per_day),
        "total_reviews": sum(per_day.values()),
        "heat": heat,
        "forecast": forecast,
        "stages": stages,
        "totals": totals,
        "retention": {k: {"passed": v[0], "of": v[1]} for k, v in sorted(ret.items())},
    }


def _best_streak(per_day: dict[date, int]) -> int:
    best = run = 0
    prev = None
    for d in sorted(per_day):
        run = run + 1 if prev and (d - prev).days == 1 else 1
        best = max(best, run)
        prev = d
    return best


def due_summary(conn: sqlite3.Connection, today: date | None = None) -> dict:
    """The glance (the phone widget, Home): due now, new today, done today, the streak."""
    s = stats(conn, today)
    t = s["today"]
    return {"due": t["due_left"], "new": t["new_left"], "left": t["due_left"] + t["new_left"],
            "done": t["done"], "streak": s["streak"], "date": t["date"],
            "week": s["heat"][-7:], "next_days": s["forecast"][1:8]}


def export(conn: sqlite3.Connection, today: date | None = None) -> dict:
    """Queue and statistics in one answer: what the Review screen reads in one ssh call."""
    today = today or date.today()
    q = queue(conn, today)
    cards = []
    for c in q["due"] + q["new"]:
        j = c.as_json()
        j["next"] = {str(k): v for k, v in next_intervals(conn, c.id, today).items()}
        cards.append(j)
    return {"today": q["today"], "relearn_gap": RELEARN_GAP,
            "cards": cards,
            "new_waiting": q["new_waiting"], "stats": stats(conn, today)}
