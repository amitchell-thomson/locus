# design: the founding design (Oct to Nov 2026)

The documents locus's rebuild started from. Their decisions still stand unless an ADR or the
plan changed them; the order of work they set is replaced by [`../plan/next-plan.md`](../plan/next-plan.md).

| File | What it is |
|---|---|
| [`plan.tex`](plan.tex) | The plan, v4 (final, 19 Oct 2026): A goal and rules R1 to R11 · B the system · C heuris · D interface · E background budget · F build order · G still open. Decisions tagged `[you, date: "quote"]`, `[agreed date]`, `[proposal]` |
| [`info.tex`](info.tex) | The three kinds of information (sources, work, learning state), who sees what, how links are made |
| [`heuris.tex`](heuris.tex) | heuris v2 (ADR-011, 10 Nov): the memory, facts, records, briefs, the tools |
| [`screens/`](screens/) | Slice 1's screen mock-ups (`screens.tex`, `mock.py`, `screens-v2.pdf`) |

Build the PDFs with `lualatex` (run twice). `enumitem.sty` is vendored here because MacTeX on the
laptop lacks it and the server's lualatex is broken (for `screens/`, run with
`TEXINPUTS=..:` so it is found). Nerd Font glyphs need `Renderer=HarfBuzz`.
