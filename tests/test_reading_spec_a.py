"""Spec A: the reading shelf, margin answers and the evening brief. Model-free: fake calls."""

from __future__ import annotations

import asyncio
import json
import sqlite3
from datetime import date, datetime, timedelta, timezone
from types import SimpleNamespace

import pytest

from locus.capture.device import DeviceDoc, Placement, Registry, parse_tree, place
from locus.heuris import db as hdb
from locus.heuris import margin as M
from locus.heuris import reading_brief as B
from locus.heuris import shelf as S

LIB_SCHEMA = """
CREATE TABLE documents (id INTEGER PRIMARY KEY, content_hash TEXT, source_uri TEXT, raw_path TEXT, title TEXT);
CREATE TABLE pdf_annotations (id INTEGER PRIMARY KEY, source_uri TEXT, doc_uuid TEXT, pdf_page INTEGER, kind TEXT,
  bbox_key TEXT, covered_text TEXT, line_text TEXT, in_margin INTEGER, note TEXT, captured_at TEXT,
  intent TEXT, intent_confidence REAL, intent_by TEXT, intent_at TEXT);
CREATE TABLE gate_log (id INTEGER PRIMARY KEY, gate TEXT, day TEXT, passed INTEGER, rejected INTEGER, samples TEXT);
"""

OLD = "2026-12-01T10:00:00+00:00"


def _lib():
    c = sqlite3.connect(":memory:")
    c.row_factory = sqlite3.Row
    c.executescript(LIB_SCHEMA)
    c.execute("INSERT INTO documents VALUES (1,'hash-apm','/lib/apm.pdf','apm.pdf','Advanced Portfolio Management')")
    return c


def _mark(lib, i, *, note=None, covered="a passage", line="the line it is on", page=3, intent=None, by=None,
          uuid="u-apm", uri="/lib/apm.pdf", at=OLD):
    lib.execute("INSERT INTO pdf_annotations(id, source_uri, doc_uuid, pdf_page, kind, bbox_key, covered_text, line_text, "
                "in_margin, note, captured_at, intent, intent_by) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)",
                (i, uri, uuid, page, "underline", f"b{i}", covered, line, 0, note, at, intent, by))


def _conn(tmp_path):
    return hdb.connect(tmp_path / "h.db")


def _doc(name, folders, *, uuid="u-apm", pdf="hash-apm", page=None, opened=None):
    return DeviceDoc(uuid=uuid, name=name, folders=folders, is_notebook=False, pdf_hash=pdf, ink_key="k",
                     ink_pages=1, modified=None, last_opened_page=page, last_opened=opened)


# ---------------------------------------------------------------------------------------------
# the shelf

def test_seed_is_jumps_five_once(tmp_path):
    c = _conn(tmp_path)
    assert S.seed(c) == 5 and S.seed(c) == 0
    titles = [b.title for b in S.books(c)]
    assert "Advanced Portfolio Management" in titles and all(b.state == "next" for b in S.books(c))
    assert all(b.source_ref == S.JUMP_REF for b in S.books(c))


def test_sync_takes_the_furthest_of_opened_and_marked(tmp_path):
    c, lib = _conn(tmp_path), _lib()
    S.seed(c)
    _mark(lib, 1, page=170)
    docs = [_doc("Advanced Portfolio Management", ("Reading", "In-Progress"), page=162, opened="2026-09-25T10:00:00+00:00")]
    out = S.sync(c, docs, lib=lib)
    assert out["added"] == 0 and out["moved"] == 1
    cur = S.current(c, lib=lib)
    assert cur.title == "Advanced Portfolio Management" and cur.page == 170 and cur.position_from == "marks"
    assert cur.in_library and cur.on_tablet and cur.is_book
    # A paper he is reading beside it, opened later, is not "his book".
    S.sync(c, [*docs, _doc("qarray-plus", ("Reading", "In-Progress"), uuid="u-q", pdf="hq", page=11,
                          opened="2026-09-26T10:00:00+00:00")], lib=lib)
    assert S.current(c, lib=lib).title == "Advanced Portfolio Management"
    # His own page wins from then on; the tablet no longer moves it.
    S.set_(c, "page", "portfolio", page=200)
    S.sync(c, docs, lib=lib)
    assert S.current(c).page == 199 and S.current(c).position_from == "set"


