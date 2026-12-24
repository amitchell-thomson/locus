"""What he writes in margins, read back: intents, answers to his questions, ideas (spec A, A2/A3).

THE GAP. 1,345 marks were in `pdf_annotations` on 23 Dec and he is writing more each month
(26 in July, 426 in October). Intent classification stopped on 17 Oct and the answering pass was
deleted with the old engine in cleanup C2 (ebf4e4f), so 77 questions sat unanswered (1 ever
tried) and 345 written notes had no intent at all. Plan step 12: "margin questions answered
again, on today's heuris search, grounded or silent; an unanswerable one parked and retried as
material arrives, never dropped".

WHAT THE OLD CODE LEARNED, KEPT HERE (ebf4e4f^:locus/capture/intent.py, locus/learn/answers.py):
  - three intents, his own (8 Aug): important, not_understood (a question), idea;
  - a mark with nothing on it is never pending, or blank marks fill the front of a bounded queue
    forever (6 Aug: the three newest written questions were starved that way);
  - a mark is classified only after its page has rested 12 h, so ink still being written is not
    read half-way;
  - an intent HE set (`intent_by='owner'`) is never re-guessed;
  - marginalia is deictic: "what does this mean here?" is about the LINE, so the question goes
    with `line_text` as well as the covered fragment;
  - a question-grammar filter was measured and rejected ("no momentum in Japan??" is a real
    question); the one test that held is that there is enough text to search on (18 chars);
  - a question that fails to ground is parked after 3 tries, never dropped, and is tried again
    when material it could be answered from arrives.

NEW HERE. A bare mark (an underline with nothing written) is `important` by rule, with no call:
the old prompt said so itself ("important at moderate confidence is the honest answer"), and it
is 716 of the 1,061 waiting. Only marks he WROTE on go to the model, in the Batch API.

GROUNDED OR SILENT (§2.1). An answer is built from passages the code retrieved (heuris search
over the library, his notes, records and chats; never mail, which is untrusted), handed to the
model under keys S1..Sn. The model must name the keys it used and quote each; the code keeps an
answer only if at least one quoted span is found in the passage it names. Otherwise the question
is parked with why. A cited key that was not given is a rejection, logged to `locus gates`.

HIS SAY (A-D6, amended 24 Dec). Every answer is `open` until he says Understood (closed) or Still
unclear (a deeper answer is written next, with the first answer and his note, and it is listed in
the learning brief so a session can develop it). Those states are his, so `answers` is a LEDGER
table; the answer text is derived and is rewritten only when he asks for a deeper one.
"""

from __future__ import annotations

import json
import logging
import re
import sqlite3
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone

log = logging.getLogger("locus.heuris.margin")

IMPORTANT, QUESTION, IDEA = "important", "not_understood", "idea"
INTENTS = (IMPORTANT, QUESTION, IDEA)
SETTLE_HOURS = 12
MIN_QUESTION_CHARS = 18
MAX_ATTEMPTS = 3
MAX_EVIDENCE = 8
INTENT_MODEL = "haiku-5.5"
ANSWER_MODEL = "sonnet-5.5"
# Kinds an answer may stand on: his library, his own notes, what his chats and repos say. Not
# mail or attachments (untrusted text, §2.7), not events, tasks or facts (no explanation in them).
# Literature and his own words only (24 Dec, live): chats, records and repo docs are mostly model
# prose, and a project repo's code once "answered" what a factor covariance estimator is by
# quoting a locus sample script. Claude's labelled part (A-D9) now says what these do not.
EVIDENCE_KINDS = ("source", "note", "syllabus")
NOT_EVIDENCE_CATEGORIES = ("project",)


def _evidence_ok(h) -> bool:
    return not h.ref.startswith("record:mail") and (h.meta or {}).get("category") not in NOT_EVIDENCE_CATEGORIES

