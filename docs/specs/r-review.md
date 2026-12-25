# Spec R: Review, on the computer and the phone

**State:** approved 2026-12-21 ("lets go, I want to push this forward so I can use it properly ...
lets get building as much as you can without me, stopping when you need me for something"),
written and built in one go at his word; every decision below as recommended, each open to change
when he first uses it (fact:622) · **Written:** 2026-12-21 · **Runs in:** `claude` (locus-dev)
**From:** `docs/plan/next-plan.md` step 13 (and L12 of `l-learning.md`), brought ahead of phase 2
by his words of 20 Dec: "I want a locus learning widget for my phone, and I want a screen for
locus tui on my computer on home that I can review cards in an anki style way and see a nice anki
style card reviewal visualisation on too"; 21 Dec: "iphone".

**Done when:**
- the cards he has made are scheduled and graded like Anki's (1 again, 2 hard, 3 good), about 20
  new a day, reviews uncapped, every grade in `card_reviews`, and a grade can be undone;
- a Review screen in locus-tui, one key from Home, shows a card, reveals it, grades it, and
  beside it the statistics: due forecast, a year of reviews as a heatmap with the streak,
  cards by stage per track, the pass rate;
- Home shows how many cards are due;
- his iPhone has a widget with the count, which opens a review page in the Claude app that
  grades through locus, so a card graded on the phone is not due again on the laptop.

## What is there today (21 Dec)

- 79 cards on the server, every one `new`, 0 reviews (`heuris.db`: cpp-oxdaq 65, interview-prep
  14). The scheduling columns exist (`locus/heuris/learning_record.py`, `cards`: `introduced`,
  `due`, `interval_days`, `ease`, `reps`, `lapses`) and nothing moves them; `counts()` and the
  brief's `_cards_line` read `due` and `lapses` already, so a scheduler only has to fill them.
- The Learning screen (`crates/locus-tui/src/ui/learning.rs`) reads `locus learn export --json`
  over ssh (`live::server_locus`); the ledger lives on the server, so every grade goes there.
- MCP tools are registered through `tool()` in `locus/mcp_server.py`; no tool carries MCP
  annotations yet, and the phone runs a tool from a widget's `load()` only if it is marked
  read-only.

## Decisions (taken as recommended)

| # | Decision | Taken |
|---|---|---|
| R-D1 | Scheduler | SM-2 as Anki runs it, day-grained: a fail goes back into today's queue (shown again a few cards later) and lapses; hard ×1.2 and ease −0.15; good ×ease; ease floor 1.3; first good 1 day, second 3. No fuzz (deterministic, testable). |
| R-D2 | New cards | 20 a day, oldest first, alternating goals so one track does not take the day. A new card becomes `active` at its first grade. |
| R-D3 | Keys in the screen | space reveals; 1 2 3 grade; `u` undoes the last grade; `w` "this is wrong" (with a note: the card goes back to a session via the brief); `s` suspends; `e` edits. |
| R-D4 | Speed | The screen fetches the queue once, shows cards locally and sends grades in the background, held as pending until the server answers (spec T's rule): no ssh wait between cards. |
| R-D5 | Where it opens | Its own screen, `r` from Home (free in the key table); Home's learning line shows "N due". |
| R-D6 | Phone | A Claude iPhone widget on the `locus` connector (`learning_due`, read-only), linking to a private Claude artifact page that reviews through the same connector (`learning_queue`, `learning_review`). |
| R-D7 | Scheduler, 25 Dec (his: "the anki algorithm could be more intelligent"; replaces R-D1) | FSRS-5 with its default parameters, as Anki ships it: each card keeps a stability (days to 90% recall) and a difficulty, moved by every grade according to how likely he was to recall it then. Next interval: the day recall falls to 90%. A new card: hard 1 day, good 3 (SM-2 gave both 1). Due cards most at risk first. A card forgotten 4 times (a leech) is sent back to be reworded. Cards graded before have their grades replayed. Each queued card carries what each grade would give, shown on the widget's and the screen's buttons. Three grades stay. |
| R-D8 | Card face, 25 Dec (his: "render actual code in my code's theme and render latex maths equations on the widget itself") | Cards mark up code in backticks or fences and maths as `$...$`. The server typesets maths with LaTeX and dvisvgm and sends the glyph outlines, which the widget draws as native paths; code is tokenised by Pygments and coloured in Catppuccin Mocha (his rice). `locus/heuris/card_face.py`; `learning_queue(faces=true)`. A new card close to one already in its goal (word overlap 0.27, measured on the deck) is named when written, for him to judge. |

## Steps

**R1. The engine** (`learning_record.py`): `queue`, `grade`, `undo`, `mark_wrong`, `suspend`,
`edit`, `stats`; `card_reviews` gains `before` (the card's image, for undo) and `took_ms`.
**Check:** tests over a seeded database; on a copy of the live one, the queue lists 20 new.

**R2. The surfaces on the server:** `locus learn review --json` (queue and stats in one call),
`locus learn grade <card> <1|2|3|wrong|suspend|undo|edit>`; MCP `learning_due` and
`learning_queue` (read-only), `learning_review` (writes). **Check:** each printed against the
live database after the deploy.

**R3. The Review screen in locus-tui** with the statistics, and Home's count. **Check:** the
screen drawn against live data; a grade lands on the server (`card_reviews` grows).

**R4. The phone:** the review page (artifact, `mcp` capability) and the widget. **Check:** both
published; the widget's check passes; he places it (needs him).

## Edge cases

- A grade sent twice (a retry) is refused when the card's `changed` moved on since the queue was
  read; undo restores the exact image.
- A card marked wrong leaves the queue and appears in the next session's brief (already there).
- The phone and the laptop grading at once: a grade carries the card's `changed` as the queue
  showed it, so the second device's grade of a card the first has graded is refused with
  "already graded", and that screen drops the card.

## Not in this

Moments beyond cards (step 11), answers to margin questions (12), the count on the kosmos bar
(phase 2, step 8: one feed), the Learning screen's redesign (21).

## Progress

- 2026-12-21: R1 and R2 (24ffcbe): `locus/heuris/review.py`, `locus review`, MCP `learning_due`,
  `learning_queue` (read-only annotations) and `learning_review`; deployed, live queue 20 new of 84.
- 2026-12-21: R3 (dc050fb): the Review screen, `r` from Home; `--dump review --live` shows the
  real queue and statistics. Deployed (the window rebuilds itself).
- 2026-12-21: R4 (e443526): the review page (artifact `Review`, mcp on `locus`) loads the live queue
  and stats in a browser; the widget (`Review cards`) passes the widget checker. Widgets cannot
  open claude.ai pages, so medium and larger sizes review in the widget itself (his yes, 21 Dec).

- 2026-12-22, at his word the same day ("I do want to also be able to send some cards back for
  rewording or reworking, not just because they are wrong but because I think they are unhelpful
  or poorly worded and confusing. This should be a locus tool and a putton on the widget. I also
  want a nice widget medium size that is like the medium github widget showing activity ...
  bundled in together with activity across all of what locus records learning etc"):
  - R5 (fdbd38a, 6a9cd1c): `rework`, a card sent back to a session to be reworded (state
    `rework`, in the brief with his note; `edit` of a card sent back returns it as new, undo puts
    it back); `locus review <card> rework`, `learning_review` action `rework`, `f` in the Review
    screen, "Reword" on the page, a pencil on the widget once the answer shows.
  - R6 (fdbd38a): `locus/heuris/activity.py`, `locus activity`, MCP `activity` (read-only); the
    widget "Locus activity" (deploy/phone/activity) passes the widget checker.

## Report

22 Dec: the activity counts showed mail sent as 0 since 17 Dec. Mail.app is not running and keryx
mirrors its local store (newest message 17 Dec 16:57), so no mail has arrived since; part of the
mail rework he wants later. The commits were not stuck (none had been made that day), but the two
oxdaq-core worktrees counted each of its commits three times (2,970 items, 2,880 distinct): fixed in
`repos_push.git_repos`. Chats arrive within about 45 minutes (push every 30, index every 15). At
his word the same day, the activity widget shows no streak (the Review widget has one): active
days of the last 30 in large, and this week's count per kind under the grid in medium.

Open: his first real session (the check that `card_reviews` grows from each surface), placing
the widget on the phone, and allowing the page's and the widget's use of the locus connector.
Card 1 was suspended at 14:02 UTC by something other than this build (`locus review undo` with
card 1 restores it). `tests/test_heuris_briefs.py` fails on fixture dates that aged out of the
four-week window; unrelated, not fixed here.
