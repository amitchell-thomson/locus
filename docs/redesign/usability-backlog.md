# Usability backlog (his notes, 18 Nov 2026)

**3 Dec: every item here is placed in [`next-plan.md`](next-plan.md)** (by its number in brackets),
which now sets the order.

Gripes from using locus day to day, written down by Alec on 18 Nov. **Not to be actioned yet**:
they wait until what is on the plan is done (the OXDAQ plan and cpp-oxdaq curriculum, L4 and L5,
the nightly reading digest, the closing pass). Then they are the next round of small fixes.

His overall verdict, for context: "The system is gradually getting better and better and closer
to what I envisioned ... I am definitely using kairos, and I do enjoy looking at home and at
studies and I do find it useful." He works mostly through Claude Code, not claude.ai, so the
size of the one locus MCP's tool list matters less.

Each item: what he said, then what it probably involves (a note for later, not a decision).

---

## Home

### 1. The projects list: nicer, consistent titles, and control over what shows

> "I do not really look at the projects list, and find the red to be misleading as something
> that is 'wrong', I want the projects list to be there, as I like seeing the different tracks/
> projects that I currently have going on, but I want some way to make it look nicer and better
> control the display title so they are a consistent format and which ones are shown."

- The red reads as an error. Find what it encodes (stale? no sessions?) and use a neutral mark.
- Display titles: one consistent format across entries (see item 2), probably a short display
  name in the registry separate from the long name.
- Which ones show: a per-entry switch (the registry's `active`, or a `home` flag) he can set.

### 2. One pithy project name, used everywhere, linked to its module

> "3YP is different from B3 Group design project which is different from med-ml-3yp and they all
> describe the same thing, so I want a better project title that includes the actual project
> name in a pithy way that is used across the board (except for B3 group design project in files
> and studies) as that is the module title, but the project should be linked to it like out of
> bits is linked to GR AI/ML."

- The module keeps "B3 Group Design Project" (Studies, files). The project gets one short name
  that says what it is, used in Home, kairos, keryx, sessions and folders, linked to the module
  the way `out-of-bits` links to `gresearch-ml` (registry `course = "b3"` already exists).
- Same audit for every entry with more than one name (the 18 Nov Out of Bits rename is the
  pattern: registry, kairos, heuris, keryx links, fixtures).

### 3. Careers and studies: his favourite part; fill the gaps with more of it

> "My favorite part of home is the look, polish and layout of the careers and studies section,
> I am a big fan, but there is often a gap between learning and tasks (or cv and approve), which
> should not be there, and there should instead be more rows of studies and careers content
> being shown."

- The layout leaves empty rows between sections at some heights. Let careers and studies take
  the spare rows instead (a layout rule, checked at several terminal sizes).

### 3b. Careers and studies: grouped, with light dividers

> "in the careers view having some separation into pending, success and no success, maybe with
> small division lines in this view (making sure to be different to the division line with CV),
> and could do something similar with studies to separate B1-3 (compulsory) from the others
> (chosen)"

- Careers: three groups in order, pending, success, no success (from each application's stage
  fact), each under a small divider that looks clearly different from the line above CV (lighter,
  shorter, or a dotted rule with the group's name).
- Studies: the compulsory B1 to B3 first, then the chosen options, with the same kind of divider.
- Fits with item 3: the dividers use rows, so they come with the spare-row layout.

### 4a. The Home chat failed to call locus

> "the home chat also failed to call locus properly"

- Read `locus mcp-log` for the Home chat's calls around then: did they arrive? The Home chat runs
  `claude -p` with its own MCP config; check it still points at locus after the 18 Nov switch to
  one MCP (the kairos and keryx entries went).

### 4. The Home chat: a new chat by default

> "trying to chat from home continues in the last chat when it should start a new one unless I
> go into the conversations view and explicitly want to continue in a specific chat, as this
> matches the quick questions nature of the question box. I also wonder whether the
> conversations view have one pane just actually be a claude code session that you select in
> the left hand bar ... the custom interface feels a little clunky, but maybe I can get used to
> it."

- Quick question box: a new conversation each time. Continuing is an explicit choice in the
  conversations view.
- To think about: the conversations view's right pane as a real Claude Code session (a tmux
  pane running `claude --resume <id>`), picked from the list on the left, instead of the custom
  chat renderer. Open question, not a decision; he may get used to the current one.

---

## kairos

### 5. Moving tasks quickly: lag, and the selection jumping

> "kairos is starting to be really good, but sometimes when I move tasks around quickly they
> lag, or my selection jumps to a different thing and I end up annoyingly moving something that
> I did not want to."

- Likely the held-keys write (`HOLD_QUIET`, 400 ms) racing the 3 s index poll and the replan:
  the selection follows a uid that a replan replaced, or lands on the item that moved into its
  place. Reproduce with fast ⇧-arrow runs; the selection must never change item between keys.
  This one is a correctness bug, not polish: it moves the wrong thing.

### 6. Time tracking: everything, not just projects, and project time seems wrong

> "The project work tracking view should be extended to any planned kairos time and claude
> sessions for those in a unified view. I want to be able to see how much time I spent on
> certain problem sheets/ projects/ notes etc and when, not just projects, and I feel the
> project time tracking is also not working properly."

- One view of time spent: checked-in kairos blocks of any task (sheets, learning topics, notes)
  and measured Claude sessions, by item and by day, for any registry item, not only repos.
- First check why project time looks wrong (measured spans per machine, the 10 minute quiet
  rule, sessions in folders that do not match a registry entry, the out-of-bits rename).

### 6b. The agenda view goes unused; the month view should move by day and week

> "I do not at all use the agenda view in kairos, and I would like to be able to jump both left
> and right +- 1 day and up and down +- 1 week in the month view."

- Month view: ←/→ a day, ↑/↓ a week, moving the selected day (check against the key table).
- The agenda view (on ⇥): drop it, or make it earn its place. His call when this comes up.

### 6c. More time on a task planned nothing

> "when I added more time in kairos to a task, the scheduler did not work properly and no task
> block appeared, and I had to get claude to add it itself"

- A bug: raising a task's remaining time should replan and place the extra. Find the path (TUI
  edit of estimate or remaining, `update_task` with `plan`), reproduce, test.

