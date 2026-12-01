//! MCP server (Streamable HTTP, stateless). Every write goes through the
//! same engine and risk policy as the HTTP API, with author = claude.
//! **There is deliberately no approve tool.**

use crate::engine::{Engine, EngineError};
use crate::http::AppState;
use chrono::{DateTime, Duration, Utc};
use kairos_core::api;
use kairos_core::changeset::{Status, WriteResult};
use kairos_core::model::Author;
use kairos_core::task::TaskStatus;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::{ErrorData, ServerHandler, schemars, tool, tool_handler, tool_router};
use serde::{Deserialize, Serialize};

pub const INSTRUCTIONS: &str = "kairos manages Alec's calendar (iCloud is the source of truth) and his tasks.\n\
RISK POLICY (decided by the server, never by you): low-risk changes are applied immediately and can be undone \
(task blocks, tasks, due dates, new one-off events that don't clash even if they start within 2 hours, moving one of Alec's one-off events \
within the same day when it clashes with nothing, re-keying events kairos created, unpinning work blocks). High-risk \
changes are QUEUED FOR ALEC'S APPROVAL (status=pending): moving an event Alec created to another day, editing or deleting it, invitations (events with attendees), \
anything recurring (a lecture series is changed as a whole: say so), anything else starting within 2 hours (except the scheduler's own work blocks), events that clash with fixed events, sharing to Family, \
removing due dates, dropping tasks, or more than 8 operations at once (the scheduler's own blocks don't count). Writes to Family (except share_to_family) and \
to read-only imports (Google feeds, holidays) are refused. You cannot approve changes: tell Alec what is pending and \
let him approve it in locus's Approve. Every write returns {changeset_id, risk, status, summary}.\n\
WHEN HE ASKS, DO IT: if Alec asks you to plan, schedule, add or move something, make the writes and call plan; \
don't stop to ask first. Small scheduling applies at once and can be undone, by his choice (10 Nov: \"if I ask \
for something it should just happen\"). Then say what you changed. Add nothing he did not ask for, and no task that \
only restates what an event is for (a \"settle team\" task before the team-formation session).\n\
SCHEDULING: don't hand-place work blocks. Create/update tasks saying what each is for (locus: a registry id \
such as b15, millennium or quast; the key Studies, Projects or Careers with no locus for something general \
in that area: general prep for the application process, a project too new for the registry, study for no one course; \
or the key Errands, Sport, Social for personal things), an estimate (how long in \
total) and a due date (the task's own attribute: no calendar event is made); how it is planned follows from the \
estimate (an hour or less in one go, a short Errands task as a chore in a gap, longer in 2–3 h blocks, a course's \
sheet 5 h by default), so leave kind unset unless Alec says otherwise. Then call plan; the deterministic scheduler spreads work over the days before the due date, moves it \
out of the way of new events by itself, and reports shortfalls (\"2.5 h short before Fri 17:00\") with options and \
squeezes (\"40 min squeezed into a short gap\", \"…into the last 2 h before Fri 17:00\": fits, but only just) and \
learned estimates (\"planning 6 h for 4 h left\") — relay those honestly. Tasks never finish by \
themselves: an open task with remaining_min 0 has used its planned time — ask Alec whether it's finished \
(complete_task) or how much more it needs (update_task remaining_min). CHECK-INS: when Alec says how a block went \
(\"only managed 20 min of furniture\"), find it with list_checkins and record it with checkin; work outside a block is \
log_work. Unanswered blocks wait, and count as done after a week. Only create a specific block when Alec asks for a specific slot (create_event with \
task_id makes a pinned block). A block Alec moved by hand is pinned and every plan keeps it; when a plan change \
leaves one in the wrong place, unpin_blocks hands it back to the scheduler (low risk, undoable) rather than deleting it.\n\
PROJECTS: kairos's projects are the locus registry's repos (taxonomy/registry.toml): one list for every app, \
so create_project only accepts a registry name, and a repo added to the registry appears by itself. list_projects \
shows each with time spent this week/month: time measured from Alec's Claude sessions in that repo (no check-in) plus \
checked-in blocks of tasks that belong to it (create_task project=…). To set time aside for a project, plan a task for \
it.\n\
TIMES: ISO 8601 ('2026-10-16T17:00', with or without offset; Europe/London assumed) or plain dates for all-day; \
natural forms like 'fri 17:00' also work but ambiguous input is rejected. Keys: {KEYS}.\n\
BULK: for more than one event, find them with search_events, then make ONE update_events / delete_events / \
move_events call with a plain-English summary — never loop the single-event tools (each would be a separate \
approval). For deletions or large/ambiguous batches, show Alec the plan (counts + a few before/after examples) \
first unless he already said exactly what to do. A batch is one approval and one undo.";

#[derive(Clone)]
pub struct KairosMcp {
    st: AppState,
    tool_router: ToolRouter<Self>,
    /// INSTRUCTIONS with the configured keys filled in.
    instructions: String,
}

