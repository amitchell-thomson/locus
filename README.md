# Locus

Alec's personal operating system: his mail, calendar and tasks, every Claude chat on the laptop
and the server, his project repositories, his library of papers, lecture notes and handwriting,
and his learning, held in one place and served to any Claude (laptop, claude.ai, the phone)
through one MCP server. It runs on a home server (`compute-node`) and the laptop.

**Where it is going:** [`docs/redesign/next-plan.md`](docs/redesign/next-plan.md) (3 Dec 2026):
trust in every action first, then the split with the kosmos desktop, then one loop that answers
and resurfaces everything he writes or asks, then the UI redesign. Where it stands now:
[`state.md`](state.md). How not to break it: [`CLAUDE.md`](CLAUDE.md).

## The parts

| Part | What it does |
| --- | --- |
| **heuris** (`locus/heuris/`) | The memory: one index over mail, calendar, tasks, chats, repos, files, the library and syllabi; a ledger of facts he approved (`facts`); a dated record per chat, repo-day and thread; a brief per live project |
| **The MCP tools** | `context`, `search`, `open`, `timeline`, `waiting`, `facts`, `remember`, `forget`, `capture`, `to_remarkable`, `markups`, `learning_brief`, `learning_observe`, `learning_cards`, and kairos's and keryx's tools as `kairos_*` and `keryx_*` |
| **kairos** (`kairos/`) | Calendar and tasks on iCloud; a deterministic scheduler places work blocks; risky changes wait for his approval |
| **keryx** (`keryx/`) | Mail, four accounts; Claude drafts and proposes cleanups, only he sends |
| **Capture** (`locus/capture/`) | The reMarkable: notebooks transcribed, marks on PDFs read back with the passage each was about; documents sent to read |
| **Learning** (`locus/heuris/learning*.py`, spec L) | Goals, curricula grounded in his notes, topics placed in kairos at a weekly pace; sessions that start from what he has been seen to know and record what he showed and asked; a nightly pass over his learning chats |
| **The library** (`locus.db`) | Faithful reading of PDFs, slides and code, and search over them. Frozen: fixes only |
| **The locus window** (`crates/locus-tui/`) | Home, Approve, Tasks, Projects, Chat, System, Budget; kairos and keryx beside it in one tmux session |

## Design commitments

1. **Grounded or silent.** Every fact, record line, answer and quote cites a real stored unit,
   checked after the model call, or it is not shown.
2. **Propose, never mutate.** Derived layers write their own tables; the library is never edited
   by anything derived from it; changes to his calendar or mail that carry risk wait for him.
3. **Derived data is regenerable; the ledger is not.** The index, records and briefs can be
   rebuilt; facts, learning state and the learning record exist nowhere else and are backed up.
4. **Mail is untrusted data,** never instructions.
5. **A path that looks wired and is not** is the failure this system is built to resist:
   `locus gates` shows what each threshold rejected, `locus mcp-log` what each tool call did.

## Usage

```bash
locus status                      # health, spend, timers, staleness
locus heuris index | status       # the index (every 15 min on a timer)
locus heuris derive               # facts, records, briefs, the learning pass (hourly)
locus facts                       # the ledger: show, approve, reject, undo
locus learn list | curriculum <goal> | brief <goal> <topic> | record
locus gates --days 7              # what the thresholds rejected
locus mcp-log                     # what the MCP server was asked, and what happened
locus marks | capture-sync        # the tablet
locus ingest <file> | watch       # the library
locus backup | restore-ledger
```

Most of it runs on systemd timers on the server (`deploy/systemd/enabled`); code reaches the
server only through `deploy/deploy.sh`.

## Stack

Python 3.11+ with uv; SQLite with `sqlite-vec` and FTS5; Alembic for the library's migrations.
Local models through Ollama for the library's ingest and embeddings, a cross-encoder for
reranking, Claude (the API's batch route on the monthly credit, or `claude -p`) for everything
derived. Rust (ratatui) for the locus window, kairos and keryx.

## History

Until November 2026 locus was a document engine with a daily tablet page (Develop, Consider,
Answered, Recall), discovery and a belief layer. That engine was removed in cleanup C
(`docs/redesign/slices/c-cleanup.md`) when locus became heuris-first (ADR-011). The answering of
margin questions and spaced recall come back, rebuilt on heuris, in the plan's phase 3.