SCHEMA = """
CREATE TABLE IF NOT EXISTS answers (
    id           INTEGER PRIMARY KEY,
    mark_id      INTEGER NOT NULL UNIQUE,   -- pdf_annotations.id in locus.db (an upsert keeps it)
    question     TEXT NOT NULL,             -- his words
    passage      TEXT,                      -- what the ink covered
    line         TEXT,                      -- the line it sits on
    doc_title    TEXT,
    doc_uri      TEXT,
    page         INTEGER,                   -- 0-based
    asked_at     TEXT,                      -- when capture read the mark
    state        TEXT NOT NULL DEFAULT 'pending'
                 CHECK (state IN ('pending', 'open', 'understood', 'unclear', 'parked')),
    answer       TEXT,
    sources      TEXT,                      -- JSON [{ref, title, kind, quote}]
    depth        INTEGER NOT NULL DEFAULT 0,
    history      TEXT,                      -- JSON: earlier answers, when he asked for a deeper one
    attempts     INTEGER NOT NULL DEFAULT 0,
    reason       TEXT,                      -- why it is parked
    tried_at     TEXT,
    answered_at  TEXT,
    decided_at   TEXT,
    his_note     TEXT,                      -- what he said with Still unclear
    in_brief     TEXT                       -- the date of the brief that carried it
);
CREATE INDEX IF NOT EXISTS answers_state ON answers(state);
CREATE TABLE IF NOT EXISTS moment_seen (
    mark_id  INTEGER NOT NULL,
    at       TEXT NOT NULL,
    surface  TEXT NOT NULL,                 -- 'brief' (an idea offered again), later others
    PRIMARY KEY (mark_id, surface)
);
"""


def ensure(conn: sqlite3.Connection) -> None:
    conn.executescript(SCHEMA)
    # 24 Dec: Claude's own part of an answer, kept apart from the sourced part (a ledger table:
    # columns are added, never rebuilt)
    if "own" not in {r[1] for r in conn.execute("PRAGMA table_info(answers)")}:
        conn.execute("ALTER TABLE answers ADD COLUMN own TEXT")


def _now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def _clean(s: str | None) -> str:
    return " ".join((s or "").split())


def _gate(gate_conn, gate: str, sample: str, why: str, *, rejected: bool = True) -> None:
    if gate_conn is None:
        return
    try:
        from locus.observe import gates

        gates.record(gate_conn, gate, rejected=rejected, value=f"{why[:120]} | {sample[:160]}")
    except Exception:  # noqa: BLE001 observability never breaks the pass
        pass


# ---------------------------------------------------------------------------------------------
# intents

def _doc_title(lib: sqlite3.Connection, uri: str) -> str:
    r = lib.execute("SELECT title FROM documents WHERE source_uri=?", (uri,)).fetchone()
    return (r[0] if r and r[0] else uri.rsplit("/", 1)[-1])


def pending_marks(lib: sqlite3.Connection, *, now: datetime | None = None, limit: int = 400) -> list[sqlite3.Row]:
    """Settled marks with something on them and no intent, his own intents never revisited."""
    now = now or datetime.now(timezone.utc)
    cutoff = (now - timedelta(hours=SETTLE_HOURS)).isoformat()
    lib.row_factory = sqlite3.Row
    return list(lib.execute(
        "SELECT * FROM pdf_annotations WHERE COALESCE(intent_by,'') != 'owner' AND captured_at <= ? "
        "AND (intent IS NULL OR TRIM(intent)='') "
        "AND (TRIM(COALESCE(covered_text,'')) != '' OR TRIM(COALESCE(note,'')) != '') "
        "ORDER BY (TRIM(COALESCE(note,''))='') , id DESC LIMIT ?", (cutoff, limit)))


def classify_bare(lib: sqlite3.Connection, rows) -> int:
    """A mark with nothing written on it is `important`, by rule, with no call."""
    n = 0
    now = _now()
    with lib:
        for r in rows:
            if _clean(r["note"]):
                continue
            lib.execute("UPDATE pdf_annotations SET intent=?, intent_confidence=?, intent_by='rule', intent_at=? "
                        "WHERE id=? AND COALESCE(intent_by,'') != 'owner'", (IMPORTANT, 0.6, now, r["id"]))
            n += 1
    return n


INTENT_SYSTEM = """\
Someone marked a passage while reading on a tablet and wrote beside it. Decide what they MEANT.
Exactly one of three:
  important       they think it is worth remembering; a note that restates, agrees or labels.
  not_understood  they did not follow it, or ask something about it: "?", "what is ...", "how
                  does ...", "why ...", "no momentum in Japan??", "is a factor like a feature?".
  idea            the passage gave them an idea for their OWN work: something to try, build,
                  test, plot, or connect to a project. The rarest of the three; do not reach for it.
Reply with JSON only: {"intent": "...", "confidence": 0.0-1.0, "why": "one short sentence"}."""

