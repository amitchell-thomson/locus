"""R-D8 (25 Dec): a Review card's face for the phone widget: words, Mocha-coloured code, LaTeX maths."""

from __future__ import annotations

import json
import shutil
from pathlib import Path

import pytest

from locus.heuris import card_face as F

FIX = Path(__file__).parent / "fixtures" / "card_face"


def test_markup_splits_words_code_maths_and_blocks():
    got = F.parse("Is `x + 1 > x` true? With $S_2 = 4\\%$, pay \\$5.\n```cpp\nint a;\n```\nand $$\\frac{1}{2}$$")
    assert [p[0] for p in got] == ["t", "c", "t", "m", "t", "k", "t", "m"]
    assert got[1] == ("c", "x + 1 > x")
    assert got[3] == ("m", "S_2 = 4\\%", False)
    assert got[4][1].startswith(", pay $5.")             # an escaped dollar is a dollar
    assert got[5] == ("k", "cpp", "int a;")
    assert got[7] == ("m", "\\frac{1}{2}", True)
    assert F.parse("costs $5 or 6") == [("t", "costs $5 or 6")]   # one dollar is no maths


def test_code_tokens_take_his_editors_colours():
    toks = F.tokens("return i < static_cast<std::size_t>(n); // why", "cpp")
    keys = {s.strip(): k for s, k in toks if s.strip()}
    assert keys["return"] == "k" and keys["static_cast"] == "k"
    assert keys["std"] == "m" and keys["size_t"] == "t" and keys["// why"] == "c"
    assert "".join(s for s, _ in toks) == "return i < static_cast<std::size_t>(n); // why"
    py = dict((s.strip(), k) for s, k in F.tokens("self.price = len(xs)", "python") if s.strip())
    assert py["self"] == "r" and py["price"] == "a" and py["len"] == "b"
    assert set(F.KEYS) >= {k for _, k in toks}
    assert F.lang_for("cpp-compilation-model") == "cpp" and F.lang_for("python-testing") == "python"


def test_a_formula_becomes_outlines_in_its_own_box():
    got = F.paths_of((FIX / "frac.svg").read_text())
    assert got and 0 < got["b"] < got["h"] and got["w"] > 0.3
    steps = "".join(got["paths"])
    assert steps.startswith("M") and "Z" in steps
    # each number is 2 characters of B64: a step is its letter and then a fixed count of them
    i = 0
    while i < len(steps):
        c = steps[i]
        n = {"M": 2, "L": 2, "Q": 4, "C": 6, "Z": 0}[c]
        assert all(ch in F.B64 for ch in steps[i + 1:i + 1 + 2 * n])
        i += 1 + 2 * n
    assert i == len(steps)
    # the fraction bar is drawn too, as a closed rectangle
    assert sum(len(p) for p in got["paths"]) > 0 and all(len(p) < 2 + 13 * F.MAX_STEPS for p in got["paths"])


def test_a_formula_that_will_not_typeset_falls_back_to_its_source(tmp_path, monkeypatch):
    monkeypatch.setattr(F, "svg_of", lambda src, display=False: None)
    face = F.face("so $\\nonsense{x}$ holds", "fixed-income", cache=tmp_path)
    assert face == [["t", ["so "]], ["t", ["\\nonsense{x}"]], ["t", [" ", "holds"]]]


def test_maths_is_cached_by_its_source(tmp_path, monkeypatch):
    svg = (FIX / "frac.svg").read_text()
    calls = []
    monkeypatch.setattr(F, "svg_of", lambda src, display=False: calls.append(src) or svg)
    a = F.maths("\\frac{1}{x_2}", cache=tmp_path)
    b = F.maths("\\frac{1}{x_2}", cache=tmp_path)
    assert a == b and calls == ["\\frac{1}{x_2}"]
    face = F.card_face("What is $\\frac{1}{x_2}$?", "`x`", "coding-python", cache=tmp_path)
    assert face["p"][1][0] == "m" and face["a"] == [["c", [["x", "x"]]]]
    json.dumps(face)


@pytest.mark.skipif(not (shutil.which("latex") and shutil.which("dvisvgm")), reason="needs latex and dvisvgm")
def test_real_latex_typesets_a_formula(tmp_path):
    got = F.maths("D_2 = \\frac{1 - S_2 D_1}{1 + S_2}", cache=tmp_path)
    assert got and got["w"] > 3 and len(got["paths"]) >= 2