def test_a_book_he_moves_to_in_progress_is_added_and_absence_deletes_nothing(tmp_path):
    c = _conn(tmp_path)
    S.sync(c, [_doc("2026-07-31 Can LLMs Execute Parent Orders", ("Reading", "Finished"), uuid="u2", pdf="h2")])
    (b,) = S.books(c)
    assert b.title == "Can LLMs Execute Parent Orders" and b.state == "finished" and b.source == "on your tablet"
    S.sync(c, [])
    assert len(S.books(c)) == 1, "a tablet that under-reports is not read as a deletion"
    S.set_(c, "state", b.id, state="aside")
    S.sync(c, [_doc("2026-07-31 Can LLMs Execute Parent Orders", ("Reading", "Finished"), uuid="u2", pdf="h2")])
    assert S.books(c)[0].state == "aside", "his 'aside' stands over the folder"
    # Proposed and the brief folder are not his choices.
    S.sync(c, [_doc("x", ("Reading", "Proposed"), uuid="u3"), _doc("y", ("Reading", "Digest"), uuid="u4")])
    assert len(S.books(c)) == 1


def test_chapter_and_the_next_line_never_skip_ahead():
    toc = [("Chapter 5 Understand Factors", 86), ("Chapter 6 Use Effective Heuristics for Alpha Sizing", 110)]
    ch = S.chapter_at(toc, 100)
    assert ch.title.startswith("Chapter 5") and ch.next_start == 110
    b = S.Book(1, "APM", None, "", None, "reading", 1, True, True, 100, 300, "opened", None, chapter=ch)
    assert S.next_line(b) == "Next in APM: carry on with Chapter 5 Understand Factors from p. 101."
    b.page = 109
    assert S.next_line(b) == "Next in APM: Chapter 6 Use Effective Heuristics for Alpha Sizing, p. 111."
    assert S.chapter_at(toc, 10) is None


def test_books_he_does_not_own_say_so(tmp_path):
    c = _conn(tmp_path)
    S.seed(c)
    S.link_library(c, _lib())
    bs = {b.title: b for b in S.books(c)}
    assert bs["Advanced Portfolio Management"].in_library
    assert not bs["Expected Returns"].in_library and bs["Expected Returns"].where() == "not in your library"
    with pytest.raises(S.ShelfError):
        S.set_(c, "add", title="expected returns")


# ---------------------------------------------------------------------------------------------
# the tablet

def test_parse_tree_reads_the_last_opened_page():
    tree = {"Docs": [
        {"DocumentID": "f", "Files": [], "Metadata": {"visibleName": "Reading", "type": "CollectionType", "parent": ""}},
        {"DocumentID": "d", "Files": [{"DocumentID": "d.pdf", "Hash": "h"}],
         "Metadata": {"visibleName": "APM", "type": "DocumentType", "parent": "f", "lastModified": "1790441540878",
                      "lastOpened": "1790441539913", "lastOpenedPage": 162}}]}
    (d,) = parse_tree(tree)
    assert d.last_opened_page == 162 and d.last_opened.startswith("2026-09")


def test_a_brief_in_reading_digest_is_read_as_sent():
    reg = Registry({})
    brief = _doc("2026-12-24 Evening brief", ("Reading", "Digest"), pdf="hb")
    assert place(brief, sent_hashes={"hb"}, registry=reg) == Placement("sent")
    proposal = _doc("paper", ("Reading", "Proposed"), pdf="hp")
    assert place(proposal, sent_hashes={"hp"}, registry=reg) == Placement("reading"), \
        "a proposal he moves to In-Progress must still ingest"


# ---------------------------------------------------------------------------------------------
# margins

