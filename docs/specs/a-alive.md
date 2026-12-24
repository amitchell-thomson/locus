# Spec A: alive, starting with reading

**State:** approved 2026-12-24 ("1. a 2. a 3. aa definitely papers outside my library 4. a 5. a
... 7. a 8. a"), with A-D6 amended in his words: "some sort of answers widget could be cool, with a
button if I still do not understand it/ want to develop things further and an understood button of
some sort... And then being able to do the same in the tui as well hopefully. I agree that the
next brief could be good too" · **Written:** 2026-12-23 · **Runs in:** `claude` (locus-dev)
**From:** `docs/plan/next-plan.md` phase 3, steps 11, 12 and 17 (14 to 16 follow, see "Not in
this"), reordered around reading by his words of 22 and 23 Dec:

- "I am all about replacing bad habits with good one, and the flashcards on the widget on my
  phone are working very well ... I would also like to start reading and noting on my remarkable
  more ... so want to make sure that is a grade 1 target of the phase." (fact:629, 630, 631)
- "would also like more of a push to read actual reading list books that are useful to read too.
  Like Jump sent me a reading list and I have other papers and things in my library"
- "instead of it pasting a chapter to read, I just have a short brief that I read and make notes
  on, with explore research and interesting ideas from papers/ research etc ... with then a
  direct to a real book, as I want to make notes on a book as one continuous pdf, so maybe a
  20-30 min digest read, and a recommended chapter read across my books, but I do much prefer
  reading books in order so do not want to jump around chapters." (fact:633)

<!-- Approval: when Alec approves, the State line becomes `**State:** approved YYYY-MM-DD ("his
words")`, with any amendments he made. Nothing in Steps is built before that line says approved.
When the last step lands, add `**Closed:** done YYYY-MM-DD` above it and write the Report. -->

**The goal, grade 1:** most evenings he reads on the reMarkable instead of his phone: a 20 to 30
minute brief written for him, and the next chapter of a book he is reading through. What he
writes on either comes back to him: questions answered, ideas raised again, all in the Review
habit that the flashcards already made.

**Done when:**
- a brief reaches `/Reading/Digest` on the tablet every evening, about 20 to 30 minutes of
  reading, every claim in it pointing at a real paper, note or source, and ending with where he
  is in his book and what comes next;
- the books he is reading are on a shelf in locus, read in order as one whole PDF each, with his
  place in each worked out from the tablet; a finished book gives way to the next one on the
  list, with why;
- a question he writes in a margin, on a book, a paper, a brief or lecture notes, is answered from
  his library and research with its sources, or parked and tried again as material arrives,
  never dropped; the answer appears in an Answers widget on his phone and an Answers screen in
  locus-tui, each with Understood and Still unclear, and in the next brief;
- an idea he writes comes back to him later, in a brief;
- his phone has a "Tonight's read" widget: the brief and the next chapter;
- **measured**: over the two weeks after it lands, the evenings with reading marks on the tablet,
  shown on the Activity widget. This is the test of the spec, not the steps ticked.

## What is there today (checked 23 Dec)

- **The tablet.** `/Reading/In-Progress` and `/Reading/Finished` mean "he chose this"
  (`locus/capture/loop_b.py:72`, `_CHOSEN_SUBFOLDERS`); `/Reading/Proposed` is where locus put
  suggestions (`locus/reading/send.py:16`). `reading_targets` in `locus.db` holds 5 documents:
  *Advanced Portfolio Management* in In-Progress with 51 marks, one LLM paper Finished (98
  marks), three papers from July still Proposed with none.
- **His marks.** 1,345 in `pdf_annotations`, and he is marking more: 26 in July, 133 Aug, 181
  Sep, 426 Oct, 412 Nov, 167 so far in Dec. 77 are classified as questions (`not_understood`),
  10 ideas, 197 important; 1,061 have no intent, because **intent classification stopped on
  17 Oct** (newest `intent_at`) and **the answering pass was deleted in cleanup C2**
  (ebf4e4f, with the old engine's CLI). Of the 77 questions, 1 was ever attempted. This is plan
  step 12: "margin questions answered again".
- **The books.** Jump's reading list: a mail from Jump Trading on 2 Nov, a list one of
  their QTs recommends: *Expected Returns*, *Inside the Black Box*, *Advanced Portfolio
  Management*, *Elements of Quantitative Investing*, *Elements of Statistical Learning*
  [record:mail:personal/12672]. Only *Advanced Portfolio Management* is in the library
  (src:490, with its sections and chapters).
- **Where he is in a document.** Each bundle's `.metadata` carries `lastOpenedPage`, and the
  `.content` its `pageCount` (seen in `data/cache/rmdoc/` on the server); his marks give the
  furthest page he wrote on. Neither is read today.
- **Sending.** `to_remarkable(latex=...)` and `locus/reading/tex2pdf.py` compile a fragment in the
  house layout and push it; a PDF locus sent is recorded in `device_sent` and his notes on it are
  kept with the passage (CLAUDE.md §7). So a brief's notes are already captured; nothing reads
  them back yet.
- **Review.** Spec R's queue (`locus/heuris/review.py`) holds cards only; the learning record's
  `observations` hold learning moments only (`locus/heuris/learning_record.py`).
- **The old discovery loop** (citation mining, relevance, the daily page) was the old engine's
  and is gone; its docs are history in `docs/archive/`.

## Decisions for you (my recommendation first)

| # | Decision | Options (recommended first) |
|---|---|---|
| A-D1 | When the brief arrives | a. every evening by 19:00, written in the afternoon on the Batch API (half price; results within the hour), so it is waiting when he picks the tablet up · b. weekdays only · c. only when he asks |
| A-D2 | What a brief holds | a. four short parts, about 3,000 words in all: **your questions answered** (from step A2), **one idea from research** (a paper bearing on a live project or goal, what it found and what it would mean for his work), **one connection** (two things of his that bear on each other: a note and a project, a lecture and OXDAQ), **next in your book** (chapter, page, a sentence on why it is timely) · b. one longer essay a night · c. a list of links |
| A-D3 | Research from outside his library | a. yes: papers found through open indexes (arXiv, OpenAlex), cited with their link and abstract; a paper he wants whole is one word to send, as its own PDF · b. his library only |
| A-D4 | His place in a book | a. the furthest of `lastOpenedPage` and his furthest mark, mapped to the library's chapter; shown as "chapter 5, p. 87" · b. he says where he is |
| A-D5 | Books not in the library | a. named as next with why, marked "not in your library"; getting it is his (locus never fetches a copy) · b. left off the shelf until he adds the PDF |
| A-D6 | Where answers go | **Amended 24 Dec:** their own place, on the phone and in locus-tui: an Answers widget and screen, each answer with his question, the line it was on, the answer and its sources, and two buttons, **Understood** (closed; the nightly pass may offer a flashcard from it) and **Still unclear** (a deeper second answer, and it goes to the next learning session's brief to develop it); also the next brief's first part. Not in the flashcard Review. Written back onto the tablet: later, if wanted |
| A-D7 | The shelf | a. a ledger table in `heuris.db` (his choices are not derived: never dropped, backed up), seeded with Jump's five and the two documents in `/Reading`, changed by the tablet (moving a book to In-Progress or Finished) and by an MCP tool · b. a file in `taxonomy/` |
| A-D8 | Which book next | a. his order: the one he is in until it is finished; then the next on the shelf that bears most on what he is doing, with why; he can reorder · b. strictly the list's order |
| A-D9 | Claude's own knowledge | **his, 24 Dec:** "Can answers, reading, etc, also use Claude's reasoning and knowledge? ... especially if we are short on material I would not mind Claude giving something it thinks is interesting and relevant." Built: an answer has a sourced part (cited, checked) and a part labelled "From Claude (not from your sources)"; a question his sources cannot answer gets Claude's part alone rather than parked; the brief has an optional "From Claude" section and may add Claude's knowledge to its parts if it says so in the sentence. Claude's part cites nothing and is never a fact or his words |

## Steps

Each check runs against the live server and his real tablet, not only tests.

**A1. The shelf.** A ledger table `shelf` (book, where it came from with its pointer, library
document if any, state: next, reading, finished, set aside; position), seeded with Jump's five
and the two documents in `/Reading`. Position from the bundle's `lastOpenedPage` and his
furthest mark, mapped to the library's sections for the chapter (A-D4). Moving a book on the
tablet changes its state. MCP `reading_shelf` (read-only) and `reading_shelf_set` (add, reorder,
set aside). **Check:** `reading_shelf` on the live server lists *Advanced Portfolio Management*
as reading, at a chapter and page that match the tablet, and the other four as next, marked "not
in your library".

**A2. Margin questions answered again** (plan step 12). Intent classification restarted for new
marks and the 1,061 without one (a mark he set keeps his intent); questions answered on today's
heuris search over the library, his notes and research, grounded or silent: every cited passage
checked after the call (§2.1), the answer kept only if its sources were given to the model. An
unanswerable question is parked with why, and retried when material that matches it arrives,
never dropped. Instrumented in `locus gates` (what was rejected and why). **Check:** of the 77
open questions, how many were answered, how many parked, with a sample of five read against
their sources; the gate's reject rate recorded before any threshold is set.

**A3. Moments from what he writes** (the reading part of plan step 11). Each question, idea and
important mark on a book, a paper, a brief or lecture notes becomes one moment: his words, the
line it was on, the source pointer, its kind. An answer (A2) is open until he says Understood or
Still unclear (A-D6): Understood closes it (and the nightly pass may offer a card from it); Still
unclear asks for a deeper second answer and puts it in the next learning session's brief. An
idea is offered again in a brief after some days. MCP `answers` (read-only) and `answer_mark`
(understood, unclear). **Check:** `answers` on the live server lists real answered questions of
his; Understood and Still unclear each land and show in the next read.

**A3b. The Answers screen in locus-tui:** the open answers, the question and its line, the
answer with its sources, Understood and Still unclear on keys from the shared table (spec T's
pending rule: held on screen until the server shows it). **Check:** drawn against live data; a
key lands on the server.

**A4. The brief, version 1** (plan step 17). Written each afternoon (A-D1) from: the answers
ready (A2), his live projects and learning goals (briefs and facts), his recent moments (A3),
research that bears on them (A-D3), and the shelf (A1). LaTeX in the house layout, about 3,000
words (A-D2), sent to `/Reading/Digest/<date>`; older briefs move to `/Reading/Finished` after a
week. Every pointer and paper in it is checked after the call; a part that fails its check is
left out rather than shown. Profiles (plan step 16) will sharpen it later; this version uses what
locus already holds. **Check:** three evenings of briefs on the tablet, each with every citation
resolving, and he reads one and says whether it was worth the 20 minutes (needs him).

**A5. His notes on the brief come back.** A brief is a PDF locus sent, so its marks are already
captured with their passage; they become moments (A3), questions on it are answered (A2), and an
idea raised in a brief that he marked is offered again later. **Check:** a mark he makes on a
brief appears as a moment the next day, and a question on it is answered or parked.

**A6. The phone: Answers and Tonight's read.** An Answers widget (the open-questions widget he
asked for, fact:623): his question, the answer, Understood and Still unclear, through
`answers` and `answer_mark`. MCP `tonight` (read-only: today's brief, its parts, the next chapter
of his book) and a Tonight's read widget beside Review. Both through the iphone-widget-builder
skill. **Check:** each widget's checker passes on real output; he places them (needs him).

**A7. The measure.** Reading joins the Activity widget as its own kind (evenings with marks on
the tablet), and `locus status` notes a brief that failed to arrive. **Check:** two weeks after
A4 lands, the count of evenings with reading, read with him.

## Edge cases

- A book with no PDF in the library: on the shelf as next with "not in your library"; no chapter,
  no position, never sent.
- A book he skips around in on purpose: the position is the furthest page, never a guess at an
  order he did not follow; he can set it.
- A brief on a night with nothing new: a shorter brief (answers and the book), never padding.
- The tablet offline or the cloud rate-limiting (HTTP 429): the brief waits and is sent on the
  next tick; `ls` under-reporting is not read as his having deleted it (CLAUDE.md §10).
- A question about a figure (a mark with no text): answered from the image only when the image
  is given to the model; otherwise parked with that reason.
- A question whose answer lies in his own later notes: answered from those, cited as his.

## Not in this

- Lecture and talk notes linked to their events (step 14), the nightly card prompt (step 15) and
  profiles beyond learning (step 16): next in phase 3, a spec of their own after this one, once
  A shows what the moments look like in use.
- Answers written back onto the tablet (A-D6 b): later, if he wants it.
- The reading line widget: after A5.
- Fetching books: never.

## Risks

- **A brief that is plausible and wrong.** The failure this codebase resists (CLAUDE.md §3): a
  model told to cite will cite. Every pointer and paper is verified after the call, a part that
  fails is dropped, and the drop is logged in `locus gates`.
- **Answers that miss.** A threshold set before the distribution is recorded admits nothing or
  everything; A2 records first, then sets it. `f` on an answer card feeds this back.
- **A habit that does not form.** The measure (A7) is the test. If the briefs go unread, the fix
  is the brief (shorter, closer to his work), found with him, not more features.
- **`lastOpenedPage` arrives only when a bundle is fetched.** Capture fetches a bundle when its
  sha changes; an opening with no new ink may not change it. If the page lags, his furthest mark
  is the fallback, and the shelf says which it used.
- **Cost.** One brief a night on Sonnet through the Batch API, plus answers; inside the credit's
  pace (`credit_allows`), shown in Budget.

## Progress

- 24 Dec, backend built (commits 82893ac, a04da2f, 23cf356, df09bf7; 906 tests pass, the one
  failure is the date-bound briefs fixture that predates this spec). Not yet deployed: the push
  waits on him.
- **A1** `locus/heuris/shelf.py`: the `shelf` ledger table, seeded with Jump's five
  (record:mail:personal/12672); position is the larger of the tablet's `lastOpenedPage` and his
  furthest mark unless he set it; chapters from the PDF's table of contents. A paper beside the
  book in In-Progress is not "his book" (100 pages or more, or on a reading list). On a copy of
  the live data: Advanced Portfolio Management, reading, "Chapter 9 Manage Your Losses, p. 163 of
  211", opened 26 Sep; the other four next, "not in your library".
- **A2** `locus/heuris/margin.py`: intents restarted (bare marks are `important` by rule; written
  marks classified on Haiku in batch); questions answered on Sonnet in batch over heuris
  (sources, notes, records, chats, docs, syllabi; never mail) plus up to three arXiv abstracts
  found by one small call that writes each question's search; every source checked after the
  call; gate `reading.answer`. A passage that holds his own question is not evidence (his
  promoted reading notes quote it). Real run on three of his questions: information ratio
  against Sharpe, answered from papers; where the x^3/2 cost comes from, answered with the
  multiplication step labelled as inference and the book's "2/3" flagged; no momentum in
  Japan, parked (nothing in his library or on arXiv says why). On the live copy 13 questions
  sync (the summary's 77 counted every not_understood mark; most have no written question).
- **A3** answers: open, understood, unclear (a deeper second answer, and into the next learning
  brief's "Still unclear" section), parked (retried weekly when new material is indexed, three
  tries). MCP `answers` (read-only), `answer_mark`.
- **A4** `locus/heuris/reading_brief.py`: plan (3 arXiv searches), research, write (Sonnet),
  every [P#]/[L#] key and locus pointer checked, a part that fails is left out; answers and
  ideas come from code, not the model; sent to `Reading/Digest` after 15:00 by `locus reading
  tick` on `locus-reading.timer` (hourly at :20). Dry run on today's real context: about 1,500
  words, a weighted null space fitting paper tied to his B15 notes, a connection to his curve
  bootstrapping session, three of his ideas offered again, and "carry on with Chapter 9 from
  p. 163". **Deviation:** briefs are never moved to `Reading/Finished` (loop_b ingests that
  folder as books he chose); they stay in `Reading/Digest`.
- **A5** a brief is a sent document (`device.place`), so his marks on it are captured with their
  passage and flow through A2 and A3.
- **A3b** the Answers screen (d61b529): `R` from Home; `y` Understood, `n` Still unclear with an
  optional note, `u` takes it back; held as pending until the server shows it, every decision in
  the actions log. Fixture: two of his real questions answered by the real prompt and verifier.
  Not yet drawn against the live server.
- **A6** MCP `tonight`, `reading_shelf`, `reading_shelf_set`; the Answers widget (artifact
  a5ee8961, a list of his questions, a tap opens the answer, Understood / Still unclear, undo) and
  Tonight's read (be86e0ea, the page to carry on from on a bar of the book, the brief's state,
  Lock Screen) made 24 Dec from real `answers` and `tonight` output; he places them.
- **A7** reading is a sixth kind on Activity (documents marked a day, answers decided; this week
  as evenings); `locus status` names a brief that did not arrive.
- Not built: a card offered on Understood (belongs to plan step 15).

## Report
