# Spec T: every action trustworthy

**State:** approved 2026-12-03 ("do them all in order now for me"), every decision as recommended (D1 to D8 option a) · **Written:** 2026-12-03 · **Runs in:** `claude` (locus-dev)
**From:** `docs/plan/next-plan.md` steps 1 to 6 (phase 1), and his words of 3 Dec: "Generally
moving, marking for and archiving are buggy and barely ever work, often with things disappearing
and then reappearing a second later, so I have habitually just stopped using things"; "the agent
proposing things to archive never really works well, and should move things to their relevant
folders"; "it lags too much"; "the plot never seems to reflect the time I actually spent on
things". Backlog items 5, 6, 6c, 6d, 7b and 8 (`docs/plan/usability-backlog.md`).

<!-- Approval: when Alec approves, the State line becomes `**State:** approved YYYY-MM-DD ("his
words")`, with any amendments he made. Nothing in Steps is built before that line says approved.
When the last step lands, add `**Closed:** done YYYY-MM-DD` above it and write the Report. -->

**Done when:**
- no archive, file, mark-for, block move or Approve decision vanishes and comes back: each stays
  on screen marked pending until it has really happened, and a refusal says why and leaves the
  item where he can act on it;
- moving a block with held arrows never moves a different item;
- adding time to a task places that time, or says exactly why it could not;
- cleanups file mail into its project or application, not only archive, and each run reports how
  many of its proposals he accepted;
- key-to-paint is measured in every window and held under a budget in `scripts/ci.sh`;
- the time plot counts the time he actually spent, from what he was doing as well as from Claude.

---

## What is there today

Read from the code and the local databases on 3 Dec (three read-only surveys, then the four
central claims checked by hand). Nothing was reproduced live; where a cause is inferred from code
rather than seen, it says so.

### The vanish-and-reappear has three separate causes, one per app

The plan's guess was right in shape: **the screen drops its local change before the source it
re-reads agrees.** Each app does it differently.

**keryx: the IMAP path reports success before Mail shows it (confirmed in code and logs).**
- Archive and file hide the thread at once (`keryx/crates/keryx-tui/src/write.rs:433-454`), then
  call `POST /api/triage`.
- For Personal and OQTS (Gmail over IMAP) keryxd changes the label, asks Mail to sync and waits up
  to 30 s. If Mail has not shown it by then it logs a warning and returns `Ok(None)`
  (`keryx/crates/keryxd/src/actuate.rs:558-565`). The changeset is saved as **applied**, but the
  mirror resyncs from Mail's stale index and still says `in_inbox=1`.
- When keryxd answers, the TUI clears its hidden set and reloads (`keryx-tui/src/app.rs:489-504`):
  **the thread comes straight back**, then goes again when Mail catches up. `keryxd.log` holds 5
  of these warnings (10, 18 and 26 Nov).
- Mark-for (`m`) writes a local mark, but every reload replaces marks with the database's
  (`app.rs:781`), so a 2 s poll before keryxd writes the row makes the mark disappear and
  reappear.

**kairos: a poll asked for during a held move brings the old position back (confirmed in code).**
- A held ⇧-arrow move is drawn locally at once and written 400 ms after the last key
  (`HOLD_QUIET`, `kairos/crates/kairos-tui/src/app.rs:174`).
- The 3 s index poll drops every local patch older than the moment the poll was *requested*
  (`app.rs:513`). The only guard is `requested < write_done` (`lib.rs:202`), and `write_done` is set
  only after a write finishes. A poll requested during the hold, or between the last key and the
  write, puts the block back where it was. It jumps forward again after the write and refetch.

**Approve: a refused change is removed and never comes back (confirmed in code).**
- y, n and changing the action (`a`, the picker) all remove the item at once
  (`crates/locus-tui/src/ui/approve.rs:424-450`, `:1098-1114`).
- On a refusal the worker only forgets that it sent it (`crates/locus-tui/src/mail.rs:226-231`)
  and says "keryx said no ... it is back in Approve to try again" (`mail.rs:330`). Coming back
  depends on the next refresh, and that refresh **filters out stale proposals** (`mail.rs:45`).