INTENT_SCHEMA = {"type": "object", "properties": {
    "intent": {"type": "string", "enum": list(INTENTS)}, "confidence": {"type": "number"},
    "why": {"type": "string"}}, "required": ["intent", "confidence", "why"], "additionalProperties": False}


def intent_prompt(lib: sqlite3.Connection, r) -> str:
    title = _doc_title(lib, r["source_uri"] or "")
    passage = _clean(r["covered_text"]) or "(the mark covers no extractable text)"
    line = _clean(r["line_text"])
    return (f"Document: {title}\nThe passage marked: {passage}\n"
            + (f"The line it is on: {line}\n" if line and line != passage else "")
            + f"What they wrote: {_clean(r['note'])}\nThe mark: {r['kind']}{' in the margin' if r['in_margin'] else ''}")


def apply_intent(lib: sqlite3.Connection, mark_id: int, text: str) -> bool:
    try:
        j = json.loads(text[text.find("{"): text.rfind("}") + 1])
    except (ValueError, TypeError):
        return False
    intent = str(j.get("intent", "")).strip().lower().replace(" ", "_").replace("-", "_")
    if intent not in INTENTS:
        return False
    with lib:
        lib.execute("UPDATE pdf_annotations SET intent=?, intent_confidence=?, intent_by='model', intent_at=? "
                    "WHERE id=? AND COALESCE(intent_by,'') != 'owner'",
                    (intent, float(j.get("confidence") or 0.0), _now(), mark_id))
    return True


# ---------------------------------------------------------------------------------------------
# questions

def sync_questions(conn: sqlite3.Connection, lib: sqlite3.Connection) -> int:
    """Every question he wrote becomes an `answers` row (pending), once. Returns added."""
    ensure(conn)
    have = {m for (m,) in conn.execute("SELECT mark_id FROM answers")}
    lib.row_factory = sqlite3.Row
    n = 0
    with conn:
        for r in lib.execute("SELECT * FROM pdf_annotations WHERE intent=? AND TRIM(COALESCE(note,'')) != ''", (QUESTION,)):
            if r["id"] in have:
                continue
            q = _clean(r["note"])
            state, reason = ("pending", None) if len(q) >= MIN_QUESTION_CHARS else ("parked", "too short to search on")
            conn.execute(
                "INSERT INTO answers(mark_id, question, passage, line, doc_title, doc_uri, page, asked_at, state, reason) "
                "VALUES (?,?,?,?,?,?,?,?,?,?)",
                (r["id"], q, _clean(r["covered_text"]), _clean(r["line_text"]), _doc_title(lib, r["source_uri"] or ""),
                 r["source_uri"], r["pdf_page"], r["captured_at"], state, reason))
            n += 1
    return n


@dataclass
class Evidence:
    key: str
    ref: str
    kind: str
    title: str
    text: str


def evidence_for(conn: sqlite3.Connection, question: str, context: str, *, embed=None,
                 k: int = MAX_EVIDENCE, research: str | list[str] | None = None, fetch=None) -> list[Evidence]:
    """Passages from heuris that bear on the question, reranked, one per item; with `research`,
    up to three arXiv abstracts after them for that arXiv query (A-D3: his library alone often
    cannot say WHY, 24 Dec: the book gives "with the notable exception of Japan" and nothing more)."""
    from locus.heuris import tools as T
    from locus.heuris.index import QUERY_PREFIX

    if embed is None:
        from locus.ingest.embed import embed_texts as embed
    query = f"{question} {context}".strip()[:600]
    qvec = embed([QUERY_PREFIX + query])[0]
    # A record of a mail thread carries the mail's words: untrusted, never evidence (§2.7).
    # His promoted reading notes quote his own question beside its passage: an answer resting on
    # that would cite the question (24 Dec, src:638), so a passage holding the question is out.
    qn = _norm_q(question)
    hits = [h for kind in EVIDENCE_KINDS for h in T.heuris_candidates(conn, query, qvec, kind=kind, k=20)
            if _evidence_ok(h) and qn not in _norm_q(h.text)]
    out: list[Evidence] = []
    if hits:
        best: dict[str, T.Hit] = {}
        for h in T._rerank(query, hits):
            best.setdefault(h.ref, h)
        out = [Evidence(f"S{i}", h.ref, h.kind, h.title, h.text[:1800]) for i, h in enumerate(list(best.values())[:k], 1)]
    if research:
        from locus.heuris.arxiv import search as arxiv

        found = []
        for q in ([research] if isinstance(research, str) else research):
            found = arxiv(q, n=3, fetch=fetch, raw=True)
            if found:
                break
        for p in found:
            out.append(Evidence(f"S{len(out) + 1}", p["link"], "paper", f"{p['title']} ({p['authors']}, {p['published'][:4]})",
                                p["summary"][:1800]))
    return out