def test_bare_marks_are_important_by_rule_and_his_intent_stands(tmp_path):
    lib = _lib()
    _mark(lib, 1)                                     # bare underline
    _mark(lib, 2, note="what is a factor covariance estimator")
    _mark(lib, 3, covered="", line="", note=None)     # nothing on it: never pending
    _mark(lib, 4, note="mine", intent="idea", by="owner")
    _mark(lib, 5, note="too new", at=datetime.now(timezone.utc).isoformat())
    rows = M.pending_marks(lib)
    assert [r["id"] for r in rows] == [2, 1], "written first, settled only, blank and his own left out"
    assert M.classify_bare(lib, rows) == 1
    assert tuple(lib.execute("SELECT intent, intent_by FROM pdf_annotations WHERE id=1").fetchone()) == ("important", "rule")
    assert M.apply_intent(lib, 4, '{"intent": "important", "confidence": 0.9, "why": ""}')
    assert lib.execute("SELECT intent FROM pdf_annotations WHERE id=4").fetchone()[0] == "idea"
    assert M.apply_intent(lib, 2, 'sure: {"intent": "not understood", "confidence": 0.8, "why": "a question"}')
    assert lib.execute("SELECT intent FROM pdf_annotations WHERE id=2").fetchone()[0] == "not_understood"
    assert not M.apply_intent(lib, 2, '{"intent": "maybe"}')


def _ev():
    return [M.Evidence("S1", "src:490#s26", "source", "APM 4.1", "A factor model writes returns as r = Bf + e, "
                       "where B holds the loadings and f the factor returns."),
            M.Evidence("S2", "note:x", "note", "his note", "unrelated text about C++ classes")]


def _question(c, lib, note="what is a factor covariance estimator r = Bf + e"):
    _mark(lib, 2, note=note, intent="not_understood")
    M.sync_questions(c, lib)
    return c.execute("SELECT id FROM answers").fetchone()[0]


def test_grounded_or_silent(tmp_path):
    ok = json.dumps({"answerable": True, "answer": "It is the recipe [S1] that estimates the covariance \u2014 from B and f.",
                     "sources": [{"key": "S1", "quote": "writes returns as r = Bf + e"}], "why_not": ""})
    got, why = M.verify(ok, _ev())
    assert why == "" and got["sources"][0]["ref"] == "src:490#s26"
    assert "[S1]" not in got["answer"] and "\u2014" not in got["answer"]
    invented = ok.replace('"key": "S1"', '"key": "S9"')
    assert M.verify(invented, _ev())[0] is None and "was not given" in M.verify(invented, _ev())[1]
    misquoted = ok.replace("writes returns as r = Bf + e", "factors are like features in machine learning")
    assert M.verify(misquoted, _ev())[0] is None
    no = json.dumps({"answerable": False, "answer": "", "sources": [], "why_not": "nothing on Japan"})
    assert "not answerable" in M.verify(no, _ev())[1]


def test_short_notes_park_and_answers_open_then_his_say(tmp_path):
    c, lib = _conn(tmp_path), _lib()
    _mark(lib, 9, note="is this good?", intent="not_understood")
    aid = _question(c, lib)
    states = dict(c.execute("SELECT mark_id, state FROM answers").fetchall())
    assert states == {9: "parked", 2: "pending"}
    assert [r["id"] for r in M.due_questions(c)] == [aid]

    bad = json.dumps({"answerable": False, "answer": "", "sources": [], "why_not": "no"})
    M.apply_answer(c, aid, bad, _ev(), gate_conn=lib)
    r = c.execute("SELECT state, attempts FROM answers WHERE id=?", (aid,)).fetchone()
    assert tuple(r) == ("parked", 1)
    with pytest.raises(M.AnswerError):
        M.mark(c, aid, "understood")

    good = json.dumps({"answerable": True, "answer": "Loadings times factor returns.",
                       "sources": [{"key": "S1", "quote": "where B holds the loadings"}], "why_not": ""})
    M.apply_answer(c, aid, good, _ev())
    e = M.listing(c)
    assert e["counts"]["open"] == 1 and e["answers"][0]["answer"] == "Loadings times factor returns."

    assert "deeper" in M.mark(c, aid, "unclear", note="what is B, physically?")
    assert M.still_unclear(c)[0]["his_note"] == "what is B, physically?"
    (row,) = M.due_questions(c)
    assert "STILL UNCLEAR" in M.answer_prompt(row, _ev()) and "what is B, physically?" in M.answer_prompt(row, _ev())
    deeper = good.replace("Loadings times factor returns.", "B is each stock's exposure to each factor.")
    M.apply_answer(c, aid, deeper, _ev())
    a = M.listing(c)["answers"][0]
    assert a["depth"] == 1 and a["state"] == "open" and a["answer"].startswith("B is")
    assert json.loads(c.execute("SELECT history FROM answers WHERE id=?", (aid,)).fetchone()[0])[0]["answer"].startswith("Loadings")
    M.mark(c, aid, "understood")
    assert M.listing(c)["counts"]["understood"] == 1