- The commonest refusal is "the thread changed since this was proposed"
  (`keryx/crates/keryxd/src/engine.rs:1329-1338`), which is exactly a stale proposal. So the
  item is gone from Approve, still `open` in keryx, and the mail is moved neither way. This fits
  his 7b report (the Brevan Howard mail he tried to change to `bh-2027`) closely. I could not
  confirm that exact incident, because keryxd does not log refusals. ("locus said no" is not a
  string in the code; the message is "keryx said no".)
- `~/.local/share/keryx/keryx.db` holds 88 proposals that are still `open`. Some of them are
  probably stale and hidden like this; counting them means recomputing fingerprints (step T1).

### The other known bugs

- **The selection jumps and moves the wrong item [5] (from code).** kairos picks the selected item
  by **index** within the day (`app.rs:403`). After a refresh, `reselect` (`app.rs:539`) looks for
  the remembered uid on the cursor's day. If it is not there (a move to another day, the
  snap-back above, or a replan five seconds later recreating blocks with new uids), `sel` stays a
  bare index and now points at another item. The next ⇧-arrow moves that one.
- **More time planned nothing [6c] (from code).** `a` does replan (`kairosd/src/engine.rs:2500`).
  But the scheduler keeps existing blocks first, and any remainder shorter than
  `squeeze_block_minutes` (40) may only extend a block *created in this run*
  (`kairos/crates/kairos-core/src/sched.rs:871-884`). If there is none, it stops and reports a
  shortfall. **Adding less than 40 minutes to a task that already has blocks places nothing.**
  The only sign is a red `!` line.
- **keryx `f`/`m` drops the choice [8] (from code).** The picker works out its target threads
  when Enter is pressed, not when it opens (`keryx-tui/src/file_for.rs:84`, `:233`). If a reload
  removed the selected thread in the meantime (an earlier archive landing), the selection falls
  to the next row (`app.rs:771-774`), and marked rows that left are dropped (`app.rs:780`). The
  choice lands on the wrong thread or on none.
- **Accepting a proposal can silently do nothing.** `carry_out` returns `Ok(None)` when nothing
  was applied and the proposal is still marked accepted or changed (`engine.rs:1391-1406`). In
  the database: 5 `changed` and 62 `accepted` proposals have no changeset.
- **OQTS shared reaches Approve [8].** `check_item` checks that the folder exists but not that the
  account is writable (`engine.rs:1180-1205`). So 43 archive proposals were made for read-only
  shared mail. Of 29 accepted, 15 have no changeset and 23 of the 27 threads are still in the
  inbox.

### Cleanups

- `propose_cleanup` can archive, snooze, keep, or `file{key}` into a configured `[[keys]]`
  folder (`keryxd/src/mcp.rs:480-512`). It cannot name a registry item such as `bh-2027`
  directly; one is only inferred from keryx's guess (`engine.rs:1485`).
- **Last 30 days:** "cleanup: archive" 555 applied, against "cleanup: file → careers" 203.
- **Decisions on proposals:**

  | account | accepted | changed | declined | open |
  |---|---|---|---|---|
  | oxford | 372 | 27 | 2 | 55 |
  | personal | 370 | 23 | 5 | 16 |
  | oqts | 22 | 2 | 1 | 4 |
  | oqts-shared | 29 | 1 | 1 | 13 |

- `cleanup_feedback` returns the declined and changed proposals as prompt examples
  (`engine.rs:1698`). Nothing turns them into a rate.
