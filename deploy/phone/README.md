# Review on the phone (spec R, R4)

- `review/index.html`: the review page, a private Claude artifact ("Review",
  https://claude.ai/artifact/7eTME6TZkFxbjBdADv8B6a) with the `mcp` capability on the `locus`
  connector (`learning_queue`, `learning_review`). Republish with publish_files to slug
  35d196e4-9840-426c-aa6f-d43946c773d3.
- `widget/`: the iPhone widget ("Review cards", https://claude.ai/artifact/37PtjgQDC9n1HEgSnAwdjq,
  slug 1116d8fe-9579-46ee-8ca1-f251a4de94a4), built and checked with the iphone-widget-builder
  skill. Widgets cannot open claude.ai pages, so medium and larger sizes review in the widget
  itself. `replies.json`, `preview.json`, `index.html` and `start.js` are the checker's and are
  not kept (they hold real card text or are regenerated).