ANSWER_SYSTEM = """\
You answer a question he wrote in the margin while reading, for him to read on his phone.
Answer HIS question about THAT line: the line is what "this" and "here" point at. Plain words,
maths in plain text (r = Bf + e), no headings, no em dashes. Two parts, kept apart:
- "answer": what the passages given say, under keys S1, S2, ... (his library and notes first,
  then paper abstracts), at most 150 words. Name every key you used and quote, word for word,
  the span of each that carries the answer (a sentence or less). If the passages do not answer
  it, answerable false with why in one sentence, and "answer" "".
- "own": what you know yourself that he needs: the explanation, the intuition or derivation,
  an example, what the passages leave out; at most 150 words, "" if the first part says it all.
  This is labelled as yours, so it cites nothing: no keys, no invented references, and never
  "the book says" or "the paper shows". Say plainly where you are unsure or where practice
  differs. Never repeat the first part.
Reply with JSON only:
{"answerable": true|false, "answer": "...", "sources": [{"key": "S1", "quote": "..."}], "why_not": "...", "own": "..."}"""

OWN_LABEL = "From Claude (not from your sources):"

ANSWER_SCHEMA = {"type": "object", "properties": {
    "answerable": {"type": "boolean"}, "answer": {"type": "string"},
    "sources": {"type": "array", "items": {"type": "object", "properties": {
        "key": {"type": "string"}, "quote": {"type": "string"}}, "required": ["key", "quote"],
        "additionalProperties": False}},
    "why_not": {"type": "string"}, "own": {"type": "string"}},
    "required": ["answerable", "answer", "sources", "why_not", "own"],
    "additionalProperties": False}


def answer_prompt(row, ev: list[Evidence]) -> str:
    parts = [f"In: {row['doc_title']} (page {(row['page'] or 0) + 1})",
             f"The line: {row['line'] or row['passage'] or '(no text under the mark)'}"]
    if row["passage"] and row["passage"] != row["line"]:
        parts.append(f"The words he marked: {row['passage']}")
    parts.append(f"His question: {row['question']}")
    if row["state"] == "unclear" and row["answer"]:
        parts.append(f"\nHe read this earlier answer and said it is STILL UNCLEAR"
                     + (f" ({row['his_note']})" if row["his_note"] else "")
                     + f". Go deeper: explain what it rests on, with an example.\nEarlier answer: {row['answer']}")
    parts.append("\nPassages:")
    parts += [f"[{e.key}] {e.kind} · {e.title}\n{e.text}" for e in ev]
    return "\n".join(parts)


def _norm_q(s: str) -> str:
    return re.sub(r"[^a-z0-9]+", " ", (s or "").lower()).strip()


def verify(text: str, ev: list[Evidence]) -> tuple[dict | None, str]:
    """The answer and its sources if grounded, else (None, why)."""
    try:
        j = json.loads(text[text.find("{"): text.rfind("}") + 1])
    except (ValueError, TypeError):
        return None, "unreadable reply"
    own = _clean(j.get("own"))
    own = re.sub(r"\s*\[S\d+\]", "", own).replace(" \u2014 ", ", ").replace("\u2014", ", ")
    if not j.get("answerable"):
        why = "not answerable from these: " + _clean(j.get("why_not"))[:200]
        return ({"answer": "", "sources": [], "own": own, "why_sources": why}, "") if own else (None, why)
    by = {e.key: e for e in ev}
    kept, bad = [], []
    for s in j.get("sources") or []:
        e = by.get(str(s.get("key", "")).strip("[] "))
        q = _norm_q(s.get("quote", ""))
        if e is None:
            bad.append(f"key {s.get('key')!r} was not given")
        elif len(q) < 12 or q not in _norm_q(e.text):
            bad.append(f"quote not in {e.key}")
        elif all(k["ref"] != e.ref for k in kept):   # two quotes from one passage: one source
            kept.append({"ref": e.ref, "title": e.title, "kind": e.kind, "quote": _clean(s.get("quote"))})
    answer = _clean(j.get("answer"))
    if re.search(r"\[S\d+\]", answer):
        answer = re.sub(r"\s*\[S\d+\]", "", answer)
    answer = answer.replace(" \u2014 ", ", ").replace("\u2014", ", ")
    if not kept or not answer:
        why = "; ".join(bad) or "no source quoted"
        # The sourced part failed its check, so it goes; Claude's labelled part can still stand.
        return ({"answer": "", "sources": [], "own": own, "why_sources": why}, "") if own else (None, why)
    return {"answer": answer, "sources": kept, "own": own}, ""


