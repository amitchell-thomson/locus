#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::Env;
use kairosd::http::{self, AppState};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const TOKEN: &str = "test-token-0123456789abcdef";
const MCP_TOKEN: &str = "claude-token-0123456789abcdef";

fn state(env: &Env) -> AppState {
    AppState {
        engine: Arc::new(Mutex::new(env.engine())),
        token: Arc::new(TOKEN.into()),
        mcp_token: Some(Arc::new(MCP_TOKEN.into())),
    }
}

async fn serve(st: AppState, listener: tokio::net::TcpListener) -> tokio::task::JoinHandle<()> {
    let app = http::router(
        st.clone(),
        Some(kairosd::mcp::router(st, vec!["127.0.0.1".into(), "localhost".into()])),
    );
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    })
}

async fn start(env: &Env) -> (String, tokio::task::JoinHandle<()>, std::net::SocketAddr) {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let h = serve(state(env), l).await;
    (format!("http://{addr}"), h, addr)
}

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

#[tokio::test(flavor = "multi_thread")]
async fn health_and_auth() {
    let env = Env::new(true);
    let (base, _h, _) = start(&env).await;
    let c = client();
    assert_eq!(
        c.get(format!("{base}/healthz"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "ok"
    );
    assert_eq!(c.get(format!("{base}/api/status")).send().await.unwrap().status(), 401);
    assert_eq!(
        c.get(format!("{base}/api/status"))
            .bearer_auth("wrong")
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let s: Value = c
        .get(format!("{base}/api/status"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(s["live"], true);
    // MCP is behind the same auth.
    assert_eq!(
        c.post(format!("{base}/mcp"))
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn create_list_and_errors() {
    let env = Env::new(true);
    env.phone_event("Family", "fam", "Dinner", "2026-10-17 19:00", "2026-10-17 21:00");
    let (base, _h, _) = start(&env).await;
    let c = client();
    let r: Value = c
        .post(format!("{base}/api/events"))
        .bearer_auth(TOKEN)
        .header("x-kairos-author", "claude")
        .json(&json!({"title": "Squash", "start": "2026-10-13T19:00", "duration_min": 60, "key": "Sport"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r["status"], "applied");
    assert_eq!(r["risk"], "low");
    assert!(r["changeset_id"].as_str().unwrap().starts_with("cs-"));
    let evs: Value = c
        .get(format!("{base}/api/events?from=2026-10-13&to=2026-10-14"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(evs["events"].as_array().unwrap().iter().any(|e| e["title"] == "Squash"));
    // Forbidden → 403 with reasons; bad input → 400.
    let resp = c
        .delete(format!("{base}/api/events/family/fam"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 403);
    let resp = c
        .post(format!("{base}/api/events"))
        .bearer_auth(TOKEN)
        .json(&json!({"title": "x", "start": "mon 9"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 400, "ambiguous time is an error");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_waits_for_approval_and_nothing_is_served_to_the_phone() {
    // One approve place (2026-10-25): locus's Approve, through the token-protected API. The
    // signed one-tap links and the check-in page for the phone are gone.
    let env = Env::new(true);
    env.phone_event("Sport", "squash", "Squash", "2026-10-15 19:00", "2026-10-15 20:00");
    let st = state(&env);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let _h = serve(st.clone(), l).await;
    let c = client();
    let r: Value = c
        .delete(format!("{base}/api/events/sport/squash"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r["status"], "pending");
    let id = r["changeset_id"].as_str().unwrap().to_string();
    for old in [
        format!("{base}/a/{id}/approve?sig=x"),
        format!("{base}/checkin?day=2026-10-12&sig=x"),
    ] {
        let status = c.get(&old).send().await.unwrap().status().as_u16();
        assert!(matches!(status, 401 | 404), "{old}: {status}");
    }
    assert!(!env.items("Sport").is_empty(), "nothing applied without you");
    let done: Value = c
        .post(format!("{base}/api/changesets/{id}/approve"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(done["status"], "applied", "{done}");
    assert!(env.items("Sport").is_empty());
}

async fn rpc(c: &reqwest::Client, base: &str, id: u64, method: &str, params: Value) -> Value {
    let resp = c
        .post(format!("{base}/mcp"))
        .bearer_auth(TOKEN)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .json(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let ct = resp
        .headers()
        .get("content-type")
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    let text = resp.text().await.unwrap();
    assert!(status.is_success(), "{method}: {status} {text}");
    if ct.starts_with("text/event-stream") {
        let data = text
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .map(str::trim)
            .find(|d| d.contains("\"id\""))
            .unwrap();
        serde_json::from_str(data).unwrap()
    } else {
        serde_json::from_str(&text).unwrap()
    }
}

async fn initialize(c: &reqwest::Client, base: &str) {
    let init = rpc(
        c,
        base,
        1,
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
    )
    .await;
    assert_eq!(init["result"]["serverInfo"]["name"], "kairos");
    assert!(
        init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("QUEUED FOR ALEC'S APPROVAL")
    );
    let n = c
        .post(format!("{base}/mcp"))
        .bearer_auth(TOKEN)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .json(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
        .send()
        .await
        .unwrap();
    assert!(n.status().is_success());
}

fn tool_text(v: &Value) -> Value {
    let t = v["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{v}"));
    serde_json::from_str(t).unwrap_or(Value::String(t.into()))
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_tools_and_no_approve_tool() {
    let env = Env::new(true);
    let (base, _h, _) = start(&env).await;
    let c = client();
    initialize(&c, &base).await;
    let tools = rpc(&c, &base, 2, "tools/list", json!({})).await;
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for want in [
        "list_events",
        "find_free",
        "create_event",
        "update_event",
        "delete_event",
        "move_event",
        "share_to_family",
        "list_tasks",
        "create_task",
        "update_task",
        "complete_task",
        "set_due",
        "plan",
        "list_changesets",
        "get_changeset",
        "undo",
        "list_checkins",
        "checkin",
        "log_work",
        "start_task",
        "list_projects",
        "create_project",
        "update_project",
        "unpin_blocks",
    ] {
        assert!(names.contains(&want), "missing tool {want}: {names:?}");
    }
    assert!(
        !names.iter().any(|n| n.contains("approve")),
        "there must be no approve tool"
    );
    // Proposed project time and project sessions were removed (2026-10-25).
    for gone in [
        "list_proposals",
        "accept_proposal",
        "reject_proposal",
        "plan_project_time",
        "attribute_to_project",
    ] {
        assert!(!names.contains(&gone), "{gone} should be gone: {names:?}");
    }

    // "Add a B4 problem sheet due Friday 17:00, about 4 hours"
    let r = rpc(
        &c,
        &base,
        3,
        "tools/call",
        json!({"name": "create_task", "arguments": {"title": "B4 problem sheet", "key": "Engineering", "estimate_min": 240, "due": "2026-10-16T17:00"}}),
    )
    .await;
    let v = tool_text(&r);
    assert_eq!(v["task"]["title"], "B4 problem sheet");
    assert_eq!(v["plan"]["changeset"]["status"], "applied", "{v}");
    assert_eq!(v["task"]["due"]["value"], "2026-10-16T16:00:00Z", "{v}");
    assert!(!env.read_all("Engineering").contains("⚑"), "a due date is not an event");

    // Engine errors come back as tool errors Claude can read.
    let r = rpc(
        &c,
        &base,
        4,
        "tools/call",
        json!({"name": "delete_event", "arguments": {"uid": "nope"}}),
    )
    .await;
    assert_eq!(r["result"]["isError"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_checkin_partly_done_plans_the_rest_again() {
    // "I only managed 20 min of the furniture" — told to Claude.
    let env = Env::new(true);
    let (base, _h, _) = start(&env).await;
    let c = client();
    initialize(&c, &base).await;
    let r = rpc(
        &c,
        &base,
        2,
        "tools/call",
        json!({"name": "create_task", "arguments": {"title": "Purchase Furniture", "key": "Personal", "estimate_min": 60, "due": "fri 17:00"}}),
    )
    .await;
    let v = tool_text(&r);
    let end: chrono::DateTime<chrono::Utc> = v["plan"]["created"][0]["end"].as_str().unwrap().parse().unwrap();
    *env.now.lock().unwrap() = end + chrono::Duration::minutes(5);
    let r = rpc(
        &c,
        &base,
        3,
        "tools/call",
        json!({"name": "list_checkins", "arguments": {}}),
    )
    .await;
    let items = tool_text(&r);
    let uid = items[0]["block_uid"].as_str().unwrap().to_string();
    let r = rpc(
        &c,
        &base,
        4,
        "tools/call",
        json!({"name": "checkin", "arguments": {"block_uid": uid, "outcome": "partial", "actual_min": 20}}),
    )
    .await;
    let p = tool_text(&r);
    let again: i64 = p["created"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            let s: chrono::DateTime<chrono::Utc> = b["start"].as_str().unwrap().parse().unwrap();
            let e: chrono::DateTime<chrono::Utc> = b["end"].as_str().unwrap().parse().unwrap();
            (e - s).num_minutes()
        })
        .sum();
    assert_eq!(again, 40, "{p}");
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_survives_daemon_restart_mid_session() {
    let env = Env::new(true);
    let (base, h, addr) = start(&env).await;
    let c = client();
    initialize(&c, &base).await;
    let r = rpc(
        &c,
        &base,
        2,
        "tools/call",
        json!({"name": "create_task", "arguments": {"title": "Essay", "key": "Personal", "estimate_min": 60}}),
    )
    .await;
    assert_eq!(tool_text(&r)["task"]["title"], "Essay");

    // Kill the server (as if systemd restarted it / the network dropped)...
    h.abort();
    let _ = h.await;
    assert!(c.get(format!("{base}/healthz")).send().await.is_err(), "server is down");
    // ...and bring a fresh process up on the same port.
    let l = tokio::net::TcpListener::bind(addr).await.unwrap();
    let _h2 = serve(state(&env), l).await;
    // Same client, no re-initialize: the next tool call just works (stateless).
    let r = rpc(
        &c,
        &base,
        3,
        "tools/call",
        json!({"name": "list_tasks", "arguments": {}}),
    )
    .await;
    let tasks = tool_text(&r);
    assert!(
        tasks.as_array().unwrap().iter().any(|t| t["title"] == "Essay"),
        "{tasks}"
    );
}

/// The TUI draws kairosd's index: a write shows on the next fetch, and a
/// fetch that finds nothing new is an empty 304.
#[tokio::test(flavor = "multi_thread")]
async fn index_for_the_tui_with_etag() {
    let env = Env::new(true);
    let (base, _h, _) = start(&env).await;
    let from = common::at("2026-10-12 00:00");
    let to = common::at("2026-10-19 00:00");
    let b = base.clone();
    let (first, again) = tokio::task::spawn_blocking(move || {
        let d = kairos_store::client::Daemon::new(&b, TOKEN).unwrap();
        let (idx, tag) = d.index(from, to, None).unwrap().unwrap();
        (
            idx.instances.len(),
            (tag.clone(), d.index(from, to, Some(&tag)).unwrap().is_none()),
        )
    })
    .await
    .unwrap();
    assert_eq!(first, 0);
    assert!(again.1, "unchanged → 304");
    let r: Value = client()
        .post(format!("{base}/api/events"))
        .bearer_auth(TOKEN)
        .json(&json!({"title": "Squash", "start": "2026-10-13T19:00", "duration_min": 60, "key": "Sport"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r["status"], "applied");
    let tag = again.0;
    let titles = tokio::task::spawn_blocking(move || {
        let d = kairos_store::client::Daemon::new(&base, TOKEN).unwrap();
        let (idx, _) = d.index(from, to, Some(&tag)).unwrap().expect("changed");
        idx.instances.into_iter().map(|i| i.title).collect::<Vec<_>>()
    })
    .await
    .unwrap();
    assert_eq!(titles, vec!["Squash".to_string()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn serves_the_locus_taxonomy() {
    let env = Env::new(true);
    let (base, _h, _) = start(&env).await;
    let v: Value = client()
        .get(format!("{base}/api/taxonomy"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let areas: Vec<&str> = v["taxonomy"]["areas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect();
    assert_eq!(areas, ["Studies", "Projects", "Careers", "Personal"]);
    assert!(
        v["registry"]["projects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "tanker-flow")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_cannot_undo_alecs_own_changes() {
    // 16 Nov: undo restores before-images with no risk check, so Claude could reverse anything
    // Alec did (a delete, a create, an approved share to Family) with no approval.
    let env = Env::new(true);
    let mine = env
        .engine()
        .create_task(
            kairos_core::model::Author::Alec,
            &kairos_core::api::CreateTaskReq {
                title: "Essay".into(),
                key: "Personal".into(),
                estimate_min: 60,
                ..Default::default()
            },
        )
        .unwrap();
    let id = mine.changesets[0].changeset_id.clone();
    let (base, _h, _) = start(&env).await;
    let c = client();
    initialize(&c, &base).await;
    let r = rpc(
        &c,
        &base,
        2,
        "tools/call",
        json!({"name": "undo", "arguments": {"id": id}}),
    )
    .await;
    assert_eq!(r["result"]["isError"], true, "{r}");
}

#[tokio::test(flavor = "multi_thread")]
async fn claudes_token_works_for_mcp_only() {
    // 16 Nov: Claude's config held the master token, so a session with Bash could call the API
    // as Alec at the keyboard and skip approval. Its own token reaches MCP and nothing else.
    let env = Env::new(true);
    let (base, _h, _) = start(&env).await;
    let c = client();
    let api = c
        .get(format!("{base}/api/status"))
        .bearer_auth(MCP_TOKEN)
        .header("x-kairos-interactive", "1")
        .send()
        .await
        .unwrap();
    assert_eq!(api.status(), 403);
    let mcp = c
        .post(format!("{base}/mcp"))
        .bearer_auth(MCP_TOKEN)
        .header("accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}))
        .send()
        .await
        .unwrap();
    assert!(mcp.status().is_success(), "{}", mcp.status());
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_unpins_a_hand_moved_block_through_mcp_and_the_api() {
    // 1 Dec 2026: a block Alec moved by hand, left in the wrong place by a plan change, goes back
    // to the scheduler at once (low risk), without the approval a delete would need.
    use kairos_core::model::{Author, EventKind};
    let env = Env::new(true);
    let (source, uid) = {
        let mut e = env.engine();
        let r = e
            .create_task(
                Author::Claude,
                &kairos_core::api::CreateTaskReq {
                    title: "B4 problem sheet".into(),
                    key: "Engineering".into(),
                    estimate_min: 120,
                    due: Some("fri 17:00".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        let b = e
            .world(14)
            .unwrap()
            .instances
            .into_iter()
            .find(|i| i.meta.kind == EventKind::TaskBlock && i.meta.task_id.as_deref() == Some(&r.task.id))
            .unwrap();
        e.direct = true;
        e.update_event(
            Author::Alec,
            Some(&b.source),
            &b.uid,
            &kairos_core::api::UpdateEventReq {
                start: Some("2026-10-15T20:00".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(e.db.meta_get(&b.source, &b.uid).unwrap().unwrap().pinned);
        (b.source, b.uid)
    };
    let (base, _h, _) = start(&env).await;
    let c = client();
    initialize(&c, &base).await;
    let r = rpc(
        &c,
        &base,
        2,
        "tools/call",
        json!({"name": "unpin_blocks", "arguments": {"events": [{"uid": uid}]}}),
    )
    .await;
    let v = tool_text(&r);
    assert_eq!(v["risk"], "low", "{v}");
    assert_eq!(v["status"], "applied", "{v}");
    assert!(v["summary"].as_str().unwrap().starts_with("Unpin "), "{v}");
    // Through the API: already unpinned, so nothing to do (400, with why).
    let resp = c
        .post(format!("{base}/api/events/unpin"))
        .bearer_auth(TOKEN)
        .json(&json!({"events": [{"source": source, "uid": uid}]}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 400);
    let body: Value = resp.json().await.unwrap();
    assert!(body["error"].as_str().unwrap().contains("nothing to unpin"), "{body}");
}
