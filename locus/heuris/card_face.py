"""A Review card's face for the phone widget (R-D8, 25 Dec): its words, its code coloured as in
his editor, and its maths typeset by LaTeX, in pieces the widget can draw with its own nodes.

His words (25 Dec): "we render actual code in my code's theme and render latex maths equations
on the widget itself ... the current system looks rubbish". A widget is SwiftUI with no web view,
no images it can make and no rich text, so:

- **maths** (`$...$` inline, `$$...$$` on its own line) is typeset HERE by real LaTeX (`latex`
  then `dvisvgm --no-fonts`, the Computer Modern of his reMarkable documents) and sent as the
  glyphs' outlines: path strings in the formula's own box, 0 to 1 each way, which the widget
  draws as `Path` nodes. A rule of 0.01 pt before the formula marks the baseline, so a formula
  sits on the line of the words around it. Each formula is cached by its source
  (`data/cache/card-math/`, derived: delete it and it is rebuilt);
- **code** (`` `inline` `` and fenced blocks) is split into tokens by Pygments and each token
  carries a colour key; the widget maps the keys to Catppuccin Mocha, the "flow" rice his
  Neovim runs (`~/.config/theme/out/nvim.lua`), as catppuccin.nvim colours them;
- everything else is plain text.

A formula LaTeX cannot typeset is sent as its source in plain text, never dropped. Nothing here
calls a model.

The face, per text: a list of segments,

- `["t", [word, ...]]`: words, each with the space after it (the widget wraps them into lines
  itself, so it is sent words rather than sentences it would have to cut);
- `["c", [[token, key], ...]]`: inline code;
- `["m", w, h, b, [path, ...], src, display]`: maths, w x h in em (of the 10 pt it was set in),
  b the baseline from the top, paths of at most `MAX_STEPS` steps each. A path is steps, each its
  letter (M, L, Q, C, Z) and then its numbers, each 2 characters of `B64` (0..4095 of the box);
- `["k", [[[token, key], ...], ...]]`: a code block, one list of tokens per line.
"""

from __future__ import annotations

import hashlib
import json
import logging
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

log = logging.getLogger(__name__)

MAX_STEPS = 190            # a widget Path takes 200 steps
EM_PT = 10.0               # the size the maths is set in
CACHE_VERSION = 2

# --- the markup ------------------------------------------------------------------------------------

_FENCE = re.compile(r"```([A-Za-z+#]*)[ \t]*\n?(.*?)```", re.S)
_INLINE = re.compile(r"(\$\$.+?\$\$|(?<!\\)\$[^$\n]+?(?<!\\)\$|`[^`\n]+`)")


def parse(text: str) -> list[tuple]:
    """The text cut into ("t", s), ("c", s), ("m", src, display) and ("k", lang, s) pieces."""
    out: list[tuple] = []
    pos = 0
    for f in _FENCE.finditer(text):
        out += _inline(text[pos:f.start()])
        out.append(("k", f.group(1).lower(), f.group(2).strip("\n")))
        pos = f.end()
    out += _inline(text[pos:])
    return [p for p in out if not (p[0] == "t" and not p[1])]


def _inline(text: str) -> list[tuple]:
    out: list[tuple] = []
    pos = 0
    for m in _INLINE.finditer(text):
        out.append(("t", _plain(text[pos:m.start()])))
        s = m.group(0)
        if s.startswith("$$"):
            out.append(("m", s[2:-2].strip(), True))
        elif s.startswith("$"):
            out.append(("m", s[1:-1].strip(), False))
        else:
            out.append(("c", s[1:-1]))
        pos = m.end()
    out.append(("t", _plain(text[pos:])))
    return out


def _plain(s: str) -> str:
    return s.replace("\\$", "$")


# --- code ------------------------------------------------------------------------------------------

