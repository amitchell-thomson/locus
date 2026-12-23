# The next plan: from working to genius (3 Dec 2026)

**Status:** agreed in outline by Alec, 3 Dec 2026 ("this perfectly outlines what I am looking for").
Each phase is built only through an approved spec (ADR-002): **T** (phase 1), **A** (phases 3 and
5), **U** (phases 2 and 4). No spec is written yet: the first job of any session picking this up
is to write spec T alone (`docs/specs/t-trust.md`, from `docs/templates/spec.md`; all three as
outlines only if he asks) and get his
approval. Tick steps off here (`[x]`, with the date and commit) as they land.

This plan replaces the "Next" order in `state.md` and the ordering note in
`usability-backlog.md`: every backlog item is placed below (numbers in brackets are backlog items).

## Why (his words, 3 Dec)

> "I also still feel like notes I make in the margins while reading things are not being answered
> or resurfaced to me ... Maybe this could go through the same sort of anki interface."

> "quite a few of the locus UI features feel outdated and need updating and polishing ... mail is
> cumbersome to use and I do not trust it, there are too many keys everywhere in kairos etc, and it
> lags too much, home feels cluttered and I do not end up looking at much of it, especially the
> plot never seems to reflect the time I actually spent on things."

> "I want to get the split right between what is shown on kosmos home page and what is showing on
> locus tuis ... given we have a border around every ghostty pane, do we need a border around our
> tui's too?"

> "the agent proposing things to archive never really works well, and should move things to their
> relevant folders. Generally moving, marking for and archiving are buggy and barely ever work,
> often with things disappearing and then reappearing a second later, so I have habitually just
> stopped using things."

> "I want locus to feel more alive and as if it is learning and adapting with me as I make notes,
> write questions in places, ask things, make mistakes in learning sessions, jot down notes in
> speaker lectures. Generally the system feels fairly 'dumb' at the moment when I know the whole
> framework is there for it to get a lot smarter."

**What was true on 3 Dec** (checked, not assumed): the margin-question answering pass
(`5ddf4fd`, Aug 2026, with `answer_attempts` from migration 0035) was deleted with the old engine
in cleanup C2 (`ebf4e4f`). About 1,200 marks are in `pdf_annotations`; margin notes reach the
index through `promote_reading_notes`, so they are searchable, but nothing answers or resurfaces
them. Learning L10 and L11 are built (`locus/heuris/learning_record.py`,
`learning_nightly.py`); 11 cards wait with no Review; the nightly pass has made 0 cards (its
prompt reads "do not repeat recorded moments" as "no cards for them").

**The order, and why:** trust first, because he has stopped using what misbehaves, and a smarter
system built on actions he does not trust is not used either. Then the shape (the kosmos split),
because the UI work depends on it. Then the loop that makes it alive. Then the UI redesign on
top. Then adaptation he can see.

---

## Phase 1: every action trustworthy (spec T)

- [x] **1. Find the disappear-and-reappear cause once, for every app.** A hypothesis only, NOT a
  diagnosis: the window shows the change, then a poll brings back the old state before the write
  lands. Measure before fixing. Log every archive, file, mark-for and block move: what was sent, what the daemon
  answered, when the screen changed.
- [x] **2. One fix in keryx, kairos and Approve.** A change is held on screen as pending until the
  daemon confirms it; a refusal says why and keeps the item visible. Nothing silently vanishes.