- **The 12 failed changesets this month are all Gmail IMAP** (can't connect, or `UID STORE → NO`).
  On 26 Nov, 2 of them could not be rolled back.

### Lag

- **kairos waits on the network while the screen is frozen.** A write blocks the UI thread
  (`lib.rs:273-276`), then `refresh_remote` makes six more blocking HTTP calls
  (`app.rs:463`). The loop also redraws 4 times a second when idle and 20 times a second while a
  key is held, even when nothing has changed (`lib.rs:170`, `:246`).
- **Nothing measures key-to-paint, and no request timings are logged.** The perf budgets that
  exist (`kairos/crates/kairos-cli/tests/perf.rs:134-136`) cover cold start and CLI commands
  only. I have not measured keryx's lag on long threads.
- kairos's pending hints still say `g a`, a key removed on 13 Nov (`app.rs:673`, `:2464`).

### Time tracking

The Home plot (`crates/locus-tui/src/calendar.rs:397-510`) shows **only measured Claude Code
sessions**. These are spans opened by a prompt he typed and closed after 10 quiet minutes
(`kairos/crates/kairos-store/src/worked.rs:21`). Check-ins, calendar blocks and focused windows
are not in it. Why it is wrong, from his Mac's scan (`~/.cache/kairos/worked-scan-v3.json`):

- **The project is read from the session's first folder only, and only repos count**
  (`worked.rs:51`, `:115-119`). Sessions in a course folder are not counted: 16 sessions in
  `~/files/Studies/b1`, `b2`, `b14`, `b15` and `b18`. Sessions that start in `~` (18) or in
  `~/local-projects` (14) are not counted either.
- **The out-of-bits rename split the project.** The 5.6 h logged before 18 Nov is still under
  `gr-ai-ml`, an id no longer in the registry, and charts as its own series. Out of Bits itself
  shows 0.4 h.
- **Only time talking to Claude counts.** Reading, a problem sheet on paper, or a lecture count
  for nothing.
- **Two sessions at once both count**, so a day can add up to more than the clock. A span
  crossing midnight is put whole on its start day.
- **kosmos records no focus history.** taxisd sees every focus and workspace change
  (`~/local-projects/kosmos/Sources/taxisd/Daemon.swift:79-89`) but only draws with them.

### What is logged

| What | Logged? |
|---|---|
| kairos and keryx changesets | yes: author, ops, status, before and after images |
| `keryxd.log` | Mail steps with timings |
| `tui-use.jsonl` | screen and key only |
| what a screen sent, what it got back, and when it changed | nowhere |

## Decisions for you (my recommendation first)

| # | Decision | Options (recommended first) |
|---|---|---|
| D1 | When a pending change stops being shown as pending | a. **when the source the screen reads agrees** (keryx: the mirror shows the thread out of the inbox; kairos: the index has the block at its new time). Until then it stays drawn where you put it, with a ◌ mark. After 60 s with no agreement it turns into a visible "not confirmed" line you can retry or undo. · b. when the daemon answers (today's rule, which is the bug) |
| D2 | A refused or stale Approve item | a. **stays in the list, in place, with the reason on it**. A stale one gets "look again" and a key that asks keryx to re-propose from the thread as it is now. · b. it is removed and a note is shown (today) |
| D3 | OQTS shared in cleanups | a. **left out of cleanups entirely** (keryx cannot write there, so a proposal can only be a no-op). · b. proposed, but shown as "do it in Mail" |
| D4 | What cleanups may do | a. **file into a registry item** (`bh-2027`, a course, a project) **through that item's folder on the account**, with archive only for what belongs nowhere. Learn from `cleanup_feedback` per sender and per item. · b. keys only, as today |
| D5 | Adding a small amount of time to a task | a. **grow an existing future block if it can be grown; otherwise place a short block of its own, because you asked for it.** The 40-minute crumb rule stays for the scheduler's own spreading only. · b. always round the time up to a 40-minute block |
| D6 | Where time comes from | a. **Claude sessions (re-attributed: courses count, a session is charged to the folder it is mostly in), kairos check-ins, and a focus log written by kosmos's taxisd (app, window title, workspace, per minute, kept locally)**, merged so that no minute counts twice. The kosmos half is built in the kosmos repo. · b. Claude sessions and check-ins only; focus later |
| D7 | Old ids after a rename | a. **`aliases = ["gr-ai-ml"]` on the registry entry**, read by every reader (worked spans, heuris, keryx links) · b. rewrite the stored spans once |
| D8 | Lag budgets | a. **a local change painted within 16 ms of the key, and no network call on the UI thread in any window**, checked in `scripts/ci.sh` against a recorded key script · b. measure first, then set numbers |

## Steps

Each step ends with a **Check** run against real data, not only the tests.

**T1. Measure before fixing (plan step 1).** One action log for all three apps, in
`~/.local/state/locus/actions.jsonl`, one line per event. Each action logs these moments:
- `key`: the screen and the key pressed;
- `sent`: what was sent and to whom;
- `answer`: the daemon's status and reason, and how long it took;
- `seen`: when the source the screen reads first agreed.

keryxd and kairosd also log every refusal with its reason. That includes keryx's `decide`, which
today refuses silently.

`locus actions` prints the log as a timeline per action and lists every action that had an
`answer` but never a `seen`. A one-off read of keryx's 88 open proposals says how many are stale
and hidden.

**Check:** a day of normal use, then `locus actions --since 1d` prints every archive, file,
mark-for and block move he made, with its timings. It names each vanish-and-reappear (an action
whose item reappeared between `answer` and `seen`). The three causes above are confirmed or
corrected from that output, not from code.

**T2. Pending until seen, in every app (step 2, D1, D2).** One small rule shared through
`locus-contract`: an action is pending from the key until `seen`.
- A pending item stays drawn where he put it, with ◌.
- A refusal turns it back with the reason written on it.
- After 60 s with no `seen` it shows "not confirmed", with retry and undo.
- **keryx:** hidden, shown and marks are kept until the mirror agrees, not until keryxd answers.
  The IMAP path's `Ok(None)` becomes an honest "done at Gmail, Mail not caught up yet" status,
  not applied.
- **kairos:** the poll may not drop a local patch until the index shows the patch, and a poll
  requested before the write is ignored.
- **Approve:** an item leaves only on success. Refused and stale items stay, with D2's re-propose
  key.

**Check:** for each app, the T1 log shows zero reappearances over a day of use, and every refusal
in the log is matched by a visible reason on screen. A test replays each of the three races found
above.

**T3. The known bugs (step 3, D3, D5).**
- **kairos selection [5]:** the selection follows the uid across days. A replan maps an old block
  uid to its replacement. If neither can be found, the selection is cleared, never moved to a
  neighbour, so a held move can only ever move the item it started on.
- **More time [6c]:** D5. A shortfall on a task he just asked about is shown on the task, not as a
  passing line.
- **keryx `f`/`m` [8]:** the target threads are fixed when the picker opens. A reload never
  changes them.
- **Silent no-op acceptances:** an accepted proposal that applied nothing is recorded as
  `no_change`, with the reason, and Approve says so.
- **OQTS shared:** D3. Its 13 open proposals are withdrawn.
- **Stale hints:** kairos's `g a` hints are corrected.

**Check:** the T1 log over a session of fast ⇧-arrow moves across days shows every move landing
on the item it started on. Adding 20 min to a task with blocks places 20 min (`kairos tasks`
shows it). Reproductions of `f` and `m` during an archive landing hit the right threads.
`locus actions` shows no accepted proposal without an outcome.

**T4. Cleanups file, not archive (step 4, D4).**
- `propose_cleanup` may name a registry item. keryx maps it to that item's folder on the account
  and refuses with the nearest items if there is none.
- The cleanup prompt gets his past corrections grouped per sender and per item, not just a list
  of recent ones.
- Each run records accepted, changed and declined counts. `locus actions cleanups` prints the
  acceptance rate per run and per account, and how many proposals filed versus archived.

**Check:** the next three cleanup runs on real mail report their rates. Mail from Brevan Howard,
Oxford courses and his projects is proposed into its folders. The share of proposals he changes
falls from today's baseline (about 6% on Oxford and personal), or the report says it did not.

**T5. Lag, with budgets (step 5, D8).**
- Every window does its network calls on a worker thread. kairos's six-call `refresh_remote`
  after a write is made asynchronous and trimmed to what the write could have changed.
- kairos redraws only when something changed. The same is checked in Home and keryx.
- key-to-paint is recorded in the T1 log (`key` to the first frame showing it).
- Moving through a long thread in keryx is measured and fixed if it is over the budget.

**Check:** `locus actions --lag` over a day prints p50 and p95 key-to-paint per window. The p95
is under budget. `scripts/ci.sh` replays a key script per app and fails over budget.

**T6. Time he can believe (step 6, D6, D7).**
- First, the fixes to what is there: course folders count, a session is charged to where it was
  mostly worked, and aliases join renamed projects.
- Overlapping sessions are merged so a minute counts once. Spans are split at midnight.
- Then kairos check-ins, and the kosmos focus log (a small change in kosmos, made there): its
  window and workspace mapped to registry items by folder, by window title, and by the tmux
  session a project runs in.
- One view of time per item and per day, for tasks, sheets, lectures, projects and learning,
  behind both the Home plot and the Projects screen.

**Check:** for one real week, the plot's daily totals never exceed the clock. Out of Bits shows
its full 6.0 h. B1 to B18 course work appears. He reads the week against his own memory of it and
says whether it is right. That last check is his, not a test.

## Edge cases

- The laptop asleep: keryxd is on the laptop, so mail actions from the server wait. A pending
  item shows "laptop asleep", not "not confirmed".
- Mail never catching up (a Gmail IMAP failure): T2's "not confirmed" covers it, with retry.
  On 26 Nov two changes could not be rolled back. Those need a manual fix list in
  `locus actions`, not silence.
- An item he acts on twice before the first action is seen (archive, then undo): the second
  action supersedes the first, and the log keeps both.
- A replan running during a held move: the hold wins. The replan's result for that block is
  dropped until the write lands.
- Focus time while he is away from the keyboard: the focus log stops counting after 5 minutes
  with no input (a guess at the number; T6 records the distribution of idle gaps first and picks
  it from that).

## Not in this

- **The keryx redesign** (one inbox, threads as a chain): spec U, step 19.
- **Key diet and fewer views:** spec U, step 10. T only fixes the stale hints.
- **The kosmos/locus split and borders:** spec U.
- **Feedback learning in features other than mail cleanups:** spec A, step 24. T4 is the mail
  case only.

## Risks

- T2 touches every window's state handling. Each app gets the same small rule, with tests that
  replay the races, before the screens change.
- The focus log is a record of everything he looks at. It stays on the laptop and is summarised
  to items before anything reaches the server or the index, and titles are scrubbed the way
  `heuris-push` scrubs.
- Gmail IMAP failures are outside our control. T can make them visible and recoverable, not stop
  them.

## Progress

- 2026-12-03, T1 and T2 with part of T3: the action log (`locus_contract::actions`,
  `actions.jsonl`; `locus actions [--since] [--problems] [--lag]`), written by keryx, kairos
  and Approve; keryxd logs every refused decision. Held until seen: keryx keeps an archive,
  file or mark until the mirror shows it (60 s, then "not confirmed"), and a triage refused for
  every thread comes back with its reason; kairos keeps a local move until its index shows it
  or an index from after the answer says otherwise; Approve shows stale proposals (marked, `y`
  alone decides on the thread as it is now, `Y` skips them) and puts a refused one back at once
  with keryx's reason on it. T3: the for-picker's threads are fixed when it opens; a held run
  of arrows moves only its own item, and a lost selection moves nothing; an accept that changes
  nothing is a refusal and the proposal stays open. Deviation: Approve still takes a decided
  item off the list at once (the screen moves on); a refusal brings it back within a second,
  with why, which is the "nothing silently vanishes" rule rather than "held until confirmed".
  The T1 Check (a day of real use) waits for his next day of use.
- 2026-12-03, the rest of T3 and T4. More time on a task whose blocks he moved by hand placed
  nothing (pinned blocks are kept in every run, so the fresh run could not rescue the crumb):
  it now grows a kept, unpinned block, or gets a short block of its own marked "the time you
  added" (test fails on the old scheduler, passes on the new). OQTS shared: no cleanups on a
  read-only account, and open ones are `withdrawn` at keryxd start (never read as his decision).
  T4: `propose_cleanup` takes `item` (a registry id: filed for it, mark and archive; an unknown
  id is refused with the nearest), `cleanup_feedback` groups his corrections `by_sender`, the
  cleanup prompt and skill file for items first, and `locus actions --cleanups` prints each
  run's rates. Baseline from the live mirror, 3 Dec: 36 runs, 745 of 807 decided proposals
  accepted as proposed (92%), 211 of 896 filed for something (24%), and every run since 24 Nov
  still undecided (he stopped deciding them). T4's Check needs the next three runs.
- 2026-12-03, T5. kairos: a held move is written on a writer thread (in order: any other write
  waits for it), and the six calls after a write run on a fetch thread; the window draws only
  when something changed, and once a second for the clock (it drew 4 times a second idle).
  keryx and locus-tui already drew only on change. Every window logs key to paint
  (`locus actions --lag`). Budgets in `scripts/ci.sh` (release): key to frame p95 under 16 ms,
  kairos 2.1 ms on 5,000 events, keryx 8.8 ms on 10,000 messages walking the list and a thread.
  So drawing was never the lag; the blocking network calls were. Not done: the other kairos
  writes (forms, `u`, check-ins) still run after the frame on the screen's thread, and keryx's
  long-thread delay was not reproduced on the synthetic mirror; `--lag` on real use will say
  whether either matters.
- 2026-12-03, T6 (the locus half). The registry takes `aliases` (out-of-bits has `gr-ai-ml`),
  read by kairosd's worked time, Home's plot, `Registry::get` (so keryx's links), and heuris's
  `search`, `timeline` and `context`. Sessions count for any registry kind (course folders
  count), each line votes for its folder's item and a span goes to the majority (scan state v4,
  so everything is read again). kairosd adds checked blocks of a task for an item, and
  `worked::exclusive` counts every minute once (measured sessions first); `worked::daily` splits
  at midnight and is the one per-item, per-day view behind Home's plot. On this Mac's transcripts
  (`cargo run -p kairos-store --example worked_scan`), 3 Dec: B1 4.4 h, B2 2.8, B14 2.5, B15
  3.6, B18 1.8 over eight weeks (all were 0), Out of Bits 5.0 h under one id (the server's
  sessions join it in kairosd), no day over 5.7 h. Not done: the Projects screen still reads
  kairosd's own project time (already merged as spans), and the kosmos focus log (built in
  kosmos, below).
- 2026-12-03, T6 (the kosmos half). taxisd samples once a minute (app, scrubbed title,
  workspace, seconds since input) into `focus.jsonl` in locus's state dir, on the laptop only
  (kosmos 657e381; TaxisCore `Focus` decides the line, tested). `kairos sync` maps each minute to
  the item whose folder, tmux session or old id its title names (a bare id is not enough:
  "learning" in a web page is not the item), drops minutes idle past `IDLE_MAX_S` (300 s, still
  the guess: `worked_scan` prints the idle distribution to pick it from once a week is logged),
  and sends kairosd only item spans. It starts logging when taxisd next restarts.
- 2026-12-03, from his words that day ("sometimes when making a task with no deadline, or with
  no time to fit it in before that deadline, there was no way to myself force plan the time"):
  such a task had no ⚑ and no block, so nothing in the calendar to press `a` on. Tasks `t` now
  opens kairos's more-time prompt for it (`time-task <id>`, 54c2bec): a time places a pinned
  block there whatever the plan found, a length adds time for the planner, and when the planner
  still finds no room it says how to place it anyway. The row says "not planned yet · t gives it
  time" (part of T3's open item: the shortfall shown on the task).

## Report

**Built 3 Dec 2026, checks waiting on use** (7eb3bcf, 3945028, a70506d, 5235711, and the focus
log). Not closed until the checks below pass.

- **T1 and T2:** one action log (`locus actions`); keryx, kairos and Approve hold a change on
  screen until the source shows it, say "not confirmed" after a minute, and bring a refusal back
  with its reason. The vanish-and-return had three causes, one per app (keryx's IMAP answer before
  Mail moved, kairos's poll during a held move, Approve's stale filter), all fixed with tests that
  fail on the old code. *Check waiting:* a day of real use, then `locus actions --problems`.
- **T3:** the selection follows its item or says it is gone; a held move moves only its item;
  the for-picker keeps its threads; added time is placed; OQTS shared gets no cleanups.
  *Still open:* a shortfall shown on the task itself.
- **T4:** cleanups file for a registry item, feedback grouped by sender, each run's acceptance
  printed. Baseline 92% accepted, 24% filed, nothing decided since 24 Nov. *Check waiting:* the
  next three runs.
- **T5:** kairos writes and fetches off the screen's thread and draws only on change; key to
  paint logged everywhere; budgets in CI (p95 2.1 ms kairos, 8.8 ms keryx). *Check waiting:*
  `locus actions --lag` on real use; kairos's form and check-in writes are still on the screen's
  thread.
- **T6:** aliases, courses counted, majority charging, check-ins, one minute once, midnight
  split, the focus log. *Check waiting:* his reading of one real week. Needs the deploy and a
  taxisd restart first.
