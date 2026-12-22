"""What each action in the locus windows did, and when (spec T, T1).

The windows (keryx, kairos, Approve) write one JSON line per moment of an action to
``actions.jsonl`` in locus's state directory (``locus_contract::actions`` in Rust). This module
reads it back so "it vanished and came back" is read from what happened, not argued from code.

An action's moments: ``key`` (asked), ``sent`` (handed to the daemon), ``answer`` (the daemon's
status and why), ``seen`` (the source the screen re-reads agrees), ``back`` (it reappeared after
being shown done: the bug spec T exists for), ``unconfirmed`` (answered, never seen in time),
``paint`` (the first frame after the key; ``ms`` is key to paint, T5).

Local only, no API, no model.
"""

from __future__ import annotations

import json
import os
import re
from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone
from pathlib import Path


def log_path() -> Path:
    """``$LOCUS_ACTION_LOG``, else ``actions.jsonl`` in locus's state directory.

    Mirrors ``locus_contract::link::state_dir``: ``$LOCUS_STATE_DIR``, else
    ``$XDG_STATE_HOME/locus``, else ``~/.local/state/locus``.
    """
    if p := os.environ.get("LOCUS_ACTION_LOG"):
        return Path(p)
    if d := os.environ.get("LOCUS_STATE_DIR"):
        return Path(d) / "actions.jsonl"
    state = os.environ.get("XDG_STATE_HOME") or str(Path.home() / ".local" / "state")
    return Path(state) / "locus" / "actions.jsonl"


@dataclass
class Action:
    id: str
    app: str = ""
    what: str = ""
    target: list[str] = field(default_factory=list)
    started: datetime | None = None
    status: str | None = None
    detail: str | None = None
    answer_ms: int | None = None
    seen_ms: int | None = None
    paint_ms: int | None = None
    back: bool = False
    unconfirmed: bool = False
    superseded: bool = False

    @property
    def problem(self) -> str | None:
        """What went wrong with it, in words, or None."""
        if self.back:
            return "came back after it was shown done"
        if self.unconfirmed:
            return "answered, never seen in the list"
        if self.status in {"refused", "failed"}:
            return f"{self.status}: {self.detail or ''}".strip()
        # Approve's decisions are final when keryxd answers: there is no list to agree.
        # A newer change to the same item took its place before the list showed it (a run of
        # nudges: kairos keeps one pending copy per item, so only the last is seen, 22 Dec).
        if self.status == "applied" and self.seen_ms is None and self.app != "approve" and not self.superseded:
            return "answered, not yet seen"
        return None


def parse_since(text: str | None, now: datetime) -> datetime | None:
    """``30m``, ``2h``, ``1d``, ``7d`` → a moment before ``now``; None for everything."""
    if not text:
        return None
    m = re.fullmatch(r"(\d+)([mhd])", text.strip())
    if not m:
        raise ValueError(f"--since takes 30m, 2h or 1d, not {text!r}")
    n, unit = int(m.group(1)), m.group(2)
    delta = {"m": timedelta(minutes=n), "h": timedelta(hours=n), "d": timedelta(days=n)}[unit]
    return now - delta


def _ts(s: str) -> datetime | None:
    try:
        return datetime.fromisoformat(s)
    except (TypeError, ValueError):
        return None


def read(path: Path | None = None, since: datetime | None = None) -> list[Action]:
    """The log as actions in the order they started; lines that do not parse are skipped."""
    path = path or log_path()
    if not path.exists():
        return []
    acts: dict[str, Action] = {}
    for line in path.read_text(errors="replace").splitlines():
        try:
            e = json.loads(line)
        except json.JSONDecodeError:
            continue
        aid = e.get("id")
        if not aid:
            continue
        a = acts.setdefault(aid, Action(id=aid))
        a.app = a.app or e.get("app", "")
        phase = e.get("phase")
        ms = e.get("ms")
        if phase == "key":
            a.what = e.get("what", "")
            a.target = e.get("target", [])
            a.started = _ts(e.get("ts", ""))
        elif phase == "answer":
            a.status = e.get("status")
            a.detail = e.get("detail")
            a.answer_ms = ms
        elif phase == "seen":
            a.seen_ms = ms
        elif phase == "paint" and a.paint_ms is None:
            a.paint_ms = ms
            # A key's own paint (T5) is a moment of its own, with no key moment before it.
            if a.started is None:
                a.started = _ts(e.get("ts", ""))
                a.what = e.get("what", "")
        elif phase == "back":
            a.back = True
        elif phase == "unconfirmed":
            a.unconfirmed = True
    out = [a for a in acts.values() if a.started is not None]
    _mark_superseded(out)
    if since is not None:
        out = [a for a in out if a.started and a.started >= since]
    out.sort(key=lambda a: a.started or datetime.min.replace(tzinfo=timezone.utc))
    return out


SUPERSEDE_WINDOW = timedelta(seconds=90)   # kairos keeps a pending copy 90 s (`LocalPatch.until`)


def _mark_superseded(acts: list[Action]) -> None:
    """Mark each action that a later one in the same app on the same target followed within the window."""
    by: dict[tuple[str, tuple[str, ...]], list[Action]] = {}
    for a in acts:
        if a.target:
            by.setdefault((a.app, tuple(a.target)), []).append(a)
    for group in by.values():
        group.sort(key=lambda a: a.started or datetime.min.replace(tzinfo=timezone.utc))
        for a, b in zip(group, group[1:]):
            if a.started and b.started and b.started - a.started <= SUPERSEDE_WINDOW:
                a.superseded = True


def _pct(xs: list[int], q: float) -> int:
    xs = sorted(xs)
    if not xs:
        return 0
    return xs[min(len(xs) - 1, int(round(q * (len(xs) - 1))))]


def lag_table(acts: list[Action]) -> list[tuple[str, int, int, int]]:
    """(app, n, p50, p95) of key-to-paint, per window."""
    by: dict[str, list[int]] = {}
    for a in acts:
        if a.paint_ms is not None:
            by.setdefault(a.app, []).append(a.paint_ms)
    return [(app, len(v), _pct(v, 0.5), _pct(v, 0.95)) for app, v in sorted(by.items())]


def render(acts: list[Action], problems_only: bool = False) -> str:
    lines: list[str] = []
    # Bare key paints (T5) are for --lag, not the list of actions.
    acts = [a for a in acts if not a.what.startswith("key:")]
    shown = [a for a in acts if a.problem] if problems_only else acts
    for a in shown:
        when = a.started.strftime("%d %b %H:%M:%S") if a.started else "?"
        target = ", ".join(a.target[:2]) + (f" +{len(a.target) - 2}" if len(a.target) > 2 else "")
        steps = []
        if a.status:
            steps.append(f"{a.status}" + (f" {a.answer_ms} ms" if a.answer_ms is not None else ""))
        if a.seen_ms is not None:
            steps.append(f"seen {a.seen_ms} ms")
        if a.back:
            steps.append("BACK")
        if a.unconfirmed:
            steps.append("UNCONFIRMED")
        flag = f"  !! {a.problem}" if a.problem else ""
        lines.append(f"{when}  {a.app:<8} {a.what:<22} {target:<40} {' · '.join(steps)}{flag}")
    n = len(acts)
    bad = [a for a in acts if a.problem]
    backs = sum(a.back for a in acts)
    lines.append("")
    lines.append(
        f"{n} actions · {len(bad)} with a problem · {backs} came back after shown done"
        + (" · run with --problems to list only those" if bad and not problems_only else "")
    )
    return "\n".join(lines)