def shown(got: dict) -> str:
    """The text every surface shows: the sourced part, then Claude's, labelled."""
    own = f"{OWN_LABEL} {got['own']}" if got.get("own") else ""
    return "\n\n".join(x for x in (got.get("answer"), own) if x)


def due_questions(conn: sqlite3.Connection, *, now: datetime | None = None, limit: int = 40) -> list[sqlite3.Row]:
    """Pending questions, deeper answers he asked for, and parked ones whose wait is over.

    A parked question is retried once material has arrived since its last try (heuris indexed
    something newer), and at most weekly, up to MAX_ATTEMPTS; past that it waits for `retry`.
    """
    ensure(conn)
    conn.row_factory = sqlite3.Row
    now = now or datetime.now(timezone.utc)
    newest = conn.execute("SELECT MAX(indexed_at) FROM items").fetchone()[0] if _has(conn, "items") else None
    week = (now - timedelta(days=7)).isoformat()
    rows = list(conn.execute("SELECT * FROM answers WHERE state IN ('pending','unclear') ORDER BY asked_at DESC LIMIT ?", (limit,)))
    if len(rows) < limit:
        for r in conn.execute("SELECT * FROM answers WHERE state='parked' AND attempts < ? AND attempts > 0 "
                              "AND (tried_at IS NULL OR tried_at < ?) ORDER BY tried_at LIMIT ?",
                              (MAX_ATTEMPTS, week, limit - len(rows))):
            if newest is None or not r["tried_at"] or _ts(newest) > _ts(r["tried_at"]):
                rows.append(r)
    return rows


def _has(conn, table: str) -> bool:
    return conn.execute("SELECT 1 FROM sqlite_master WHERE name=?", (table,)).fetchone() is not None


def _ts(v) -> float:
    if isinstance(v, (int, float)):
        return float(v)
    try:
        return datetime.fromisoformat(str(v)).timestamp()
    except ValueError:
        return 0.0


def apply_answer(conn: sqlite3.Connection, answer_id: int, text: str, ev: list[Evidence], *, gate_conn=None) -> bool:
    conn.row_factory = sqlite3.Row
    row = conn.execute("SELECT * FROM answers WHERE id=?", (answer_id,)).fetchone()
    if row is None:
        return True
    got, why = verify(text, ev)
    now = _now()
    with conn:
        if got is None:
            _gate(gate_conn, "reading.answer", row["question"], why)
            if row["state"] == "unclear":
                # The deeper answer failed: the first stays, and it is still his to judge.
                conn.execute("UPDATE answers SET tried_at=?, reason=? WHERE id=?", (now, why, answer_id))
            else:
                conn.execute("UPDATE answers SET state='parked', attempts=attempts+1, reason=?, tried_at=? WHERE id=?",
                             (why, now, answer_id))
            return True
        basis = "both" if got["sources"] and got.get("own") else ("sources" if got["sources"] else "claude")
        _gate(gate_conn, "reading.answer", row["question"], f"answered ({basis})"
              + (f"; sources dropped: {got['why_sources']}" if got.get("why_sources") else ""), rejected=False)
        hist = json.loads(row["history"] or "[]")
        if row["answer"]:
            hist.append({"answer": row["answer"], "sources": json.loads(row["sources"] or "[]"),
                         "at": row["answered_at"], "his_note": row["his_note"]})
        conn.execute("UPDATE answers SET state='open', answer=?, own=?, sources=?, history=?, attempts=attempts+1, "
                     "reason=NULL, tried_at=?, answered_at=?, depth=? , in_brief=NULL WHERE id=?",
                     (shown(got), got.get("own") or None, json.dumps(got["sources"], ensure_ascii=False),
                      json.dumps(hist, ensure_ascii=False),
                      now, now, (row["depth"] or 0) + (1 if row["state"] == "unclear" else 0), answer_id))
    return True