- [x] **3. The known bugs:** kairos selection jumps and moves the wrong item [5]; more time on a
  task planned nothing [6c]; keryx `f`/`m` drops the choice [8, "drops my assignment"]; Approve's
  "locus said no" and the vanished item [7b]; OQTS shared out of cleanups entirely [8, "why is
  oqts-shared ending up in approve"].
- [x] **4. Cleanups file, not archive.** The agent files threads into their keys (`bh-2027`, the
  course, the project), learning from `cleanup_feedback`; each run reports its acceptance rate.
- [x] **5. Lag, with budgets.** kairos redraws only on change (kosmos P0 leftover); key-to-paint
  measured per app, budgets in `scripts/ci.sh` [6d].
- [x] **6. Time tracking he can believe [6].** First why the plot is wrong; then time from what
  is actually focused (kosmos knows the window and workspace) plus kairos check-ins: one view for
  tasks, sheets, lectures, projects and learning.

Steps 1 to 6 built 3 Dec 2026 (spec T: 7eb3bcf, 3945028, a70506d, 5235711; kosmos 657e381).
Their checks wait on real use: a day of `locus actions`, three cleanup runs, a week of time.
Still open from step 3: a shortfall shown on the task itself.

## Phase 2: settle the shape, with kosmos (spec U, design rounds with him)

- [ ] **7. The kosmos/locus split, written down.** Proposal: kosmos home and the bar are for
  glancing (now and next, counts: cards due, waiting on you, Approve, time today); locus windows
  are for acting. Nothing in both with different content.
- [ ] **8. One locus feed for kosmos:** a small local contract the bar and home read, instead of
  scraping kairos's cache.
- [ ] **9. Borders:** TUIs inside a Ghostty pane drop their outer frame, keep internal
  separators; a rice token, tried on screen first.
- [ ] **10. A key diet:** keep the keys he uses (`--use-report`), the rest behind `?`; kairos's
  agenda view goes; the month view moves by day and week [6b].

## Phase 3: alive, one loop for everything he writes or asks (spec A)

**Reordered 23 Dec around reading (spec A, `docs/specs/a-alive.md`; fact:631, 633).** The phase
is judged first by whether he reads and notes on the reMarkable most evenings: a 20 to 30 minute
brief, and the next chapter of a book he reads through in order. Spec A builds, in order: the
reading shelf, step 12, the reading part of step 11, step 17 (the brief), notes on the brief, a
"Tonight's read" widget, and the measure. Steps 14 to 16 follow in a spec of their own.

- [ ] **11. Moments from every source.** The learning record grows beyond goals: a margin note,
  a margin question, a lecture or speaker note, a question in any chat, a mistake in a session,
  each one moment with his words, its source pointer and a kind (question, objection, idea,
  confusion, mistake).
- [ ] **12. Margin questions answered again,** on today's heuris search, grounded or silent; an
  unanswerable one parked and retried as material arrives, never dropped. Optionally the answer
  back on the tablet beside the document.
- [x] **13. Review, the one daily habit (absorbs L12):** (cards part built 21 Dec, spec R: 24ffcbe, dc050fb, e443526; answers to questions and notes worth seeing again wait for steps 11 and 12) cards due, answers to his questions
  ("you asked this on page 12 of ..."), notes worth seeing again ("you noted this at the Jane
  Street talk; it bears on OXDAQ D39"). Grades 1/2/3, the "this is wrong" key, uncapped reviews,
  about 20 new a day, the count on the kosmos bar.
- [ ] **14. Lecture and talk notes:** notebook transcriptions linked to the event they came from,
  turned into moments and cards.
- [ ] **15. Fix the nightly card prompt** (cards for recorded moments that have none) and prove
  the OXDAQ build-chat path at his first build session (L11's check).
- [ ] **16. Profiles beyond learning:** what he keeps asking about, where he keeps getting
  confused, what he is curious about, feeding the learning briefs, project briefs and step 17.
- [ ] **17. The nightly reading digest (ADR-012), built from him:** his open questions, interests
  and projects, not generic reading.

## Phase 4: the UI redesign (spec U)

- [ ] **18. Home redesigned to the split:** only what he looks at, real time data, careers and
  studies grouped, no gaps [1, 3, 3b].
- [ ] **19. keryx for trust and calm:** one inbox with accounts as a filter, less per row, threads
  as a chain of who replied to whom (its own spec), replies to the right message, people and
  attachments [8, 8b].
- [ ] **20. kairos:** the key diet, fewer views, moves and edits that feel instant.
- [ ] **21. The Learning screen, grown around Review:** it has been live since 16 Nov (goals and
  each curriculum, `crates/locus-tui/src/ui/learning.rs`); add pace, the record and the queue.
- [ ] **22. Add, edit and delete things himself:** forms for projects, applications, goals and
  facts, with matching small tools for Claude [9].
- [ ] **23. The rest:** one pithy name per project used everywhere [2]; a neutral mark for the
  projects list [1]; the Home chat new by default and checked to reach locus [4, 4a].

## Phase 5: adapts, and shows that it does (spec A)

- [ ] **24. Every accept and reject is feedback:** cleanups, deleted cards, rejected facts,
  hand-moved blocks, per feature, the way `cleanup_feedback` already works for mail.
- [ ] **25. A weekly "what locus learned" note:** new facts, profile changes, questions answered,
  cards made, suggestion acceptance rates.
- [ ] **26. Leftovers:** L7 (code practice), L8 (QUAST), L9 (report); bug-hunt leftovers;
  keep `CLAUDE.md` and `state.md` current (refreshed 3 Dec); rotate the public
  passphrase and the old master tokens; the Oxford list-mail rule. (The snapshots broken by the
  kosmos registry entry were accepted 3 Dec: `scripts/ci.sh` is green.)