### 6d. Moving events is slow

> "moving events around is slow and not as responsive as I want"

- Measure a move end to end (key to redraw): the held-keys write, kairosd's apply and the vdir
  write, the replan, the 3 s index poll. The screen should show the move at once and write after.
  Goes with item 5 (the selection jumping): likely the same cause.

---

## Tasks and Approve

### 7b. Changing a mail item's action in Approve: "locus said no", and it vanished

> "approving some things returned locus said no (eg. brevan howard sarah email finalising renege
> was going to be archived but should have been filed under bh2027, but when I tried to change
> it said locus said no and disappeared)"

- A bug, and a bad one: an item he was correcting disappeared, so the mail went neither way he
  intended. Check where it ended up (archived? still in the inbox?), then fix changing a
  proposal's action from Approve (archive to file for `bh-2027`) and never drop an item whose
  change was refused.

### 7. Learning sessions swamp the task list (done 22 Nov)

**Done 22 Nov:** kairos tasks carry a display-only `group` (the learning goal); Tasks lists his own
tasks first, then one heading per goal with only the topics planned in the next 7 days and "N more
topics later"; Home shows his tasks and each goal's next topic; a soft due no longer shows as a
deadline.


> "approve and tasks are fine, with an issue being that the learning plan sessions DOMINATE the
> task view massively, to the point where I cannot scroll to see anything else, especially when
> I did not plan those and there are so many of them."

- 32 interview-prep topic tasks (more with cpp-oxdaq and quast). Group them: one row per
  learning goal ("interview-prep: 3 sessions this week, next Fri 15:10"), expandable, or a
  filter that hides them by default. Tasks he made himself come first.

---

## keryx (mail)

### 8. Too busy and unpolished; he still uses Mail

> "I still think keryx is too busy and unpolished so I have not taken to using it fully yet, and
> still end up using mail fairly frequently. Mainly the personal/ oxford/ oqts/ oqts-shared
> split and what ends up in approve (why is oqts-shared ending up in approve...) is the main
> issue, along with some ui being too dense and crammed issues, or like I try to mark something
> as for and it does not work properly and drops my assignment etc - polish things like that."

- The account split: rethink how the four accounts are shown (one inbox by default, accounts as
  a filter?).
- OQTS shared in Approve: shared mail is read-only in keryx and every Claude write there needs
  approval, so cleanups propose it. Probably exclude OQTS shared from cleanups altogether.
- Density: a pass on spacing and what each row shows.
- `f` / `m` (what it is for) dropping his choice: a bug to reproduce and fix.

### 8b. Big threads: slow to move through, hard to follow, hard to answer correctly

> "keryx also has some delay when moving over big threads, and I still find complex threads hard
> to parse, so wonder if we should build a very good parser that can always understand the chain
> of events for any combination/ flow of email traffic, and then represent that in a clear human
> readable way, and allow me to respond in the correct manner to the correct people in response
> to the correct email, attaching and replying to the correct things."

- Delay: measure moving the bar through a long thread (render or text work per key, not cached).
- A thread model built from the headers (In-Reply-To, References, To/Cc changes, forwards,
  attachments) rather than date order: who replied to whom, who joined or dropped off, which
  message each reply answers. Shown as a readable chain (a tree or timeline with the branch
  points), with quoted text folded.
- Replying from that model: the reply goes to the message chosen in the chain, to the people on
  that branch, with the right attachments carried or offered. Builds on C6's `in_reply_to` rule
  (a reply answers the message read) and the confirm screen's real quote.
- Big enough to be its own spec, not a polish item.

---

## Everywhere

### 9. Add, edit and delete things himself, not only through Claude

> "whenever I want to add something new like a new project or a new career thing or a new
> learning goal etc, I feel like it needs to happen through claude, and be big and bulky editing
> code sometimes ... the option to add edit and delete things myself, (and expose claude simply
> to those tools) would also be good."

- Forms in the locus window for registry entries (projects, applications, courses), learning
  goals and their pace, and facts; the same operations as small CLI commands and MCP tools, so
  Claude calls one tool instead of editing `registry.toml` and its fixtures by hand.
- The registry is a committed TOML file today, so a form must write it, commit it, and update
  the fixtures the window's check needs; or the registry moves to data with the TOML as an
  export. A design question for when this comes up.