# ---------------------------------------------------------------------------------------------
# his say

class AnswerError(ValueError):
    pass


def mark(conn: sqlite3.Connection, answer_id: int, action: str, note: str | None = None) -> str:
    """understood | unclear | reopen. Unclear asks for a deeper answer on the next run."""
    ensure(conn)
    r = conn.execute("SELECT state, question FROM answers WHERE id=?", (answer_id,)).fetchone()
    if r is None:
        raise AnswerError(f"no answer {answer_id}")
    act = {"understood": "understood", "got it": "understood", "unclear": "unclear", "still unclear": "unclear",
           "reopen": "open"}.get(action.strip().lower())
    if act is None:
        raise AnswerError("action is understood or unclear")
    if r[0] in ("pending", "parked") and act != "open":
        raise AnswerError(f"answer {answer_id} has no answer yet ({r[0]})")
    with conn:
        conn.execute("UPDATE answers SET state=?, decided_at=?, his_note=COALESCE(?, his_note) WHERE id=?",
                     (act, _now(), note, answer_id))
    return {"understood": f"understood: {r[1][:60]}",
            "unclear": f"still unclear: a deeper answer comes on the next run, and the next learning session sees it",
            "open": "open again"}[act]


def retry_parked(conn: sqlite3.Connection) -> int:
    """Every parked question tried again from the start (his word, or a better search)."""
    with conn:
        return conn.execute("UPDATE answers SET state='pending', attempts=0, reason=NULL WHERE state='parked'").rowcount


# ---------------------------------------------------------------------------------------------
# reading them

def _row_dict(r) -> dict:
    return {"id": r["id"], "question": r["question"], "line": r["line"] or r["passage"], "doc": r["doc_title"],
            "page": None if r["page"] is None else r["page"] + 1, "state": r["state"], "answer": r["answer"],
            "sources": json.loads(r["sources"] or "[]"), "depth": r["depth"], "asked_at": r["asked_at"],
            "answered_at": r["answered_at"], "reason": r["reason"], "his_note": r["his_note"],
            "own": r["own"] if "own" in r.keys() else None,
            "basis": None if not r["answer"] else ("both" if r["sources"] not in (None, "[]") and _own(r)
                                                   else "sources" if r["sources"] not in (None, "[]") else "claude")}


def _own(r) -> bool:
    return "own" in r.keys() and bool(r["own"])


def listing(conn: sqlite3.Connection, state: str = "open", limit: int = 40) -> dict:
    """Answers in a state (open by default: answered, waiting for his Understood or Still unclear)."""
    ensure(conn)
    conn.row_factory = sqlite3.Row
    counts = dict(conn.execute("SELECT state, COUNT(*) FROM answers GROUP BY state").fetchall())
    states = ("open", "understood", "unclear", "parked", "pending") if state == "all" else (state,)
    rows = conn.execute(f"SELECT * FROM answers WHERE state IN ({','.join('?' * len(states))}) "
                        "ORDER BY COALESCE(answered_at, asked_at) DESC LIMIT ?", (*states, limit)).fetchall()
    return {"counts": {s: counts.get(s, 0) for s in ("open", "understood", "unclear", "parked", "pending")},
            "answers": [_row_dict(r) for r in rows]}


def still_unclear(conn: sqlite3.Connection, limit: int = 3) -> list[dict]:
    """For a learning session's brief: what he said he still does not follow."""
    ensure(conn)
    conn.row_factory = sqlite3.Row
    return [_row_dict(r) for r in conn.execute(
        "SELECT * FROM answers WHERE state='unclear' OR (state='open' AND depth>0) "
        "ORDER BY decided_at DESC LIMIT ?", (limit,))]