/// The instructions with the configured keys ("Studies, Projects, Careers, and Personal's streams …").
pub fn instructions(cfg: &kairos_core::config::Config) -> String {
    let mut keys = cfg.keys.clone();
    keys.sort_by_key(|k| k.index);
    let inbox = cfg.default_key().map(|k| k.name.clone());
    let name = |k: &kairos_core::config::KeyDef| {
        if Some(&k.name) == inbox.as_ref() {
            format!("{} (default)", k.name)
        } else {
            k.name.clone()
        }
    };
    let mut list: Vec<String> = keys.iter().filter(|k| k.area.is_none()).map(name).collect();
    let streams: Vec<String> = keys.iter().filter(|k| k.area.is_some()).map(name).collect();
    if !streams.is_empty() {
        list.push(format!(
            "and Personal's streams {} (Family is the shared calendar)",
            streams.join(", ")
        ));
    }
    INSTRUCTIONS.replace("{KEYS}", &list.join(", "))
}

fn ok_json<T: Serialize>(v: &T) -> Result<CallToolResult, ErrorData> {
    let text = serde_json::to_string_pretty(v).map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

/// Engine errors become tool errors Claude can read (not protocol errors).
fn tool_err(e: EngineError) -> CallToolResult {
    let mut msg = e.to_string();
    if let EngineError::Conflict { diff, .. } = &e
        && !diff.is_empty()
    {
        msg.push_str(&format!("\n{diff}"));
    }
    CallToolResult::error(vec![ContentBlock::text(msg)])
}

impl KairosMcp {
    pub fn new(st: AppState) -> Self {
        let instructions = st.engine.lock().map(|e| instructions(&e.cfg)).unwrap_or_default();
        KairosMcp {
            st,
            tool_router: Self::tool_router(),
            instructions,
        }
    }

    async fn run<T: Serialize + Send + 'static>(
        &self,
        f: impl FnOnce(&mut Engine) -> Result<T, EngineError> + Send + 'static,
    ) -> Result<CallToolResult, ErrorData> {
        let eng = self.st.engine.clone();
        let r = tokio::task::spawn_blocking(move || {
            let mut g = eng
                .lock()
                .map_err(|_| EngineError::BadRequest("engine lock poisoned".into()))?;
            f(&mut g)
        })
        .await
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        match r {
            Ok(v) => ok_json(&v),
            Err(e) => Ok(tool_err(e)),
        }
    }
}

fn window(
    e: &Engine,
    from: Option<&str>,
    to: Option<&str>,
    default_days: i64,
) -> Result<(DateTime<Utc>, DateTime<Utc>), EngineError> {
    let now = e.now();
    let tz = e.tz();
    let p = |s: &str| -> Result<DateTime<Utc>, EngineError> {
        Ok(match api::parse_time(s, tz, now)? {
            api::TimeIn::At(t) => t,
            api::TimeIn::Date(d) => kairos_core::time::resolve_local(d.and_time(chrono::NaiveTime::MIN), tz),
        })
    };
    let from = from.map(p).transpose()?.unwrap_or(now);
    let to = to.map(p).transpose()?.unwrap_or(from + Duration::days(default_days));
    if to <= from || to - from > Duration::days(400) {
        return Err(EngineError::BadRequest(
            "bad window (to must be after from, max 400 days)".into(),
        ));
    }
    Ok((from, to))
}

#[derive(Debug, Deserialize, schemars::JsonSchema, Default)]
pub struct ListEventsArgs {
    /// Window start (default now).
    pub from: Option<String>,
    /// Window end (default from + 7 days).
    pub to: Option<String>,
    /// Overlays to include: personal, family, background, imported (default personal+family).
    pub overlays: Option<Vec<String>>,
    /// Keys to include (default all).
    pub keys: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema, Default)]
