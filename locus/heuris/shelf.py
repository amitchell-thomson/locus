"""The reading shelf (spec A, A1): the books he is reading through, in order, and where he is.

WHY (his words, 23 Dec): "I want to make notes on a book as one continuous pdf ... I do much
prefer reading books in order so do not want to jump around chapters" (fact:633). So a book is
one whole PDF on the tablet, and locus only ever points at the NEXT page of it: it never picks a
chapter out of order and never sends a piece of a book.

WHAT IS HIS AND WHAT IS DERIVED. A row's existence, its order and its state are his choices
(moving a book into `Reading/In-Progress` or `Reading/Finished` on the tablet, or `shelf_set`),
so `shelf` is a LEDGER table (backup.LEDGER_TABLES): never dropped with the index. The position
is re-read from the tablet each tick, unless he set it himself (`position_from = 'set'`).

WHERE HE IS. The furthest of two readings, both from the tablet, neither a guess:
  - `lastOpenedPage` in the document's cloud metadata (rmapi's tree cache, read without a cloud
    call: capture's tick refreshes it); 0-based. *Advanced Portfolio Management* read 162 on
    23 Dec, opened last on 25 Sep;
  - the furthest page he marked (`pdf_annotations.pdf_page`, by the bundle's uuid).
Which one won is kept (`position_from`), so the shelf can say "from your marks" when the page the
tablet reports lags (it moves only when the metadata syncs).

THE CHAPTER comes from the PDF's own table of contents (pymupdf `get_toc`, level 1), read from
the library's copy in the raw store, matched by the bundle's PDF hash (= `documents.content_hash`).
A book with no library copy has no chapter, only a page; a book not on the tablet has neither.

BOOKS HE DOES NOT OWN (A-D5): on the shelf as `next`, with `doc_hash` NULL, said as "not in your
library". Locus never fetches a copy.
"""

from __future__ import annotations

import json
import re
import sqlite3
from dataclasses import dataclass, field
from datetime import datetime, timezone
from pathlib import Path

SCHEMA = """
CREATE TABLE IF NOT EXISTS shelf (
    id            INTEGER PRIMARY KEY,
    title         TEXT NOT NULL,
    author        TEXT,
    source        TEXT NOT NULL,            -- where it came from, in words
    source_ref    TEXT,                     -- its pointer (a mail record, a tablet path)
    state         TEXT NOT NULL DEFAULT 'next'
                  CHECK (state IN ('next', 'reading', 'finished', 'aside')),
    rank          INTEGER NOT NULL DEFAULT 100,   -- his order among the next ones
    doc_hash      TEXT,                     -- the library's copy, by content hash
    device_uuid   TEXT,                     -- the tablet's copy
    device_path   TEXT,
    page          INTEGER,                  -- 0-based, the furthest page he reached
    pages         INTEGER,
    position_from TEXT,                     -- 'opened' | 'marks' | 'set'
    opened_at     TEXT,                     -- when he last opened it on the tablet
    added_at      TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    note          TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS shelf_title ON shelf(lower(title));
"""

STATES = ("next", "reading", "finished", "aside")

# Jump's reading list, mail of 2 Nov 2026 [record:mail:personal/12672]: titles as the mail gives
# them; authors added so the books can be found (the standard editions).
JUMP_REF = "record:mail:personal/12672"
JUMP_SOURCE = "Jump Trading's reading list (a QT's recommendations), 2 Nov 2026"
SEED: tuple[tuple[str, str], ...] = (
    ("Advanced Portfolio Management", "Giuseppe A. Paleologo"),
    ("Expected Returns", "Antti Ilmanen"),
    ("Inside the Black Box", "Rishi K. Narang"),
    ("The Elements of Quantitative Investing", "Giuseppe A. Paleologo"),
    ("The Elements of Statistical Learning", "Hastie, Tibshirani and Friedman"),
)

BOOK_PAGES = 100
READING_DIRS = {"In-Progress": "reading", "Finished": "finished"}


def _now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def _norm(title: str) -> str:
    """Comparable title: no date prefix, no leading article, letters and digits only."""
    t = re.sub(r"^\d{4}-\d{2}-\d{2}\s+", "", title.strip())
    t = re.sub(r"^(the|a|an)\s+", "", t.lower())
    return re.sub(r"[^a-z0-9]+", " ", t).strip()


def ensure(conn: sqlite3.Connection) -> None:
    conn.executescript(SCHEMA)