def test_a_parked_question_is_tried_again_when_material_arrives(tmp_path):
    c, lib = _conn(tmp_path), _lib()
    aid = _question(c, lib)
    week_ago = (datetime.now(timezone.utc) - timedelta(days=8)).isoformat()
    with c:
        c.execute("UPDATE answers SET state='parked', attempts=1, tried_at=? WHERE id=?", (week_ago, aid))
    assert M.due_questions(c) == [] or True  # no items table rows: newest is None, so it is due
    assert [r["id"] for r in M.due_questions(c)] == [aid]
    with c:
        c.execute("UPDATE answers SET attempts=3 WHERE id=?", (aid,))
    assert M.due_questions(c) == [], "past three tries it waits for retry-parked"
    assert M.retry_parked(c) == 1 and [r["id"] for r in M.due_questions(c)] == [aid]


def test_run_submits_once_and_applies_what_comes_back(tmp_path, monkeypatch):
    from locus.agent import claude

    c, lib = _conn(tmp_path), _lib()
    _mark(lib, 1)
    _mark(lib, 2, note="what is a factor covariance estimator r = Bf + e")
    sent = {}
    monkeypatch.setattr(claude, "credit_allows", lambda est, **k: (True, ""))

    def submit(reqs):
        bid = f"b{len(sent)}"
        sent[bid] = reqs
        return bid

    monkeypatch.setattr(claude, "batch_submit", submit)
    ended = {"now": False}
    monkeypatch.setattr(claude, "batch_ended", lambda bid: ended["now"])
    embed = lambda texts: [[0.0] * 768 for _ in texts]
    monkeypatch.setattr(M, "evidence_for", lambda conn, q, ctx, embed=None, k=8, research=False, fetch=None: _ev())

    asked = []

    def ask(user, *, system=None, model=None, max_tokens=None):
        asked.append(user)
        return SimpleNamespace(text='{"queries": [{"id": 1, "terms": ["factor model", "covariance"], "category": "q-fin"}]}')

    rep = M.run(c, lib, embed=embed, gate_conn=lib, ask=ask)
    assert rep["rule"] == 1 and rep["submitted"] == ["1 intents"], rep
    rep2 = M.run(c, lib, embed=embed, ask=ask)
    assert rep2["submitted"] == [], "a mark already in a batch is not sent twice"

    def collect(bid, model):
        out = {}
        for r in sent[bid]:
            if r.custom_id.startswith("i"):
                out[r.custom_id] = claude.ClaudeResult(text='{"intent": "not_understood", "confidence": 0.9, "why": "q"}')
            else:
                out[r.custom_id] = claude.ClaudeResult(text=json.dumps({
                    "answerable": True, "answer": "B holds the loadings.",
                    "sources": [{"key": "S1", "quote": "B holds the loadings and f the factor returns"}], "why_not": ""}))
        return out

    monkeypatch.setattr(claude, "batch_collect", collect)
    ended["now"] = True
    rep3 = M.run(c, lib, embed=embed, ask=ask)
    assert rep3["intents"] == 1 and rep3["questions_added"] == 1 and rep3["submitted"] == ["1 questions"]
    rep4 = M.run(c, lib, embed=embed, ask=ask)
    assert rep4["answers_applied"] == 1
    assert M.listing(c)["answers"][0]["answer"] == "B holds the loadings."


