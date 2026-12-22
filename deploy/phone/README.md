# Locus on the phone: Review, activity, next block

- `review/index.html`: the review page, a private Claude artifact ("Review",
  https://claude.ai/artifact/7eTME6TZkFxbjBdADv8B6a) with the `mcp` capability on the `locus`
  connector (`learning_queue`, `learning_review`). Republish with publish_files to slug
  35d196e4-9840-426c-aa6f-d43946c773d3.
- `widget/`: the iPhone widget ("Review cards", https://claude.ai/artifact/37PtjgQDC9n1HEgSnAwdjq,
  slug 1116d8fe-9579-46ee-8ca1-f251a4de94a4), built and checked with the iphone-widget-builder
  skill. Widgets cannot open claude.ai pages, so medium and larger sizes review in the widget
  itself. `replies.json`, `preview.json`, `index.html` and `start.js` are the checker's and are
  not kept (they hold real card text or are regenerated).
- `activity/`: the iPhone widget "Locus activity" (https://claude.ai/artifact/4eqvFEuLKDTb8x85CgSj8t,
  slug 1d94150f-f3c4-48a0-a0d4-c116bff90a69): one square a day, shaded by what he did across
  locus (MCP `activity`, read-only: Review grades and session moments, his chat turns, commits,
  mail sent, notes), weeks as columns from Monday; large sizes add each kind's weekly bars.
- Both Review surfaces send a card back to be reworded (`learning_review` action `rework`):
  the page's "Reword" with an optional note, the widget's pencil once the answer shows.
- `next/`: the iPhone widget "Next block" (https://claude.ai/artifact/1BKcq2KYdBDTV5mrZNEQ8z,
  slug 0170e949-a449-42e3-aa5d-391e91b0aea3): what is on now (time left, live) or next (its time,
  or a live countdown within the hour), its goal for a learning block, the next 12 hours as a
  strip; larger sizes list what comes after. Reads MCP `next_up` (read-only, kairosd's events,
  the family's left out).