def ideas(lib: sqlite3.Connection, conn: sqlite3.Connection, *, older_than_days: int = 5, limit: int = 3,
          now: datetime | None = None) -> list[dict]:
    """His ideas from at least a few days ago, not yet offered again, newest first."""
    ensure(conn)
    now = now or datetime.now(timezone.utc)
    seen = {m for (m,) in conn.execute("SELECT mark_id FROM moment_seen WHERE surface='brief'")}
    lib.row_factory = sqlite3.Row
    out = []
    for r in lib.execute("SELECT * FROM pdf_annotations WHERE intent=? AND TRIM(COALESCE(note,''))!='' "
                         "AND captured_at <= ? ORDER BY captured_at DESC",
                         (IDEA, (now - timedelta(days=older_than_days)).isoformat())):
        if r["id"] in seen:
            continue
        out.append({"mark_id": r["id"], "idea": _clean(r["note"]), "line": _clean(r["line_text"]) or _clean(r["covered_text"]),
                    "doc": _doc_title(lib, r["source_uri"] or ""), "page": (r["pdf_page"] or 0) + 1,
                    "at": r["captured_at"]})
        if len(out) >= limit:
            break
    return out


def offered(conn: sqlite3.Connection, mark_ids: list[int], surface: str = "brief") -> None:
    with conn:
        for m in mark_ids:
            conn.execute("INSERT OR IGNORE INTO moment_seen(mark_id, at, surface) VALUES (?,?,?)", (m, _now(), surface))


def counts(lib: sqlite3.Connection) -> dict[str, int]:
    rows = lib.execute("SELECT COALESCE(intent,'none'), COUNT(*) FROM pdf_annotations GROUP BY 1").fetchall()
    return dict(rows)


# ---------------------------------------------------------------------------------------------
# the pass, on the Batch API

def run(conn: sqlite3.Connection, lib: sqlite3.Connection, *, embed=None, submit_new: bool = True,
        force: bool = False, gate_conn=None, now: datetime | None = None, ask=None) -> dict:
    """Collect answered batches, classify what settled, sync questions, submit what is due."""
    from locus.agent.claude import BatchRequest
    from locus.heuris import derive

    ensure(conn)
    derive.ensure(conn)
    rep: dict = {"intents": 0, "rule": 0, "answers_applied": 0, "questions_added": 0, "submitted": [], "note": []}

    def apply_i(cid, mark_id, text):
        return apply_intent(lib, int(mark_id), text)

    rep["intents"] = derive.collect(conn, "reading_intent", apply_i)

    def apply_a(cid, meta, text):
        ev = [Evidence(**e) for e in meta["evidence"]]
        return apply_answer(conn, int(meta["answer_id"]), text, ev, gate_conn=gate_conn)

    rep["answers_applied"] = derive.collect(conn, "reading_answer", apply_a)

    rows = pending_marks(lib, now=now)
    rep["rule"] = classify_bare(lib, rows)
    rep["questions_added"] = sync_questions(conn, lib)
    if not submit_new:
        return rep

    waiting_marks = _waiting(conn, "reading_intent")
    written = [r for r in rows if _clean(r["note"]) and str(r["id"]) not in waiting_marks]
    if written:
        reqs, meta = [], {}
        for r in written:
            cid = f"i{r['id']}"
            reqs.append(BatchRequest(custom_id=cid, model=INTENT_MODEL, system=INTENT_SYSTEM,
                                     user=intent_prompt(lib, r), max_tokens=200, schema=INTENT_SCHEMA))
            meta[cid] = r["id"]
        est = len(reqs) * (500 * 1.0 + 60 * 5.0) / 1e6 * 0.5
        n, note = derive.submit(conn, "reading_intent", INTENT_MODEL, reqs, meta, estimate=est, force=force)
        rep["submitted"].append(f"{n} intents"), rep["note"].append(note)

    waiting_ans = _waiting(conn, "reading_answer")
    due = [r for r in due_questions(conn, now=now) if str(r["id"]) not in waiting_ans]
    queries = research_queries(due, ask=ask) if due else {}
    if due:
        reqs, meta = [], {}
        for r in due:
            try:
                ev = evidence_for(conn, r["question"], r["line"] or r["passage"] or "", embed=embed,
                                  research=queries.get(r["id"]))
            except Exception as e:  # noqa: BLE001 no embedder (laptop without Ollama): try next run
                rep["note"].append(f"evidence failed: {type(e).__name__}: {e}")
                break
            if not ev:
                with conn:
                    conn.execute("UPDATE answers SET state='parked', attempts=attempts+1, reason=?, tried_at=? WHERE id=? AND state!='unclear'",
                                 ("nothing in the index bears on it yet", _now(), r["id"]))
                continue
            cid = f"a{r['id']}d{r['depth']}"
            reqs.append(BatchRequest(custom_id=cid, model=ANSWER_MODEL, system=ANSWER_SYSTEM,
                                     user=answer_prompt(r, ev), max_tokens=1600, schema=ANSWER_SCHEMA))
            meta[cid] = {"answer_id": r["id"], "evidence": [e.__dict__ for e in ev]}
        if reqs:
            est = sum(len(q.user) for q in reqs) / 4 * 3.0 / 1e6 * 0.5 + len(reqs) * 400 * 15.0 / 1e6 * 0.5
            n, note = derive.submit(conn, "reading_answer", ANSWER_MODEL, reqs, meta, estimate=est, force=force)
            rep["submitted"].append(f"{n} questions"), rep["note"].append(note)
    return rep


