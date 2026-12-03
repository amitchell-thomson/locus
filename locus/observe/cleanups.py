"""How Claude's mail cleanups fare with him (spec T, T4): per run, how many proposals he
accepted, changed or declined, and how many filed mail for something rather than archived it.

Read from keryx's mirror database (``~/.local/share/keryx/keryx.db``, opened read-only; keryxd
is its only writer). ``withdrawn`` proposals (keryx took them back, D3) are not his decisions
and are left out of the rates. Local only, no API, no model.
"""

from __future__ import annotations

import json
import os
import sqlite3
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path

DECIDED = ("accepted", "changed", "declined")


def db_path() -> Path:
    if p := os.environ.get("KERYX_DB"):
        return Path(p)
    return Path.home() / ".local" / "share" / "keryx" / "keryx.db"


@dataclass
class Run:
    review: str
    title: str
    created: datetime
    accounts: set[str]
    accepted: int = 0
    changed: int = 0
    declined: int = 0
    open: int = 0
    withdrawn: int = 0
    filed: int = 0
    archived: int = 0

    @property
    def decided(self) -> int:
        return self.accepted + self.changed + self.declined

    @property
    def rate(self) -> float | None:
        """Accepted as proposed, out of what he decided."""
        return self.accepted / self.decided if self.decided else None


def _kind(action: str) -> str:
    try:
        return json.loads(action).get("action", "")
    except (json.JSONDecodeError, AttributeError):
        return ""


def runs(path: Path | None = None, since: datetime | None = None) -> list[Run]:
    path = path or db_path()
    if not path.exists():
        return []
    con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        rows = con.execute(
            "SELECT r.id, r.title, r.created_at, p.account, p.action, p.status "
            "FROM reviews r JOIN proposals p ON p.review_id = r.id ORDER BY r.created_at"
        ).fetchall()
    finally:
        con.close()
    out: dict[str, Run] = {}
    for rid, title, created, account, action, status in rows:
        when = datetime.fromtimestamp(created, tz=timezone.utc)
        if since and when < since:
            continue
        r = out.setdefault(rid, Run(rid, title, when, set()))
        r.accounts.add(account)
        kind = _kind(action)
        if kind == "keep":
            continue
        if status in DECIDED or status in ("open", "withdrawn"):
            setattr(r, status, getattr(r, status) + 1)
        if kind == "file":
            r.filed += 1
        elif kind == "archive":
            r.archived += 1
    return [r for r in out.values() if r.decided or r.open]


def render(rs: list[Run]) -> str:
    if not rs:
        return "no cleanup runs"
    lines = [f"{'when':<13} {'accounts':<22} {'acc':>4} {'chg':>4} {'dec':>4} {'open':>5} {'rate':>6} {'filed':>6}"]
    for r in rs:
        rate = f"{r.rate:.0%}" if r.rate is not None else "-"
        proposed = r.filed + r.archived
        filed = f"{r.filed / proposed:.0%}" if proposed else "-"
        lines.append(
            f"{r.created.astimezone().strftime('%d %b %H:%M'):<13} {','.join(sorted(r.accounts))[:22]:<22} "
            f"{r.accepted:>4} {r.changed:>4} {r.declined:>4} {r.open:>5} {rate:>6} {filed:>6}"
        )
    dec = sum(r.decided for r in rs)
    acc = sum(r.accepted for r in rs)
    filed = sum(r.filed for r in rs)
    prop = sum(r.filed + r.archived for r in rs)
    lines.append("")
    lines.append(
        f"{len(rs)} runs · accepted as proposed {acc}/{dec}"
        + (f" ({acc / dec:.0%})" if dec else "")
        + f" · filed for something {filed}/{prop}"
        + (f" ({filed / prop:.0%})" if prop else "")
        + " · rate = accepted / decided; filed = proposals that file rather than archive"
    )
    return "\n".join(lines)