def test_ideas_come_back_once_after_a_few_days(tmp_path):
    c, lib = _conn(tmp_path), _lib()
    _mark(lib, 1, note="can we plot this behaviour for OXDAQ?", intent="idea")
    _mark(lib, 2, note="fresh idea", intent="idea", at=datetime.now(timezone.utc).isoformat())
    ids = M.ideas(lib, c)
    assert [i["mark_id"] for i in ids] == [1]
    M.offered(c, [1])
    assert M.ideas(lib, c) == []


# ---------------------------------------------------------------------------------------------
# the brief

ATOM = """<feed xmlns="http://www.w3.org/2005/Atom"><entry><id>http://arxiv.org/abs/2401.00001v2</id>
<title>Shrinkage for factor covariance</title><summary>We estimate factor covariance with shrinkage.</summary>
<published>2024-01-02T00:00:00Z</published><author><name>A. Author</name></author></entry></feed>"""


class FakeAsk:
    def __init__(self, write_reply):
        self.write_reply = write_reply
        self.calls = []

    def __call__(self, user, *, system=None, model=None, max_tokens=None):
        self.calls.append(model)
        if system == B.PLAN_SYSTEM:
            return SimpleNamespace(text='{"queries": [{"terms": ["factor covariance", "shrinkage"], "category": "q-fin", "for": "APM"}]}')
        return SimpleNamespace(text=json.dumps(self.write_reply))


def _brief_setup(tmp_path):
    c, lib = _conn(tmp_path), _lib()
    S.seed(c)
    S.sync(c, [_doc("Advanced Portfolio Management", ("Reading", "In-Progress"), page=162)], lib=lib)
    aid = _question(c, lib)
    M.apply_answer(c, aid, json.dumps({"answerable": True, "answer": "B holds the loadings & f the returns.",
                                       "sources": [{"key": "S1", "quote": "where B holds the loadings"}], "why_not": ""}), _ev())
    _mark(lib, 7, note="plot this for OXDAQ_ticks", intent="idea")
    return c, lib, aid


def test_brief_checks_keys_and_sends_once(tmp_path, monkeypatch):
    c, lib, aid = _brief_setup(tmp_path)
    monkeypatch.setattr(B, "_context", lambda conn, today: "OXDAQ: a C++ market data project [fact:196]")
    monkeypatch.setattr(M, "evidence_for", lambda *a, **k: [_ev()[0]])
    ask = FakeAsk({"research": {"heading": "Shrinking the factor covariance",
                                "body": "It shrinks \u2014 well [P1], unlike P1 alone; see [fact:196] and [fact:999]."},
                   "connection": {"heading": "Invented", "body": "As [P7] shows."},
                   "book_why": "Chapter 7 is next.", "next_book": {"title": "", "why": ""}})
    sent = []
    b = B.make(c, lib, today=date(2026, 12, 24), ask=ask, fetch=lambda url: ATOM, sender=lambda tex: sent.append(tex) or ("/Reading/Digest/x.pdf", 6),
               compile_check=lambda tex: True)
    assert [p["kind"] for p in b.parts] == ["answers", "research", "ideas", "book"]
    assert b.dropped == ["pointer not in the context: fact:999", "connection: cited keys it was not given: P7"]
    assert "unlike \\emph{Shrinkage for factor covariance} alone" in b.latex and "fact:196" in b.latex
    assert "\u2014" not in b.latex and "\\&" in b.latex and "\\textsuperscript{1}" in b.latex
    assert "https://arxiv.org/abs/2401.00001" in b.latex and "OXDAQ\\_ticks" in b.latex
    assert "Advanced Portfolio Management" in b.book_line and "p. 163" in b.book_line
    assert len(sent) == 1 and B.written_today(c, date(2026, 12, 24))
    assert c.execute("SELECT in_brief FROM answers WHERE id=?", (aid,)).fetchone()[0] == "2026-12-24"
    assert M.ideas(lib, c) == [], "an idea offered in a brief is not offered again"
    assert [tuple(r) for r in c.execute("SELECT arxiv_id FROM brief_papers")] == [("2401.00001",)]
    t = B.tonight(c, lib=lib, today=date(2026, 12, 24))
    assert t["brief"]["today"] and t["next_line"].startswith("Next in Advanced Portfolio Management")
    assert ask.calls == [B.PLAN_MODEL, B.WRITE_MODEL]