def seed(conn: sqlite3.Connection) -> int:
    """Jump's five, once each (a title already on the shelf is left as it is). Returns added."""
    ensure(conn)
    have = {_norm(t) for (t,) in conn.execute("SELECT title FROM shelf")}
    n = 0
    now = _now()
    with conn:
        for i, (title, author) in enumerate(SEED):
            if _norm(title) in have:
                continue
            conn.execute("INSERT INTO shelf(title, author, source, source_ref, rank, added_at, updated_at) "
                         "VALUES (?,?,?,?,?,?,?)", (title, author, JUMP_SOURCE, JUMP_REF, 10 + i, now, now))
            n += 1
    return n


@dataclass
class Chapter:
    title: str
    start: int                 # 0-based page
    next_title: str | None = None
    next_start: int | None = None


@dataclass
class Book:
    id: int
    title: str
    author: str | None
    source: str
    source_ref: str | None
    state: str
    rank: int
    in_library: bool
    on_tablet: bool
    page: int | None
    pages: int | None
    position_from: str | None
    opened_at: str | None
    chapter: Chapter | None = None
    note: str | None = None
    doc_hash: str | None = None
    extra: dict = field(default_factory=dict)

    @property
    def is_book(self) -> bool:
        """A book, not a paper or a draft: 100 pages or more, or from a reading list. His
        In-Progress folder also holds papers he is reading (23 Dec: four summer papers and two
        drafts beside the book), and only a book is "your book" in the brief."""
        return (self.pages or 0) >= BOOK_PAGES or (self.source_ref or "").startswith("record:")

    def where(self) -> str:
        """'chapter 6, Use Effective Heuristics for Alpha Sizing, p. 163' or as much as is known."""
        if self.page is None:
            return "not started" if self.on_tablet else ("not in your library" if not self.in_library else "not on your tablet")
        bits = []
        if self.chapter:
            bits.append(self.chapter.title)
        bits.append(f"p. {self.page + 1}" + (f" of {self.pages}" if self.pages else ""))
        return ", ".join(bits)

    def as_dict(self) -> dict:
        return {"id": self.id, "title": self.title, "author": self.author, "source": self.source,
                "source_ref": self.source_ref, "state": self.state, "rank": self.rank,
                "in_library": self.in_library, "on_tablet": self.on_tablet,
                "page": None if self.page is None else self.page + 1, "pages": self.pages,
                "position_from": self.position_from, "opened_at": self.opened_at,
                "chapter": self.chapter.title if self.chapter else None,
                "next_chapter": self.chapter.next_title if self.chapter else None,
                "next_chapter_page": (self.chapter.next_start + 1) if self.chapter and self.chapter.next_start is not None else None,
                "kind": "book" if self.is_book else "paper", "where": self.where(), "note": self.note}


# ---------------------------------------------------------------------------------------------
# the library's copy: its pages and chapters

def library_pdf(lib: sqlite3.Connection | None, doc_hash: str | None, raw_store: Path | None) -> Path | None:
    if not (lib and doc_hash and raw_store):
        return None
    row = lib.execute("SELECT raw_path, source_uri FROM documents WHERE content_hash=?", (doc_hash,)).fetchone()
    if not row:
        return None
    for cand in (Path(raw_store) / (row[0] or ""), Path(row[1] or "")):
        if cand.suffix.lower() == ".pdf" and cand.is_file():
            return cand
    return None


def toc_of(pdf: Path) -> tuple[list[tuple[str, int]], int]:
    """Level-1 entries of the PDF's own contents as (title, 0-based page), and its page count."""
    import pymupdf

    with pymupdf.open(pdf) as d:
        toc = [(str(t).strip(), int(p) - 1) for lvl, t, p, *_ in d.get_toc(simple=True) if lvl == 1 and p >= 1]
        return toc, d.page_count


def chapter_at(toc: list[tuple[str, int]], page: int) -> Chapter | None:
    """The chapter `page` lies in, and the one after it."""
    toc = sorted(toc, key=lambda e: e[1])
    cur = None
    for i, (title, start) in enumerate(toc):
        if start <= page:
            cur = i
        else:
            break
    if cur is None:
        return None
    nxt = toc[cur + 1] if cur + 1 < len(toc) else None
    return Chapter(toc[cur][0], toc[cur][1], nxt[0] if nxt else None, nxt[1] if nxt else None)


# ---------------------------------------------------------------------------------------------
# the tablet

def _furthest_mark(lib: sqlite3.Connection | None, uuid: str) -> int | None:
    if lib is None:
        return None
    try:
        r = lib.execute("SELECT MAX(pdf_page) FROM pdf_annotations WHERE doc_uuid=?", (uuid,)).fetchone()
    except sqlite3.OperationalError:
        return None
    return r[0] if r and r[0] is not None else None