# Colour keys, as catppuccin.nvim's Mocha draws each kind (the widget holds the hex values).
KEYS = {
    "k": "#CBA6F7",   # keyword: mauve
    "t": "#F9E2AF",   # type: yellow
    "f": "#89B4FA",   # function: blue
    "s": "#A6E3A1",   # string: green
    "n": "#FAB387",   # number, constant: peach
    "b": "#FAB387",   # builtin function: peach
    "c": "#9399B2",   # comment: overlay2
    "o": "#89DCEB",   # operator: sky
    "p": "#9399B2",   # punctuation: overlay2
    "m": "#B4BEFE",   # module / namespace: lavender
    "a": "#B4BEFE",   # property, member: lavender
    "r": "#F38BA8",   # self, this: red
    "e": "#F5C2E7",   # escape: pink
    "d": "#F5C2E7",   # preprocessor (#include, #pragma): pink
    "x": "#CDD6F4",   # everything else: text
}

LANGS = {"cpp": "cpp", "c++": "cpp", "hpp": "cpp", "python": "python", "py": "python", "cmake": "cmake",
         "bash": "bash", "sh": "bash", "shell": "bash", "git": "bash", "rust": "rust", "lua": "lua"}


def lang_for(track: str) -> str:
    """The language a card's code is in when it does not say: from its track's name."""
    t = (track or "").lower()
    if "cpp" in t or "c++" in t:
        return "cpp"
    if "python" in t or t.startswith("py"):
        return "python"
    return "python"


def _key(ttype) -> str:
    from pygments import token as T

    for kind, key in ((T.Comment.Preproc, "d"), (T.Comment.PreprocFile, "s"), (T.Comment, "c"),
                      (T.Keyword.Type, "t"), (T.Keyword.Constant, "n"), (T.Keyword, "k"),
                      (T.String.Escape, "e"), (T.String, "s"), (T.Number, "n"),
                      (T.Name.Builtin.Pseudo, "r"), (T.Name.Builtin, "b"), (T.Name.Function, "f"),
                      (T.Name.Class, "t"), (T.Name.Namespace, "m"), (T.Name.Decorator, "t"),
                      (T.Name.Attribute, "a"), (T.Name.Constant, "n"),
                      (T.Operator.Word, "k"), (T.Operator, "o"), (T.Punctuation, "p")):
        if ttype in kind:
            return key
    return "x"


def tokens(code: str, lang: str) -> list[list[str]]:
    """[[token, key], ...] for one stretch of code, neighbours of one colour merged. A name before
    `(` is a call (blue), before `::` a namespace (lavender), after `.` or `->` a member."""
    try:
        from pygments.lexers import get_lexer_by_name

        lexer = get_lexer_by_name(LANGS.get(lang, lang) or "python", stripnl=False, ensurenl=True)
        raw = [(_key(t), v) for t, v in lexer.get_tokens(code)]
        if raw and raw[-1][1].endswith("\n") and not code.endswith("\n"):   # the newline it added
            raw[-1] = (raw[-1][0], raw[-1][1][:-1])
    except Exception:  # noqa: BLE001  (no lexer: the code in one colour, still monospaced)
        return [[code, "x"]]
    # Names by their neighbours, as tree-sitter colours them in his editor.
    vis = [i for i, (_, v) in enumerate(raw) if v.strip()]
    for j, i in enumerate(vis):
        k, v = raw[i]
        if k != "x" or not re.match(r"^[A-Za-z_]\w*$", v):
            continue
        nxt = raw[vis[j + 1]][1] if j + 1 < len(vis) else ""
        nxt2 = raw[vis[j + 2]][1] if j + 2 < len(vis) else ""
        prv = raw[vis[j - 1]][1] if j else ""
        if nxt.startswith("::") or (nxt == ":" and nxt2.startswith(":")):
            raw[i] = ("m", v)
        elif nxt.startswith("("):
            raw[i] = ("f", v)
        elif prv in (".", "->"):
            raw[i] = ("a", v)
        elif v in ("self", "this", "cls"):
            raw[i] = ("r", v)
        elif lang in ("cpp", "c++") and v in ("size_t", "int64_t", "int32_t", "uint8_t", "string", "vector",
                                               "optional", "nullopt_t"):
            raw[i] = ("t", v)
    out: list[list[str]] = []
    for k, v in raw:
        if not v:
            continue
        if not v.strip():
            k = out[-1][1] if out else "x"
        if out and out[-1][1] == k:
            out[-1][0] += v
        else:
            out.append([v, k])
    return out


