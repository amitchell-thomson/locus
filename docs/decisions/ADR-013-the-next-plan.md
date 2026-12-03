# ADR-013 — The next plan: trust, shape, alive, UI, adapt

**Status:** accepted
**Date:** 2026-12-03
**Your words:** "I want locus to feel more alive and as if it is learning and adapting with me as I make notes, write questions in places, ask things, make mistakes in learning sessions, jot down notes in speaker lectures. Generally the system feels fairly 'dumb' at the moment when I know the whole framework is there for it to get a lot smarter"; on the plan: "this perfectly outlines what I am looking for" (3 Dec 2026)
**Builds on:** ADR-002, ADR-011, ADR-012

## Context
By 3 Dec the core was live (heuris, facts, records, briefs, kairos, keryx, capture, half of
learning), but he had stopped using archive, file and mark-for because items vanished and came
back; mail felt untrustworthy, kairos had too many keys and lagged, Home was cluttered and its
time plot wrong; and nothing answered or resurfaced his margin notes (the August answering pass
went with the old engine in cleanup C). The kosmos desktop (27 Nov) now draws a home of its own.

## Decision
The order of work is [`docs/redesign/next-plan.md`](../redesign/next-plan.md): phase 1 trust,
phase 2 the shape with kosmos, phase 3 one loop for everything he writes or asks (Review), phase
4 the UI redesign, phase 5 visible adaptation. Built through three specs, each approved first: T
(phase 1), A (phases 3 and 5, absorbing L12 and the nightly reading digest of ADR-012), U (phases
2 and 4). The usability backlog of 18 Nov is no longer parked: its items are placed in the plan.

## Alternatives
- Finish spec L in its own order first (L12, L6, L7, L8): rejected because review and the
  Learning screen are better designed as part of one loop that also covers margin notes and
  lecture notes, and because trust problems would undercut anything built on top.
- UI redesign first: rejected; it depends on the kosmos split, and polish over actions that still
  vanish would not win back his use.

## Consequences
Learning's remaining steps move into the plan; the reading digest waits for phase 3; old "next"
lists (state.md, the backlog, spec L's order) defer to the plan file.

## What would make this wrong
If phase 1 shows the vanishing items have a cause other than the window and the daemons
disagreeing, spec T changes shape, not the order. If he stops using kosmos home, phase 2's split
is revisited.