pub struct WorkedArgs {
    /// Range start, e.g. '2026-10-01' (default 28 days ago).
    pub from: Option<String>,
    /// Range end, exclusive, e.g. '2026-11-01' (default now).
    pub to: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FindFreeArgs {
    pub from: Option<String>,
    pub to: Option<String>,
    /// Minimum free minutes.
    pub duration_min: i64,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateEventArgs {
    pub title: String,
    /// Start time, or a date for all-day.
    pub start: String,
    pub end: Option<String>,
    pub duration_min: Option<u32>,
    /// Key (default Personal).
    pub key: Option<String>,
    pub location: Option<String>,
    pub description: Option<String>,
    /// Alarm offsets, minutes before start.
    pub alarms: Option<Vec<i64>>,
    /// Make this a pinned work block for this task (only when Alec asked for this exact slot).
    pub task_id: Option<String>,
    /// Repeat: "week" or "day" (from start; weekly keeps the start's weekday).
    pub repeat_every: Option<String>,
    /// With repeat_every: only during term time (one series per term, from constraints.toml).
    pub term_only: Option<bool>,
    /// With repeat_every: last date (inclusive); omit for no end (or the end of the last term).
    pub repeat_until: Option<String>,
    /// The locus item it belongs to: a registry id (an application like "millennium", a course
    /// like "b15", a repo like "quast"). "" clears it. Not a calendar edit.
    pub locus: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UpdateEventArgs {
    pub uid: String,
    /// Source id if the UID exists in several calendars.
    pub source: Option<String>,
    pub title: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub duration_min: Option<u32>,
    /// Empty string clears it.
    pub location: Option<String>,
    /// Notes (DESCRIPTION). Empty string clears them.
    pub description: Option<String>,
    /// Alec isn't going (true) or is again (false): greyed, and no longer blocks his time.
    /// Not a calendar edit (kairos's own record), so it never needs approval.
    pub not_going: Option<bool>,
    /// The locus item it belongs to: a registry id (an application like "millennium", a course
    /// like "b15", a repo like "quast"). "" clears it. Not a calendar edit.
    pub locus: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct EventRefArgs {
    pub uid: String,
    pub source: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MoveEventArgs {
    pub uid: String,
    pub source: Option<String>,
    /// Destination key.
    pub key: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema, Default)]
pub struct SearchEventsArgs {
    /// Words that must all appear in the title (case-insensitive), e.g. "B10 lecture".
    pub query: Option<String>,
    /// Text that must appear in the location.
    pub location: Option<String>,
    /// Only these keys (e.g. ["Studies"], or an area: ["Personal"] = its streams). Default: all of Alec's keys.
    pub keys: Option<Vec<String>>,
    /// Also search the shared Family calendar (read-only except share). Default false.
    pub include_family: Option<bool>,
    /// Window start (default today).
    pub from: Option<String>,
    /// Window end (default from + 180 days).
    pub to: Option<String>,
    /// Max rows (default 300, max 1000).
    pub limit: Option<usize>,
    /// Skip this many rows (paging).
    pub offset: Option<usize>,
}

/// One row per event (a recurring series is one row with its occurrence count).
#[derive(Debug, Serialize)]
pub struct SearchRow {
    pub uid: String,
    pub source: String,
    pub key: Option<String>,
    pub title: String,
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// First occurrence in the window (local time, or a date for all-day).
    pub start: String,
    pub end: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub recurring: bool,
    #[serde(skip_serializing_if = "is_one")]
    pub occurrences: usize,
    /// "alec", "claude", "scheduler", or absent = made outside kairos (phone/Calendar.app/import).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
}

fn is_one(n: &usize) -> bool {
    *n == 1
}

#[derive(Debug, Serialize)]
pub struct SearchResp {
    pub total: usize,
    pub offset: usize,
    pub rows: Vec<SearchRow>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct EventRefArg {
    pub uid: String,
    /// Source id from search_events (optional; the UID usually suffices).
    pub source: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct EventEditArg {
    pub uid: String,
    pub source: Option<String>,
    pub title: Option<String>,
    /// New start (ISO local time, or a date for all-day).
    pub start: Option<String>,
    pub end: Option<String>,
    pub duration_min: Option<u32>,
    /// Empty string clears it.
    pub location: Option<String>,
    /// Notes (DESCRIPTION). Empty string clears them.
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UpdateEventsArgs {
    /// One entry per event; only the fields given change.
    pub updates: Vec<EventEditArg>,
    /// What the batch does, in Alec's words, shown in his approval list
    /// (e.g. "Move room codes from titles into location").
    pub summary: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DeleteEventsArgs {
    pub events: Vec<EventRefArg>,
    /// What the batch does (e.g. "Remove lectures for modules Alec doesn't take: B12, B18").
    pub summary: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UnpinBlocksArgs {
    /// The pinned work blocks to hand back (uid from list_events or search_events).
    pub events: Vec<EventRefArg>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MoveEventsArgs {
    pub events: Vec<EventRefArg>,
    /// Destination key.
    pub key: String,
    pub summary: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema, Default)]
pub struct ListTasksArgs {
    /// open (default) | done | dropped | all
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateTaskArgs {
    pub title: String,
    pub key: String,
    /// Normally leave unset: how it is planned follows from the estimate and what it is for
    /// (ADR-009). Only to override: sheet | coursework | admin | chore.
    pub kind: Option<String>,
    /// Estimated minutes of work (omit to use the type's default).
    pub estimate_min: Option<u32>,
    /// Due date: date (end of that day) or time. The task's attribute, drawn as ⚑ on its day;
    /// no calendar event is made.
    pub due: Option<String>,
    pub earliest_start: Option<String>,
    /// 1 high … 3 low (default 2).
    pub priority: Option<u8>,
    pub splittable: Option<bool>,
    pub min_chunk_min: Option<u32>,
    pub max_chunk_min: Option<u32>,
    /// morning | afternoon | evening
    pub preferred_window: Option<String>,
    pub notes: Option<String>,
    /// The project it belongs to (id or name; "" = none on update).
    pub project: Option<String>,
    /// The locus item it belongs to: a registry id (an application like "millennium", a course
    /// like "b15", a repo like "quast"). "" clears it. Not a calendar edit.
    pub locus: Option<String>,
    /// Plan it before this event (its uid from search_events), e.g. prep before an interview:
    /// due at the event's start, and it follows the event when that moves. "" clears.
    pub before: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UpdateTaskArgs {
    /// Task id or unique title prefix.
    pub id: String,
    pub title: Option<String>,
    /// Task type (sheet | coursework | admin | chore): resets block sizes.
    pub kind: Option<String>,
    pub key: Option<String>,
    pub estimate_min: Option<u32>,
    pub remaining_min: Option<u32>,
    /// Empty string clears the due date.
    pub due: Option<String>,
    /// Reopen a finished task (Alec says it wasn't finished); give remaining_min too.
    pub reopen: Option<bool>,
    pub priority: Option<u8>,
    pub splittable: Option<bool>,
    pub min_chunk_min: Option<u32>,
    pub max_chunk_min: Option<u32>,
    pub preferred_window: Option<String>,
    pub notes: Option<String>,
    /// The project it belongs to (id or name; "" = none on update).
    pub project: Option<String>,
    /// The locus item it belongs to: a registry id (an application like "millennium", a course
    /// like "b15", a repo like "quast"). "" clears it. Not a calendar edit.
    pub locus: Option<String>,
    /// Plan it before this event (its uid from search_events), e.g. prep before an interview:
    /// due at the event's start, and it follows the event when that moves. "" clears.
    pub before: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CompleteTaskArgs {
    pub id: String,
    /// Actual minutes spent (for estimate calibration).
    pub actual_min: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DeadlineArgs {
    pub title: String,
    pub due: String,
    pub key: String,
    pub task_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema, Default)]
pub struct PlanArgs {
    /// Preview without writing.
    pub dry_run: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema, Default)]
pub struct ListChangesetsArgs {
    /// pending | applied | rejected | undone | failed
    pub status: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CheckinArgs {
    /// The work block's uid (from list_checkins).
    pub block_uid: String,
    /// done | partial | missed | finished (done, and the whole task is finished) |
    /// longer (took more than planned: actual_min spent, remaining_min still needed).
    pub outcome: String,
    /// Minutes actually worked (partial: required; done: if not the planned time).
    pub actual_min: Option<u32>,
    /// What's left of the task now, if Alec says (0 = finished).
    pub remaining_min: Option<u32>,
    /// Plan what's left no earlier than this (date or time), if Alec says.
    pub not_before: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LogWorkArgs {
    /// Task id or unique title prefix.
    pub id: String,
    /// Minutes Alec worked on it outside a planned block (ending now).
    pub minutes: u32,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct StartTaskArgs {
    /// Task id or unique title prefix.
    pub id: String,
    /// How long (default: a full block of the task's type).
    pub minutes: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateProjectArgs {
    pub name: String,
    /// active (default: working on it now) | next (should be soon) | paused | done
    pub status: Option<String>,
    /// One line: what it is, or the next step.
    pub note: Option<String>,
    /// The calendar its tasks' work goes in (default Projects), e.g. Studies.
    pub key: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UpdateProjectArgs {
    /// Project id or name.
    pub id: String,
    pub name: Option<String>,
    /// active | next | paused | done
    pub status: Option<String>,
    pub note: Option<String>,
    /// The calendar its tasks' work goes in ("" = Projects).
    pub key: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct IdArgs {
    pub id: String,
}

#[tool_router]
impl KairosMcp {
    #[tool(
        description = "List events in a window (all calendars, duplicates included with their source/overlay). Read-only."
    )]
    async fn list_events(&self, Parameters(a): Parameters<ListEventsArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            let (from, to) = window(e, a.from.as_deref(), a.to.as_deref(), 7)?;
            let overlays: Vec<String> = a.overlays.unwrap_or_else(|| vec!["personal".into(), "family".into()]);
            let keys = a.keys.map(|k| e.cfg.keys_named(&k));
            let evs: Vec<_> = e
                .events(from, to)?
                .into_iter()
                .filter(|i| overlays.iter().any(|o| o.eq_ignore_ascii_case(i.overlay.as_str())))
                .filter(|i| {
                    keys.as_ref()
                        .is_none_or(|k| i.colour_key().is_some_and(|ck| k.contains(&ck.to_lowercase())))
                })
                .collect();
            Ok(api::EventsResp { from, to, events: evs })
        })
        .await
    }

    #[tool(
        description = "Search Alec's events: title words, location, keys, date window (default today → +180 days). Returns compact rows (uid, source, key, title, location, start, end), one per event; recurring series appear once with an occurrence count. Use this before bulk edits. Read-only."
    )]
    async fn search_events(&self, Parameters(a): Parameters<SearchEventsArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            let today = e.now().with_timezone(&e.tz()).date_naive().to_string();
            let from = a.from.clone().unwrap_or(today);
            let (from, to) = window(e, Some(&from), a.to.as_deref(), 180)?;
            let tz = e.tz();
            let words: Vec<String> = a
                .query
                .as_deref()
                .unwrap_or("")
                .split_whitespace()
                .map(str::to_lowercase)
                .collect();
            let loc = a.location.as_deref().map(str::to_lowercase);
            let keys = a.keys.map(|k| e.cfg.keys_named(&k));
            let family = a.include_family.unwrap_or(false);
            let mut rows: Vec<SearchRow> = Vec::new();
            let mut seen: std::collections::HashMap<(String, String), usize> = Default::default();
            for i in e.events(from, to)? {
                let ok_overlay = match i.overlay {
                    kairos_core::config::Overlay::Personal => true,
                    kairos_core::config::Overlay::Family => family,
                    _ => false,
                };
                if !ok_overlay || i.source == "test" {
                    continue;
                }
                let t = i.title.to_lowercase();
                if !words.iter().all(|w| t.contains(w.as_str())) {
                    continue;
                }
                if let Some(l) = &loc
                    && !i
                        .location
                        .as_deref()
                        .is_some_and(|x| x.to_lowercase().contains(l.as_str()))
                {
                    continue;
                }
                if let Some(k) = &keys
                    && !i.colour_key().is_some_and(|ck| k.contains(&ck.to_lowercase()))
                {
                    continue;
                }
                let id = (i.source.clone(), i.uid.clone());
                if let Some(&n) = seen.get(&id) {
                    rows[n].occurrences += 1;
                    continue;
                }
                let fmt = |t: DateTime<Utc>| t.with_timezone(&tz).format("%Y-%m-%dT%H:%M").to_string();
                let (start, end) = match i.span {
                    kairos_core::model::Span::AllDay { start, end } => (start.to_string(), end.to_string()),
                    kairos_core::model::Span::Timed { start, end } => (fmt(start), fmt(end)),
                };
                seen.insert(id, rows.len());
                rows.push(SearchRow {
                    uid: i.uid.clone(),
                    source: i.source.clone(),
                    key: i.colour_key().map(String::from),
                    title: i.title.clone(),
                    location: i.location.clone(),
                    notes: i.description.clone(),
                    start,
                    end,
                    recurring: i.recurring,
                    occurrences: 1,
                    created_by: i.meta.created_by.map(|a| a.as_str().to_string()),
                });
            }
            let total = rows.len();
            let offset = a.offset.unwrap_or(0);
            let limit = a.limit.unwrap_or(300).min(1000);
            let rows = rows.into_iter().skip(offset).take(limit).collect();
            Ok(SearchResp { total, offset, rows })
        })
        .await
    }

    #[tool(
        description = "Edit many events in ONE changeset (one approval for Alec, one undo). Use for any change to more than one event, e.g. moving room codes from titles into the location field. Give each event's uid (from search_events) and only the fields that change. Changes to events Alec made himself, recurring series, or > 8 events are queued for his approval — tell him what is pending and how many events."
    )]
    async fn update_events(&self, Parameters(a): Parameters<UpdateEventsArgs>) -> Result<CallToolResult, ErrorData> {
        let updates: Vec<api::EventUpdate> = a
            .updates
            .into_iter()
            .map(|u| api::EventUpdate {
                uid: u.uid,
                source: u.source,
                change: api::UpdateEventReq {
                    title: u.title,
                    start: u.start,
                    end: u.end,
                    duration_min: u.duration_min,
                    location: u.location,
                    description: u.description,
                    blocking: None,
                    not_going: None,
                    locus: None,
                },
            })
            .collect();
        self.run(move |e| {
            e.update_events(Author::Claude, &updates, Some(&a.summary))
                .map(|c| WriteResult::from(&c))
        })
        .await
    }

    #[tool(
        description = "Delete many events in ONE changeset (one approval, one undo restores all). E.g. remove lectures for modules Alec doesn't take. Deleting events Alec made himself is queued for his approval."
    )]
    async fn delete_events(&self, Parameters(a): Parameters<DeleteEventsArgs>) -> Result<CallToolResult, ErrorData> {
        let evs: Vec<(Option<String>, String)> = a.events.into_iter().map(|r| (r.source, r.uid)).collect();
        self.run(move |e| {
            e.delete_events(Author::Claude, &evs, Some(&a.summary))
                .map(|c| WriteResult::from(&c))
        })
        .await
    }

    #[tool(
        description = "Unpin work blocks: hand them back to the scheduler. A work block Alec moved by hand is pinned (the scheduler and every replan, including a learning re-spread, keep it where he put it). Use this for a block he moved by hand that a plan change has since left in the wrong place: in a paused week, before the topic it depends on, past what its task still needs. Do this instead of deleting the block. Only kairos's own pinned mark changes, so it is low risk and applied at once: ONE changeset for all the blocks, one undo puts the pins back. Their tasks are then replanned afresh, so the blocks may move or go. Say which blocks you unpinned and what the replan did. Blocks that have started cannot be unpinned, and blocks that are not pinned are skipped."
    )]
    async fn unpin_blocks(&self, Parameters(a): Parameters<UnpinBlocksArgs>) -> Result<CallToolResult, ErrorData> {
        let evs: Vec<(Option<String>, String)> = a.events.into_iter().map(|r| (r.source, r.uid)).collect();
        self.run(move |e| e.unpin_blocks(Author::Claude, &evs).map(|c| WriteResult::from(&c)))
            .await
    }

    #[tool(
        description = "Re-key many events (move them to another key's calendar) in ONE changeset (one approval, one undo)."
    )]
    async fn move_events(&self, Parameters(a): Parameters<MoveEventsArgs>) -> Result<CallToolResult, ErrorData> {
        let evs: Vec<(Option<String>, String)> = a.events.into_iter().map(|r| (r.source, r.uid)).collect();
        self.run(move |e| {
            e.move_events_labelled(Author::Claude, &evs, &a.key, Some(&a.summary))
                .map(|c| WriteResult::from(&c))
        })
        .await
    }

    #[tool(
        description = "Find free slots of at least duration_min inside the day window (fixed events and task blocks count as busy). Read-only."
    )]
    async fn find_free(&self, Parameters(a): Parameters<FindFreeArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            let (from, to) = window(e, a.from.as_deref(), a.to.as_deref(), 7)?;
            e.find_free(from, to, a.duration_min.max(5))
        })
        .await
    }

    #[tool(
        description = "Create an event in a key calendar — one-off, or repeating (repeat_every week|day, optionally term_only for term time, or until a date). One-offs are low risk (applied) if they don't clash with a fixed event and start >2 h from now; repeating events and anything else are queued for Alec's approval."
    )]
    async fn create_event(&self, Parameters(a): Parameters<CreateEventArgs>) -> Result<CallToolResult, ErrorData> {
        let req = api::CreateEventReq {
            title: a.title,
            start: a.start,
            end: a.end,
            duration_min: a.duration_min,
            key: a.key,
            location: a.location,
            description: a.description,
            alarms: a.alarms,
            task_id: a.task_id,
            repeat: a.repeat_every.map(|every| api::Repeat {
                every: Some(every),
                term_only: a.term_only.unwrap_or(false),
                until: a.repeat_until,
            }),
            locus: a.locus,
        };
        self.run(move |e| e.create_event(Author::Claude, &req).map(|c| WriteResult::from(&c)))
            .await
    }

    #[tool(
        description = "Change an event's title/time/location/notes. Events Alec created himself (phone/Calendar.app), recurring events and imminent events are queued for his approval."
    )]
    async fn update_event(&self, Parameters(a): Parameters<UpdateEventArgs>) -> Result<CallToolResult, ErrorData> {
        let req = api::UpdateEventReq {
            title: a.title,
            start: a.start,
            end: a.end,
            duration_min: a.duration_min,
            location: a.location,
            description: a.description,
            blocking: None,
            not_going: a.not_going,
            locus: a.locus,
        };
        self.run(move |e| {
            e.update_event(Author::Claude, a.source.as_deref(), &a.uid, &req)?
                .map(|c| WriteResult::from(&c))
                .ok_or_else(|| EngineError::BadRequest("nothing to change".into()))
        })
        .await
    }

    #[tool(description = "Delete an event. Deleting Alec's own events needs his approval.")]
    async fn delete_event(&self, Parameters(a): Parameters<EventRefArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            e.delete_event(Author::Claude, a.source.as_deref(), &a.uid)
                .map(|c| WriteResult::from(&c))
        })
        .await
    }

    #[tool(
        description = "Re-key an event: move it to another key's calendar (keeps its UID). Low risk only for events kairos created."
    )]
    async fn move_event(&self, Parameters(a): Parameters<MoveEventArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            e.move_event(Author::Claude, a.source.as_deref(), &a.uid, &a.key)
                .map(|c| WriteResult::from(&c))
        })
        .await
    }

    #[tool(
        description = "Move an event from a personal calendar into the shared Family calendar. Always queued for Alec's approval."
    )]
    async fn share_to_family(&self, Parameters(a): Parameters<EventRefArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            e.share_to_family(Author::Claude, a.source.as_deref(), &a.uid)
                .map(|c| WriteResult::from(&c))
        })
        .await
    }

    #[tool(description = "List tasks (default: open), ordered by due date.")]
    async fn list_tasks(&self, Parameters(a): Parameters<ListTasksArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            let st = match a.status.as_deref() {
                None | Some("open") => Some(TaskStatus::Open),
                Some("all") => None,
                Some(s) => {
                    Some(TaskStatus::parse(s).ok_or_else(|| EngineError::BadRequest(format!("bad status {s:?}")))?)
                }
            };
            Ok(e.db.tasks(st)?)
        })
        .await
    }

    #[tool(
        description = "Create a task with an estimate and an optional due date (the task's own; no calendar event). Low risk. Then runs the scheduler and returns the plan, including any shortfall."
    )]
    async fn create_task(&self, Parameters(a): Parameters<CreateTaskArgs>) -> Result<CallToolResult, ErrorData> {
        let req = api::CreateTaskReq {
            soft_due: None,
            after: None,
            ideal_chunk_min: None,
            asap: None,
            term_weekend_bias: None,
            group: None,
            title: a.title,
            key: a.key,
            estimate_min: a.estimate_min.unwrap_or(0),
            kind: a.kind,
            due: a.due,
            earliest_start: a.earliest_start,
            priority: a.priority,
            splittable: a.splittable,
            min_chunk_min: a.min_chunk_min,
            max_chunk_min: a.max_chunk_min,
            preferred_window: a.preferred_window,
            notes: a.notes,
            project: a.project,
            create_deadline: None,
            plan: Some(true),
            locus: a.locus,
            before: a.before,
        };
        self.run(move |e| e.create_task(Author::Claude, &req)).await
    }

    #[tool(
        description = "Update a task (estimate, remaining, due date, priority, chunking…). Low risk; replans afterwards."
    )]
    async fn update_task(&self, Parameters(a): Parameters<UpdateTaskArgs>) -> Result<CallToolResult, ErrorData> {
        let req = api::UpdateTaskReq {
            soft_due: None,
            after: None,
            ideal_chunk_min: None,
            asap: None,
            term_weekend_bias: None,
            group: None,
            title: a.title,
            kind: a.kind,
            reopen: a.reopen,
            key: a.key,
            estimate_min: a.estimate_min,
            remaining_min: a.remaining_min,
            due: a.due,
            earliest_start: None,
            priority: a.priority,
            splittable: a.splittable,
            min_chunk_min: a.min_chunk_min,
            max_chunk_min: a.max_chunk_min,
            preferred_window: a.preferred_window,
            notes: a.notes,
            project: a.project,
            plan: Some(true),
            locus: a.locus,
            before: a.before,
        };
        self.run(move |e| e.update_task(Author::Claude, &a.id, &req)).await
    }

    #[tool(description = "Mark a task done (logs estimate vs actual); its future blocks are removed by the replan.")]
    async fn complete_task(&self, Parameters(a): Parameters<CompleteTaskArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| e.complete_task(Author::Claude, &a.id, a.actual_min))
            .await
    }

    #[tool(
        description = "Work blocks waiting for a check-in (every unanswered past one, plus today's), with planned minutes and the task's remaining time. ask_remaining = ask Alec how much is left. Read-only."
    )]
    async fn list_checkins(&self) -> Result<CallToolResult, ErrorData> {
        self.run(|e| e.checkin_items()).await
    }

    #[tool(
        description = "Record what Alec says happened in a past work block: done, partial (with actual_min — the rest is planned again), missed (the block is removed and its time planned again), finished (done and the task is finished), or longer (took more than planned: actual_min spent, remaining_min he thinks it still needs, optionally not_before a date). Only record what Alec told you. Returns the replan."
    )]
    async fn checkin(&self, Parameters(a): Parameters<CheckinArgs>) -> Result<CallToolResult, ErrorData> {
        let req = api::CheckinReq {
            block_uid: a.block_uid,
            outcome: a.outcome,
            actual_min: a.actual_min,
            remaining_min: a.remaining_min,
            not_before: a.not_before,
        };
        self.run(move |e| e.checkin(Author::Claude, &req)).await
    }

    #[tool(
        description = "Log work Alec did on a task outside a planned block (a ✓ block ending now); the rest is replanned."
    )]
    async fn log_work(&self, Parameters(a): Parameters<LogWorkArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| e.log_work(Author::Claude, &a.id, a.minutes)).await
    }

    #[tool(
        description = "Alec is starting a task now: puts a block from now and moves the task's other blocks to fit."
    )]
    async fn start_task(&self, Parameters(a): Parameters<StartTaskArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| e.start_task(Author::Claude, &a.id, a.minutes)).await
    }

    #[tool(
        description = "Alec's projects (active = working on now, next = should be soon, paused, done) with time spent this week / last 30 days (measured Claude sessions in its repository and checked-in blocks of its tasks, overlaps counted once), last worked and the next block of its tasks. Read-only."
    )]
    async fn list_projects(&self) -> Result<CallToolResult, ErrorData> {
        self.run(|e| e.projects()).await
    }

    #[tool(
        description = "Time Alec worked on each project over ANY range (\"last month\", \"October\", \"since the 1st\"): hours per project in total and by week, measured from his Claude sessions in each project's repository (no check-in needed; overlaps counted once). Kept for eight weeks: an earlier range says what is not measured. Read-only. For planned time, list_events/list_tasks."
    )]
    async fn worked(&self, Parameters(a): Parameters<WorkedArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            let now = e.now();
            let from_s = a.from.clone().unwrap_or_else(|| (now - Duration::days(28)).format("%Y-%m-%d").to_string());
            let (from, to) = window(e, Some(&from_s), a.to.as_deref(), 28)?;
            let to = if a.to.is_none() { now } else { to.min(now) };
            let spans = e.worked(from, to)?;
            let mut total: std::collections::BTreeMap<String, f64> = Default::default();
            let mut weekly: std::collections::BTreeMap<String, std::collections::BTreeMap<String, f64>> = Default::default();
            for s in &spans {
                let (a0, b0) = (s.start.max(from), s.end.min(to));
                if b0 <= a0 {
                    continue;
                }
                let h = (b0 - a0).num_minutes() as f64 / 60.0;
                *total.entry(s.project.clone()).or_default() += h;
                let d = a0.with_timezone(&e.tz()).date_naive();
                let monday = d - Duration::days(i64::from(chrono::Datelike::weekday(&d).num_days_from_monday()));
                *weekly.entry(monday.to_string()).or_default().entry(s.project.clone()).or_default() += h;
            }
            let round = |h: f64| (h * 10.0).round() / 10.0;
            let kept_from = now - Duration::days(kairos_store::worked::KEEP_DAYS);
            Ok(serde_json::json!({
                "from": from.to_rfc3339(),
                "to": to.to_rfc3339(),
                "hours_by_project": total.iter().map(|(k, v)| (k.clone(), round(*v))).collect::<std::collections::BTreeMap<_, _>>(),
                "hours_by_week": weekly.iter().map(|(w, m)| (w.clone(), m.iter().map(|(k, v)| (k.clone(), round(*v))).collect::<std::collections::BTreeMap<_, _>>())).collect::<std::collections::BTreeMap<_, _>>(),
                "note": if from < kept_from {
                    format!("Worked time is kept for {} days: before {} nothing is measured, so that part of the range is not zero, it is unknown.", kairos_store::worked::KEEP_DAYS, kept_from.format("%Y-%m-%d"))
                } else {
                    "Measured from Claude sessions; checked-in task blocks are in list_projects.".to_string()
                },
            }))
        })
        .await
    }

    #[tool(description = "Add a project to Alec's list (only when he asks).")]
    async fn create_project(&self, Parameters(a): Parameters<CreateProjectArgs>) -> Result<CallToolResult, ErrorData> {
        let req = api::CreateProjectReq {
            name: a.name,
            status: a.status,
            note: a.note,
            key: a.key,
        };
        self.run(move |e| e.create_project(Author::Claude, &req)).await
    }

    #[tool(
        description = "Rename a project, change its status (active/next/paused/done), note or calendar. A project is a task without a due date: this is a task update (one changeset)."
    )]
    async fn update_project(&self, Parameters(a): Parameters<UpdateProjectArgs>) -> Result<CallToolResult, ErrorData> {
        let req = api::UpdateProjectReq {
            name: a.name,
            status: a.status,
            note: a.note,
            key: a.key,
        };
        self.run(move |e| e.update_project(Author::Claude, &a.id, &req)).await
    }

    #[tool(
        description = "A ⚑ due date: with task_id, sets that task's due date; without, makes a task with only the date and no planned work (e.g. applications close on Friday). Never a calendar event. Low risk."
    )]
    async fn set_due(&self, Parameters(a): Parameters<DeadlineArgs>) -> Result<CallToolResult, ErrorData> {
        let req = api::DeadlineReq {
            title: a.title,
            due: a.due,
            key: a.key,
            task_id: a.task_id,
        };
        self.run(move |e| e.create_deadline(Author::Claude, &req).map(|c| WriteResult::from(&c)))
            .await
    }

    #[tool(
        description = "Run the scheduler over open tasks. Keeps existing blocks where possible; reports blocks moved, per-task shortfalls with options, and tasks squeezed into the last hours before their due date (deadline_lead_hours, default 2). dry_run previews without writing."
    )]
    async fn plan(&self, Parameters(a): Parameters<PlanArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| e.plan(a.dry_run.unwrap_or(false), Author::Scheduler))
            .await
    }

    #[tool(description = "List changesets (newest first), e.g. status=pending for what's awaiting Alec's approval.")]
    async fn list_changesets(
        &self,
        Parameters(a): Parameters<ListChangesetsArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            let st = a
                .status
                .as_deref()
                .map(|s| Status::parse(s).ok_or_else(|| EngineError::BadRequest(format!("bad status {s:?}"))))
                .transpose()?;
            let v: Vec<_> =
                e.db.cs_list(st, a.limit.unwrap_or(20).min(200))?
                    .iter()
                    .map(|c| {
                        serde_json::json!({
                            "id": c.id, "author": c.author, "created_at": c.created_at, "risk": c.risk,
                            "status": c.status, "summary": c.summary, "reasons": c.reasons, "error": c.error,
                            "ops": c.ops.iter().map(|o| o.describe()).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
            Ok(v)
        })
        .await
    }

    #[tool(description = "Full details of one changeset, including pre/post images.")]
    async fn get_changeset(&self, Parameters(a): Parameters<IdArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            e.db.cs_get(&a.id)?
                .ok_or_else(|| EngineError::NotFound(format!("changeset {}", a.id)))
        })
        .await
    }

    #[tool(
        description = "Undo an applied changeset that Claude or the scheduler made (restores pre-images). Refuses with a diff if the event was edited elsewhere since. Alec's own changes are his to undo, in the calendar."
    )]
    async fn undo(&self, Parameters(a): Parameters<IdArgs>) -> Result<CallToolResult, ErrorData> {
        self.run(move |e| {
            // Undo writes before-images straight back, with no risk check: on Alec's own
            // changesets (a direct delete, a create, an approved share to Family) that let Claude
            // reverse anything he did with no approval (16 Nov). Claude undoes only its own and
            // the scheduler's.
            let cs =
                e.db.cs_get(&a.id)?
                    .ok_or_else(|| EngineError::NotFound(format!("changeset {}", a.id)))?;
            if !matches!(cs.author, Author::Claude | Author::Scheduler) {
                return Err(EngineError::BadRequest(format!(
                    "{} is Alec's own change: he undoes it in the calendar (u), not Claude",
                    a.id
                )));
            }
            e.undo(&a.id).map(|c| WriteResult::from(&c))
        })
        .await
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for KairosMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(rmcp::model::Implementation::new("kairos", env!("CARGO_PKG_VERSION")))
            .with_instructions(&self.instructions)
    }
}

/// The `/mcp` route: stateless Streamable HTTP, JSON responses.
pub fn router(st: AppState, allowed_hosts: Vec<String>) -> axum::Router<AppState> {
    use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
    use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
    let cfg = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None);
    let cfg = if allowed_hosts.is_empty() {
        cfg.disable_allowed_hosts()
    } else {
        cfg.with_allowed_hosts(allowed_hosts)
    };
    let svc: StreamableHttpService<KairosMcp, LocalSessionManager> =
        StreamableHttpService::new(move || Ok(KairosMcp::new(st.clone())), Default::default(), cfg);
    axum::Router::new().nest_service("/mcp", svc)
}