# --- maths -----------------------------------------------------------------------------------------

def _cache_dir() -> Path:
    from locus.config import load

    try:
        root = Path(load().paths.db).parent
    except Exception:  # noqa: BLE001
        root = Path("data")
    return root / "cache" / "card-math"


_TEX = (r"\documentclass[10pt]{article}\usepackage{amsmath,amssymb}\pagestyle{empty}"
        r"\begin{document}\rule{0.01pt}{0.01pt}$%s%s$\end{document}")


def svg_of(src: str, display: bool = False) -> str | None:
    """LaTeX's SVG of one formula, or None if it would not typeset."""
    if not (shutil.which("latex") and shutil.which("dvisvgm")):
        return None
    with tempfile.TemporaryDirectory() as d:
        tex = Path(d) / "f.tex"
        tex.write_text(_TEX % (r"\displaystyle " if display else "", src))
        try:
            r = subprocess.run(["latex", "-interaction=nonstopmode", "-halt-on-error", "f.tex"], cwd=d,
                               capture_output=True, timeout=20)
            if r.returncode != 0:
                return None
            r = subprocess.run(["dvisvgm", "--no-fonts", "--exact-bbox", "--precision=4", "f.dvi", "-o", "f.svg"],
                               cwd=d, capture_output=True, timeout=20)
        except (OSError, subprocess.TimeoutExpired):
            return None
        out = Path(d) / "f.svg"
        return out.read_text() if r.returncode == 0 and out.exists() else None


_NUM = re.compile(r"-?(?:\d+\.?\d*|\.\d+)")
_CMD = re.compile(r"([MLHVCQZmlhvcqz])([^MLHVCQZmlhvcqz]*)")


def _commands(d: str) -> list[tuple[str, list[float]]]:
    out = []
    for c, args in _CMD.findall(d):
        if c.islower():
            raise ValueError("relative path commands")   # dvisvgm writes absolute ones
        out.append((c, [float(x) for x in _NUM.findall(args)]))
    return out


