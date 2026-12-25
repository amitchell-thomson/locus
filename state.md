# locus: where it stands

**As of:** 2026-12-25 · **State:** live

## Now
- Mail, calendar, tasks, chats, repos, library, syllabi and his notes in one index (heuris),
  served to every Claude (laptop, claude.ai, phone); facts ledger, records and briefs on top.
  Home, Approve, Tasks, Projects, Chat, System in the locus window; kairos and keryx in it.
- Canvas pull (spec P) done 15 Nov: files, deadlines, syllabi as topics linked to lectures
  (817 of 1,742 topics covered); Q31 passes.
- One locus MCP (18 Nov): kairos's and keryx's tools served through locus as `kairos_*` and
  `keryx_*`; Claude registers only `locus`. Mail tools need the laptop awake (keryxd reads Mac Mail).
- Learning (spec L) L1 to L3, and L8's G2 half: interview-prep (38 topics, ML theory added) and
  cpp-oxdaq (64, built from ROUNDS.md in rounds) live in kairos at 5 h a week in term and 8 in
  vacations each; sessions adjust their topic and `locus learn sync` re-spreads (19 Nov).
  1 Dec: both paused 1–6 Dec and raised to 11 h a week for 7 Dec–9 Jan (fact:551).
  The learning record (L10: observations, cards, `learning_brief`) and the nightly pass over
  Learning/oxdaq chats (L11) built 22 to 25 Nov.
- **Review (spec R, 21 Dec):** FSRS since 25 Dec (was SM-2), 20 new a day, undoable grades (`locus review`); the Review
  screen on `r` from Home with Anki-style statistics; on the phone a review page (Claude
  artifact) and an iPhone widget, both through the locus connector. 22 Dec: `rework` sends an
  unhelpful card back to a session to be reworded (every surface), and a second widget, "Locus
  activity", draws a GitHub-style grid of what he did each day across locus (MCP `activity`);
  a third, "Next block", shows the block on now or next from kairos (MCP `next_up`).
- kairos (1 Dec): `U` / `kairos unpin` / `kairos_unpin_blocks` hand a pinned block back to the
  scheduler at low risk; `respread` and `pace` print pinned blocks left out of order; `a` with a
  time places a pinned block; the index keeps 183 days back (was 14).
- 16 Nov bug hunt: six reviewers, ~70 findings; the serious ones fixed with tests (privacy
  scrubbing, mail envelopes, ledger duplicates, Approve acting on the wrong item, kairos and
  keryx approval bypasses, Claude's own MCP-only tokens).

- **Spec T built (3 Dec):** actions held on screen until the source shows them, refusals with
  reasons, one action log (`locus actions`, `--problems`, `--lag`, `--cleanups`); cleanups file
  for registry items; kairos off its screen thread with key-to-frame budgets in CI; time joined
  across renames (`aliases`), courses counted, check-ins and kosmos's focus log added, no minute
  twice. Deployed (its checks still wait on real use).

## Decided
- 2026-12-23: phase 3 is judged first by reading on the reMarkable; the brief plus books in order (fact:631, 633).
- 2026-12-21: Review comes ahead of phase 2, with a phone widget and a TUI screen (fact:622, spec R).
- 2026-12-03: the next plan (ADR-013, `docs/plan/next-plan.md`); docs tidied (old engine's plans in `docs/archive/`).
- 2026-11-18: one locus MCP for everything; Out of Bits is `out-of-bits`, grown from the G-Research AI/ML track.
- 2026-11-16: Explore / the nightly reading digest joins the first pass (ADR-012, fact:422).
- 2026-11-16: backups keep the newest 10; Oxford list mail stays reviewed in Approve for now.
- 2026-11-14: syllabi are first-class structure, the guide for L (spec P).
- 2026-11-13: order C, P, L; the Project window goes.

## Next
- Mail has not reached locus since 17 Dec: Mail.app is not running, keryx mirrors Mail's local
  store (newest message 17 Dec 16:57), and `keryx doctor` says "all good" because every count
  matches Mail. Part of the mail rework he wants later (lower priority, 22 Dec).
- Spec T's checks: a day of `locus actions --problems`, three cleanup runs, a week of
  time read against his memory.
- **Spec A (approved 24 Dec) built and deployed 24 Dec:** the reading shelf from the tablet,
  margin questions answered hourly (library and notes cited, arXiv, and Claude's own part
  labelled, A-D9), the evening brief to `Reading/Digest` after 15:00, reading on Activity, the
  Answers screen (`R`) and the Answers and Tonight's read widgets. Next: his read of the first
  briefs and answers; the Activity widget does not yet draw reading; briefs are not tidied
  away; bare "not understood" marks (64) get no answer.
- **Cards (25 Dec):** FSRS-5 replaces SM-2 (R-D7; grades before it replayed; a card failed 4
  times goes to rework); every live card reworded or merged (113 edits, 9 suspended, all
  undoable; backup `locus-backup-2026-12-25T08-48-00Z`); `learning_cards` warns of near
  duplicates. Card faces (R-D8): `code` and $maths$ typeset on the server (Pygments in Mocha,
  LaTeX to outlines). The widget that draws them is in `deploy/phone/widget/` and NOT yet
  live: its last check left one cut text after reveal. Cards 9 and 25 wait for his session.
- Learning L10 (the record) and L11 (the nightly pass) built 22 to 25 Nov; L12 Review folds into
  plan step 13.

## Open
- The public passphrase now guards mail too: rotate it if it is short or reused.
- Rotate the old master tokens for kairos and keryx (they sat in Claude's config).
- Oxford staff mail via lists counts as automated: change the rule, or keep catching it in Approve.