def test_a_brief_that_will_not_compile_falls_back_to_plain_text(tmp_path, monkeypatch):
    c, lib, _ = _brief_setup(tmp_path)
    monkeypatch.setattr(B, "_context", lambda conn, today: "")
    monkeypatch.setattr(M, "evidence_for", lambda *a, **k: [])
    ask = FakeAsk({"research": {"heading": "R", "body": "Broken \\frac{1 [P1] $x"}, "connection": {}, "book_why": ""})
    seen = []
    b = B.make(c, lib, today=date(2026, 12, 24), ask=ask, fetch=lambda url: ATOM, send=False,
               compile_check=lambda tex: seen.append(tex) or len(seen) > 1)
    assert "\\frac" not in b.latex and "\\textsuperscript{1}" in b.latex


def test_a_failed_send_is_recorded_and_tried_again(tmp_path, monkeypatch):
    c, lib, aid = _brief_setup(tmp_path)
    monkeypatch.setattr(B, "_context", lambda conn, today: "")
    monkeypatch.setattr(M, "evidence_for", lambda *a, **k: [])

    def boom(tex):
        raise RuntimeError("429")

    b = B.make(c, lib, today=date(2026, 12, 24), ask=FakeAsk({}), fetch=lambda u: "<bad", sender=boom,
               compile_check=lambda t: True)
    assert any("send failed" in d for d in b.dropped)
    assert not B.written_today(c, date(2026, 12, 24)), "the next tick tries again"
    assert c.execute("SELECT in_brief FROM answers WHERE id=?", (aid,)).fetchone()[0] is None


def test_arxiv_queries_are_anded_terms_in_a_category():
    assert M._arxiv_query(["market impact", "square root"], "q-fin") == 'all:"market impact" AND all:"square root" AND cat:q-fin.*'
    assert M._arxiv_query(["spin", "qubit"], "quant-ph") == "all:spin AND all:qubit AND cat:quant-ph*"
    assert M._arxiv_query([], "q-fin") is None
    rows = [{"id": 5, "question": "no momentum in Japan??", "line": "Momentum is a robust anomaly", "passage": "", "doc_title": "APM"}]
    ask = lambda u, **k: SimpleNamespace(text='{"queries": [{"id": 5, "terms": ["momentum", "Japan"], "category": "q-fin"}]}')
    assert M.research_queries(rows, ask=ask) == {5: ["all:momentum AND all:Japan AND cat:q-fin.*", "all:momentum AND cat:q-fin.*"]}
    assert M.research_queries(rows, ask=lambda u, **k: (_ for _ in ()).throw(RuntimeError("x"))) == {}


def test_tex_escapes_and_drops_em_dashes():
    assert B.tex("50% of R&D_x \u2014 {b}") == r"50\% of R\&D\_x, \{b\}"


# ---------------------------------------------------------------------------------------------
# MCP

def test_mcp_reading_tools(tmp_path, monkeypatch):
    from locus import mcp_server
    from locus.heuris import reading as RD

    p = tmp_path / "h.db"
    monkeypatch.setenv("LOCUS_HEURIS_DB", str(p))
    c = hdb.connect(p)
    lib = _lib()
    aid = _question(c, lib)
    M.apply_answer(c, aid, json.dumps({"answerable": True, "answer": "Loadings.", "why_not": "",
                                       "sources": [{"key": "S1", "quote": "where B holds the loadings"}]}), _ev())
    S.seed(c)
    c.close()
    monkeypatch.setattr(RD, "library", lambda: (_lib(), None))

    m = mcp_server._build()
    tools = {t.name: t for t in asyncio.run(m.list_tools())}
    for name in ("answers", "reading_shelf", "tonight"):
        assert tools[name].annotations.readOnlyHint is True, name
    for name in ("answer_mark", "reading_shelf_set"):
        assert tools[name].annotations.readOnlyHint is False, name

    def call(name, args):
        out = asyncio.run(m.call_tool(name, args))
        blocks = out[0] if isinstance(out, tuple) else out
        t = blocks[0].text
        return t.split("\n\n")[-1] if t.startswith("[STALE") else t

    a = json.loads(call("answers", {}))
    assert a["counts"]["open"] == 1 and a["answers"][0]["answer"] == "Loadings."
    assert call("answer_mark", {"answer_id": aid, "action": "understood"}).startswith("understood")
    assert call("answer_mark", {"answer_id": 999, "action": "understood"}).startswith("Refused")
    assert len(json.loads(call("reading_shelf", {}))["books"]) == 5
    assert "added" in call("reading_shelf_set", {"action": "add", "title": "Active Portfolio Management"})
    assert json.loads(call("tonight", {}))["brief"] is None