def paths_of(svg: str) -> dict | None:
    """The formula in its own box: {w, h, b (em), paths}, from dvisvgm's SVG."""
    vb = re.search(r"viewBox='([^']+)'", svg)
    if not vb:
        return None
    x0, y0, w, h = (float(v) for v in vb.group(1).split())
    glyphs = {m.group(1): _commands(m.group(2)) for m in re.finditer(r"<path id='([^']+)' d='([^']*)'", svg)}
    rects = [tuple(float(v) for v in m.groups()) for m in re.finditer(
        r"<rect x='([^']+)' y='([^']+)' height='([^']+)' width='([^']+)'", svg)]
    if not rects:
        return None
    mx, my, mh, mw = rects[0]                     # the marker: its bottom is the baseline
    base = my + mh
    left = mx + mw
    w -= left - x0
    x0 = left
    if w <= 0 or h <= 0:
        return None

    def pt(x: float, y: float) -> str:
        return _n((x - x0) / w) + _n((y - y0) / h)

    shapes: list[list[str]] = []
    for m in re.finditer(r"<use x='([^']+)' y='([^']+)' xlink:href='#([^']+)'/>", svg):
        ux, uy, gid = float(m.group(1)), float(m.group(2)), m.group(3)
        steps: list[str] = []
        cx = cy = 0.0
        for c, a in glyphs.get(gid, []):
            if c == "M" or c == "L":
                for i in range(0, len(a) - 1, 2):
                    cx, cy = a[i], a[i + 1]
                    steps.append(("M" if c == "M" and i == 0 else "L") + pt(ux + cx, uy + cy))
            elif c == "H":
                for v in a:
                    cx = v
                    steps.append("L" + pt(ux + cx, uy + cy))
            elif c == "V":
                for v in a:
                    cy = v
                    steps.append("L" + pt(ux + cx, uy + cy))
            elif c == "C":
                for i in range(0, len(a) - 5, 6):
                    steps.append("C" + "".join(pt(ux + a[i + j], uy + a[i + j + 1]) for j in (0, 2, 4)))
                    cx, cy = a[i + 4], a[i + 5]
            elif c == "Q":
                for i in range(0, len(a) - 3, 4):
                    steps.append("Q" + "".join(pt(ux + a[i + j], uy + a[i + j + 1]) for j in (0, 2)))
                    cx, cy = a[i + 2], a[i + 3]
            elif c == "Z":
                steps.append("Z")
        if steps:
            shapes.append(steps)
    for rx, ry, rh, rw in rects[1:]:              # fraction bars and other rules
        shapes.append(["M" + pt(rx, ry), "L" + pt(rx + rw, ry), "L" + pt(rx + rw, ry + rh),
                       "L" + pt(rx, ry + rh), "Z"])
    paths: list[str] = []
    cur: list[str] = []
    for s in shapes:
        if cur and len(cur) + len(s) > MAX_STEPS:
            paths.append("".join(cur))
            cur = []
        cur += s
    if cur:
        paths.append("".join(cur))
    return {"w": round(w / EM_PT, 3), "h": round(h / EM_PT, 3), "b": round((base - y0) / EM_PT, 3), "paths": paths}


B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"


def _n(v: float) -> str:
    """A coordinate, 0 to 1 of the box, as 2 characters (0..4095): a fixed width, so the widget
    reads a step as its letter and then 2 characters per number (M, L: 2 numbers; Q: 4; C: 6)."""
    i = round(min(1.0, max(0.0, v)) * 4095)
    return B64[i >> 6] + B64[i & 63]


def maths(src: str, display: bool = False, *, cache: Path | None = None) -> dict | None:
    """One formula's outlines, from the cache or from LaTeX."""
    key = hashlib.sha1(f"{CACHE_VERSION}|{int(display)}|{src}".encode()).hexdigest()[:20]
    root = cache or _cache_dir()
    f = root / f"{key}.json"
    if f.exists():
        try:
            got = json.loads(f.read_text())
            return got or None
        except ValueError:
            pass
    svg = svg_of(src, display)
    got = None
    if svg:
        try:
            got = paths_of(svg)
        except ValueError as e:
            log.warning("card maths %r: %s", src, e)
    if svg is not None or got is not None:          # a formula that failed is cached as failed
        root.mkdir(parents=True, exist_ok=True)
        f.write_text(json.dumps(got or {}))
    return got


# --- the face --------------------------------------------------------------------------------------

def words(s: str) -> list[str]:
    return re.findall(r"\S+\s*|\s+", s)


def face(text: str, track: str = "", *, cache: Path | None = None) -> list:
    out: list = []
    lang = lang_for(track)
    for p in parse(text or ""):
        if p[0] == "t":
            out.append(["t", words(p[1])])
        elif p[0] == "c":
            out.append(["c", tokens(p[1], lang)])
        elif p[0] == "k":
            lines = [tokens(line, p[1] or lang) for line in p[2].split("\n")]
            out.append(["k", [ln or [["", "x"]] for ln in lines]])
        else:
            got = maths(p[1], p[2], cache=cache)
            if got:
                out.append(["m", got["w"], got["h"], got["b"], got["paths"], p[1], p[2]])
            else:
                out.append(["t", words(p[1])])
    return out


def card_face(prompt: str, answer: str, track: str = "", *, cache: Path | None = None) -> dict:
    return {"p": face(prompt, track, cache=cache), "a": face(answer, track, cache=cache)}