def sync(conn: sqlite3.Connection, docs, *, lib: sqlite3.Connection | None = None,
         raw_store: Path | None = None) -> dict[str, int]:
    """Bring the shelf in line with `Reading/In-Progress` and `Reading/Finished` on the tablet.

    A book there that the shelf lacks is added (he chose it by moving it); one the shelf has
    takes the folder's state, unless he set it aside here. Positions are re-read, except one he
    set. A book that left both folders keeps its row and last position: the tablet's tree can
    UNDER-report under rate limiting (CLAUDE.md §10), so absence is never read as a deletion.
    """
    ensure(conn)
    out = {"added": 0, "moved": 0, "positions": 0}
    rows = {(_norm(t)): i for i, t in conn.execute("SELECT id, title FROM shelf")}
    by_uuid = {u: i for i, u in conn.execute("SELECT id, device_uuid FROM shelf WHERE device_uuid IS NOT NULL")}
    now = _now()
    for d in docs:
        if len(d.folders) < 2 or d.folders[0] != "Reading" or d.folders[1] not in READING_DIRS or d.is_notebook:
            continue
        state = READING_DIRS[d.folders[1]]
        sid = by_uuid.get(d.uuid) or rows.get(_norm(d.name))
        if sid is None:
            with conn:
                cur = conn.execute(
                    "INSERT INTO shelf(title, source, source_ref, state, added_at, updated_at) VALUES (?,?,?,?,?,?)",
                    (re.sub(r"^\d{4}-\d{2}-\d{2}\s+", "", d.name), "on your tablet", d.path, state, now, now))
            sid = cur.lastrowid
            rows[_norm(d.name)] = sid
            out["added"] += 1
        old = conn.execute("SELECT state, page, position_from FROM shelf WHERE id=?", (sid,)).fetchone()
        new_state = old[0] if old[0] == "aside" else state
        if new_state != old[0]:
            out["moved"] += 1
        opened = d.last_opened_page
        marked = _furthest_mark(lib, d.uuid)
        page, came = old[1], old[2]
        if came != "set":
            cands = [(p, w) for p, w in ((opened, "opened"), (marked, "marks")) if p is not None and p > 0]
            if cands:
                page, came = max(cands)
        pages = None
        pdf = library_pdf(lib, d.pdf_hash, raw_store)
        if pdf is not None:
            try:
                pages = toc_of(pdf)[1]
            except Exception:  # noqa: BLE001 an unreadable PDF leaves the count unknown
                pages = None
        if page != old[1]:
            out["positions"] += 1
        with conn:
            conn.execute("UPDATE shelf SET state=?, device_uuid=?, device_path=?, doc_hash=COALESCE(?, doc_hash), "
                         "page=?, pages=COALESCE(?, pages), position_from=?, opened_at=?, updated_at=? WHERE id=?",
                         (new_state, d.uuid, d.path, _lib_hash(lib, d.pdf_hash), page, pages, came,
                          d.last_opened, now, sid))
    return out


def _lib_hash(lib: sqlite3.Connection | None, h: str | None) -> str | None:
    if not (lib and h):
        return None
    return h if lib.execute("SELECT 1 FROM documents WHERE content_hash=?", (h,)).fetchone() else None


def link_library(conn: sqlite3.Connection, lib: sqlite3.Connection | None) -> int:
    """A shelf book with no library copy yet takes one whose title matches. Returns linked."""
    if lib is None:
        return 0
    titles = {_norm(t): h for t, h in lib.execute("SELECT title, content_hash FROM documents WHERE title IS NOT NULL")}
    n = 0
    for sid, title in conn.execute("SELECT id, title FROM shelf WHERE doc_hash IS NULL").fetchall():
        h = titles.get(_norm(title))
        if h:
            with conn:
                conn.execute("UPDATE shelf SET doc_hash=?, updated_at=? WHERE id=?", (h, _now(), sid))
            n += 1
    return n


# ---------------------------------------------------------------------------------------------
# reading it

def books(conn: sqlite3.Connection, *, lib: sqlite3.Connection | None = None,
          raw_store: Path | None = None) -> list[Book]:
    """The shelf in order: reading first, then next by his rank, then finished, then aside."""
    ensure(conn)
    order = {"reading": 0, "next": 1, "finished": 2, "aside": 3}
    out: list[Book] = []
    for r in conn.execute("SELECT id, title, author, source, source_ref, state, rank, doc_hash, device_uuid, page, "
                          "pages, position_from, opened_at, note FROM shelf"):
        b = Book(r[0], r[1], r[2], r[3], r[4], r[5], r[6], in_library=r[7] is not None, on_tablet=r[8] is not None,
                 page=r[9], pages=r[10], position_from=r[11], opened_at=r[12], note=r[13], doc_hash=r[7])
        if b.page is not None and b.doc_hash:
            pdf = library_pdf(lib, b.doc_hash, raw_store)
            if pdf is not None:
                try:
                    b.chapter = chapter_at(toc_of(pdf)[0], b.page)
                except Exception:  # noqa: BLE001
                    b.chapter = None
        out.append(b)
    out.sort(key=lambda b: (order[b.state], b.rank, b.id))
    return out