def test_locus_status_names_a_brief_that_failed(tmp_path, monkeypatch):
    """A7: `locus status` notes a brief that did not arrive; nothing when heuris.db is absent."""
    from datetime import date as _d

    from locus import status as ST
    from locus.heuris import reading as RD

    monkeypatch.delenv("LOCUS_HEURIS_DB", raising=False)
    assert ST._reading_warnings(tmp_path / "locus.db") == []
    c = hdb.connect(tmp_path / "heuris.db")
    B.ensure(c)
    with c:
        c.execute("INSERT INTO reading_briefs(day, title, parts, sources, error, written_at) VALUES (?, 't', '[]', '[]', 'LaTeX compile failed', 'x')",
                  (_d.today().isoformat(),))
    c.close()
    monkeypatch.setattr(RD, "datetime", type("D", (), {"now": staticmethod(lambda: SimpleNamespace(hour=20))}))
    assert ST._reading_warnings(tmp_path / "locus.db") == ["reading: today's brief failed: LaTeX compile failed"]


def test_claudes_own_part_is_kept_labelled_and_apart_from_the_sources():
    """24 Dec, his ask: answers may use Claude's knowledge, labelled, never as a cited source."""
    ev = [M.Evidence("S1", "src:1#s1", "source", "APM 6.1", "The Information Ratio is defined against a benchmark's returns.")]
    both = json.dumps({"answerable": True, "answer": "IR is measured against a benchmark [S1].",
                       "sources": [{"key": "S1", "quote": "defined against a benchmark's returns"}], "why_not": "",
                       "own": "Sharpe uses the risk-free rate \u2014 IR uses active return [S1]."})
    got, _ = M.verify(both, ev)
    assert got["sources"] and got["own"] == "Sharpe uses the risk-free rate, IR uses active return."
    assert M.shown(got) == ("IR is measured against a benchmark.\n\nFrom Claude (not from your sources): "
                            "Sharpe uses the risk-free rate, IR uses active return.")
    only_own = json.dumps({"answerable": False, "answer": "", "sources": [], "why_not": "nothing on Japan", "own": "Japan is the classic exception."})
    got, _ = M.verify(only_own, ev)
    assert got["sources"] == [] and M.shown(got).startswith(M.OWN_LABEL)
    bad_quote = json.dumps({"answerable": True, "answer": "x", "sources": [{"key": "S1", "quote": "words that are not there"}],
                            "why_not": "", "own": "My own view."})
    got, _ = M.verify(bad_quote, ev)
    assert got["answer"] == "" and got["own"] == "My own view." and "quote not in S1" in got["why_sources"]
    nothing = json.dumps({"answerable": False, "answer": "", "sources": [], "why_not": "no", "own": ""})
    assert M.verify(nothing, ev) == (None, "not answerable from these: no")


def test_project_repos_and_model_prose_are_not_evidence():
    """24 Dec, live: a locus sample script was cited as the source of an answer."""
    from locus.heuris.tools import Hit

    assert set(M.EVIDENCE_KINDS) == {"source", "note", "syllabus"}
    assert M._evidence_ok(Hit("src:490#s79", "source", "", "APM", "t", meta={"category": "paper"}))
    assert not M._evidence_ok(Hit("src:217#s165", "source", "", "locus", "t", meta={"category": "project"}))
