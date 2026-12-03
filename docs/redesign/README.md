# Locus redesign

The source of truth for how locus is being built: the plans, one spec per slice, and the order of
work. Read it before changing anything the plans touch.

**Start here: [`next-plan.md`](next-plan.md)** (3 Dec 2026, ADR-013). Five phases, 26 steps:
trust, the shape with kosmos, the loop that makes it alive, the UI redesign, visible adaptation.
Built through three specs still to be written and approved: T, A and U.

| File | What it is |
|---|---|
| [`next-plan.md`](next-plan.md) | **The order of work now.** Tick steps off as they land |
| [`plan.tex`](plan.tex) | The original plan, v4 (19 Oct 2026): goal and rules R1 to R11, the system, the interface, the budget. Decisions tagged `[you, date: "quote"]`, `[agreed date]`, `[proposal]` |
| [`info.tex`](info.tex) | Companion: kinds of information, who sees what, how links are made |
| [`heuris.tex`](heuris.tex) | heuris v2 (ADR-011): the memory, facts, records, briefs, the tools |
| [`usability-backlog.md`](usability-backlog.md) | His gripes of 18 Nov, each placed in `next-plan.md` |
| [`slices/`](slices/) | One spec per slice, approved before it is built, with its report |
| [`screens/`](screens/) | Slice 1's screen mock-ups (`screens.tex`, `mock.py`) |
| [`../decisions/`](../decisions/) | The decision log (ADRs) |
| [`../archive/`](../archive/) | The old engine's plans (Jun to Aug 2026), history only |

Build the PDFs with `lualatex` (run twice; `enumitem.sty` is vendored here because MacTeX on the
laptop lacks it, and the server's lualatex is broken). Nerd Font glyphs need
`Renderer=HarfBuzz`.

## How the build is run

Agreed 19 Oct 2026 (ADR-002).

1. **Spec first.** Steps, each with a check whose output proves it done; the decisions only Alec
   can make, listed up front; anything that departs from the plan, flagged. Nothing is built
   until he approves it.
2. **Mechanical steps under `/goal`** with a printed check and a turn bound; design work is chat
   with him at the screen.
3. **Report last,** in the spec file: what was done, evidence for every "done when", deviations.
4. Code is written on the laptop, pushed, and deployed to the server with `deploy/deploy.sh`.

## The slices

| Spec | What | State |
|---|---|---|
| [slice-0](slices/slice-0.md) | Plumbing | done 10 Nov |
| [slice-1](slices/slice-1.md) | Every screen on fixtures (ratatui prototype) | design rounds done; next round is spec U |
| [kairos-joins-locus](slices/kairos-joins-locus.md), [kairos-as-a-locus-app](slices/kairos-as-a-locus-app.md), [calendar-entry](slices/calendar-entry.md) | kairos inside locus | done 24 to 25 Oct |
| [keryx-joins-locus](slices/keryx-joins-locus.md), [keryx-gmail-imap](slices/keryx-gmail-imap.md), [keryx-thread-view](slices/keryx-thread-view.md) | keryx inside locus | live; the rest is plan steps 3, 4, 19 |
| [files-and-chat](slices/files-and-chat.md) | `~/files` mirrored with the tablet; the Home chat | done 9 Nov |
| [home-live](slices/home-live.md) | Home on live data | done 10 Nov |
| [h1-index-and-tools](slices/h1-index-and-tools.md), [h1-test-set](slices/h1-test-set.md) | heuris: the index and its tools | done 10 Nov |
| [h2-what-is-true-now](slices/h2-what-is-true-now.md) | Facts ledger, records, briefs | done 13 Nov |
| [c-cleanup](slices/c-cleanup.md) | Removing the old engine | done 15 Nov (C5 parked) |
| [canvas-pull](slices/canvas-pull.md) | Canvas files, deadlines, syllabi | done 15 Nov |
| [l-learning](slices/l-learning.md) | Learning | L1 to L3, L10, L11 built; the rest folded into the plan |
| T, A, U | The plan's three specs | to be written |