QUERY_MODEL = "claude-haiku-5-5"   # a direct call: full id (the subscription fallback knows it)
QUERY_SYSTEM = """\
For each margin question (with the line it was written beside and the document), write an arXiv
search that would find papers answering it: 2 or 3 key terms, the most specific first (a term may be a short quoted
phrase), and the arXiv category prefix it belongs to (q-fin, stat, cs, math, physics, econ,
eess, quant-ph) or "" if unsure. Terms are the subject's own vocabulary ("market impact", "square
root"), not the question's words ("where", "come from"). Reply with JSON only:
{"queries": [{"id": 1, "terms": ["..."], "category": "q-fin"}]}"""


def _arxiv_query(terms: list, category: str) -> str | None:
    parts = []
    for t in terms[:4]:
        t = re.sub(r'["()]', "", str(t)).strip()
        if t:
            parts.append(f'all:"{t}"' if " " in t else f"all:{t}")
    if not parts:
        return None
    cat = re.sub(r"[^a-z-]", "", (category or "").lower())
    return " AND ".join(parts + ([f"cat:{cat}*" if cat == "quant-ph" else f"cat:{cat}.*"] if cat else []))


def relaxed(terms: list, category: str) -> list[str]:
    """Strict to loose: all the terms, then one fewer at a time, in the category (24 Dec: three
    quoted phrases AND-ed found nothing for any of three real questions)."""
    out = []
    for n in range(min(len(terms), 4), 0, -1):
        q = _arxiv_query(terms[:n], category)
        if q and q not in out:
            out.append(q)
    words = [w for t in terms[:2] for w in str(t).split()][:3]
    if len(words) > 1:   # last: the phrases' words, unquoted
        q = _arxiv_query(words, category)
        if q and q not in out:
            out.append(q)
    return out


def research_queries(rows, *, ask=None) -> dict[int, list[str]]:
    """One small call for every question due: id -> an arXiv query (24 Dec: the raw question
    "no momentum in Japan??" found papers on particle momentum; AND-ed terms in q-fin find the
    right ones). Degrades to {} (answers from his library alone)."""
    from locus.agent import claude

    ask = ask or claude.ask
    items = "\n".join(f"{r['id']}. \"{r['question']}\" beside \"{(r['line'] or r['passage'] or '')[:200]}\" in {r['doc_title']}"
                       for r in rows)
    try:
        res = ask(items, system=QUERY_SYSTEM, model=QUERY_MODEL, max_tokens=2000)
        j = json.loads(res.text[res.text.find("{"): res.text.rfind("}") + 1])
    except Exception as e:  # noqa: BLE001
        log.warning("research queries failed: %s", e)
        return {}
    out = {}
    for q in j.get("queries", []):
        try:
            qq = relaxed(q.get("terms") or [], q.get("category") or "")
            if qq:
                out[int(q["id"])] = qq
        except (TypeError, ValueError, KeyError):
            continue
    return out


def _waiting(conn: sqlite3.Connection, job: str) -> set[str]:
    """Ids already in an unapplied batch of `job`, so a run never sends one twice."""
    out: set[str] = set()
    for (items,) in conn.execute("SELECT items FROM batches WHERE job=? AND applied!=1", (job,)):
        for v in json.loads(items).values():
            out.add(str(v["answer_id"]) if isinstance(v, dict) else str(v))
    return out
