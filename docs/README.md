# docs

How locus is planned, specified and decided. Read the plan first.

| Folder | What is in it | Read it when |
|---|---|---|
| [`plan/`](plan/) | **[`next-plan.md`](plan/next-plan.md): the work now** (3 Dec 2026, ADR-013), five phases, 26 steps, ticked off as they land; [`usability-backlog.md`](plan/usability-backlog.md), his gripes of 18 Nov, each placed in the plan | Always, before starting anything |
| [`specs/`](specs/) | One spec per slice, approved before it is built, with its report. [Index and states](specs/README.md) | Before building or changing a slice |
| [`design/`](design/) | The founding design: `plan.tex` (v4, rules R1 to R11), `info.tex`, `heuris.tex`; Slice 1's screen mock-ups. [More](design/README.md) | For the why behind an invariant or a rule |
| [`decisions/`](decisions/) | The decision log, ADR-001 to ADR-013. [Index](decisions/README.md) | Before reversing anything, and to record a new decision |
| [`templates/`](templates/) | `spec.md` (every new spec starts from it; it says what "approved" looks like) and `state.md` (every repo's `state.md`) | Writing a spec, or a repo's first `state.md` |
| [`archive/`](archive/) | The old engine's plans (June to August 2026), history only. [Index](archive/README.md) | For an old measurement, or before rebuilding something the old engine had |

## How the build is run (ADR-002)

1. **Spec first,** in `specs/`: steps, each with a check whose output proves it done; the
   decisions only Alec can make, listed up front; anything that departs from the plan, flagged.
   Nothing is built until he approves it.
2. **Mechanical steps under `/goal`** with a printed check and a turn bound; design work is chat
   with him at the screen.
3. **Report last,** in the spec: what was done, evidence for every "done when", deviations.
4. Code is written on the laptop, pushed, and deployed to the server with `deploy/deploy.sh`.
5. **The plan is kept current:** tick a step in `plan/next-plan.md` when it lands; a decision
   goes in `decisions/` from `TEMPLATE.md`.