def current(conn: sqlite3.Connection, **kw) -> Book | None:
    """The book he is in: the reading BOOK he opened last (a paper in progress is not one)."""
    reading = [b for b in books(conn, **kw) if b.state == "reading" and b.is_book]
    reading.sort(key=lambda b: b.opened_at or "", reverse=True)
    return reading[0] if reading else None


def next_line(b: Book) -> str:
    """The pointer the brief ends with: where to pick up, never a chapter out of order."""
    if b.page is None:
        return f"Start {b.title} from the beginning."
    at = f"p. {b.page + 1}"
    if b.chapter and b.chapter.next_start is not None and b.chapter.next_start - b.page <= 2:
        return f"Next in {b.title}: {b.chapter.next_title}, p. {b.chapter.next_start + 1}."
    if b.chapter:
        return f"Next in {b.title}: carry on with {b.chapter.title} from {at}."
    return f"Next in {b.title}: carry on from {at}."


def export(conn: sqlite3.Connection, **kw) -> dict:
    bs = books(conn, **kw)
    cur = current(conn, **kw)
    return {"current": cur.as_dict() if cur else None, "next_line": next_line(cur) if cur else None,
            "books": [b.as_dict() for b in bs]}


def dumps(conn: sqlite3.Connection, **kw) -> str:
    return json.dumps(export(conn, **kw), ensure_ascii=False)


# ---------------------------------------------------------------------------------------------
# his changes

class ShelfError(ValueError):
    pass


def _find(conn: sqlite3.Connection, book: int | str) -> int:
    if isinstance(book, int) or str(book).isdigit():
        r = conn.execute("SELECT id FROM shelf WHERE id=?", (int(book),)).fetchone()
    else:
        q = _norm(str(book))
        r = next(((i,) for i, t in conn.execute("SELECT id, title FROM shelf") if q and q in _norm(t)), None)
    if not r:
        raise ShelfError(f"no book {book!r} on the shelf")
    return r[0]


def set_(conn: sqlite3.Connection, action: str, book: int | str | None = None, *, title: str | None = None,
         author: str | None = None, source: str | None = None, state: str | None = None,
         rank: int | None = None, page: int | None = None, note: str | None = None) -> str:
    """add | state | rank | page | note. A page he sets wins over the tablet's from then on."""
    ensure(conn)
    now = _now()
    if action == "add":
        if not title:
            raise ShelfError("add needs a title")
        if any(_norm(t) == _norm(title) for (t,) in conn.execute("SELECT title FROM shelf")):
            raise ShelfError(f"{title!r} is already on the shelf")
        with conn:
            conn.execute("INSERT INTO shelf(title, author, source, note, rank, added_at, updated_at) VALUES (?,?,?,?,?,?,?)",
                         (title, author, source or "he added it", note, rank if rank is not None else 100, now, now))
        return f"added {title!r} to the shelf as next"
    if book is None:
        raise ShelfError(f"{action} needs a book")
    sid = _find(conn, book)
    name = conn.execute("SELECT title FROM shelf WHERE id=?", (sid,)).fetchone()[0]
    if action == "state":
        if state not in STATES:
            raise ShelfError(f"state is one of {', '.join(STATES)}")
        with conn:
            conn.execute("UPDATE shelf SET state=?, updated_at=? WHERE id=?", (state, now, sid))
        return f"{name}: {state}"
    if action == "rank":
        if rank is None:
            raise ShelfError("rank needs a number")
        with conn:
            conn.execute("UPDATE shelf SET rank=?, updated_at=? WHERE id=?", (rank, now, sid))
        return f"{name}: rank {rank}"
    if action == "page":
        if page is None or page < 1:
            raise ShelfError("page is 1 or more")
        with conn:
            conn.execute("UPDATE shelf SET page=?, position_from='set', updated_at=? WHERE id=?", (page - 1, now, sid))
        return f"{name}: at p. {page}"
    if action == "note":
        with conn:
            conn.execute("UPDATE shelf SET note=?, updated_at=? WHERE id=?", (note, now, sid))
        return f"{name}: noted"
    raise ShelfError("action is add, state, rank, page or note")
