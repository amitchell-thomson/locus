//! Spec T, T6's check on real transcripts: rescan this machine's Claude sessions with the
//! current rules into a scratch state file and print hours per item and per day.
//! `cargo run -p kairos-store --example worked_scan -- <state.json> [days]` (local only).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use chrono::{Duration, Utc};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let state = std::path::PathBuf::from(args.get(1).expect("a scratch state path"));
    let days: i64 = args.get(2).and_then(|d| d.parse().ok()).unwrap_or(7);
    let reg = locus_contract::taxonomy::load(&locus_contract::taxonomy::root())
        .unwrap()
        .registry;
    let now = Utc::now();
    let spans = kairos_store::worked::scan(&kairos_store::worked::claude_root(), &state, &reg, now);
    let mut spans = spans;
    if let Some(p) = kairos_store::worked::focus_path() {
        let lines = kairos_store::worked::read_focus(&p);
        let mut idle: Vec<i64> = lines.iter().map(|l| l.idle).collect();
        idle.sort_unstable();
        if !idle.is_empty() {
            let q = |f: f64| idle[((idle.len() - 1) as f64 * f) as usize];
            println!(
                "focus log: {} minutes; idle seconds p50 {} p75 {} p90 {} p95 {} (counted up to {})",
                idle.len(),
                q(0.5),
                q(0.75),
                q(0.9),
                q(0.95),
                kairos_store::worked::IDLE_MAX_S
            );
        }
        spans.extend(kairos_store::worked::focus_spans(
            &lines,
            &reg,
            now - Duration::days(days),
        ));
    }
    let spans = kairos_store::worked::exclusive(kairos_store::worked::merge(spans));
    let from = (now - Duration::days(days)).date_naive();
    let d = kairos_store::worked::daily(&spans, chrono_tz::Europe::London);
    let mut per_item = std::collections::BTreeMap::<String, i64>::new();
    let mut per_day = std::collections::BTreeMap::<chrono::NaiveDate, i64>::new();
    for ((p, day), m) in &d {
        if *day >= from {
            *per_item.entry(p.clone()).or_default() += m;
            *per_day.entry(*day).or_default() += m;
        }
    }
    for (p, m) in &per_item {
        println!("{p:<24} {:>5.1} h", *m as f64 / 60.0);
    }
    for (day, m) in &per_day {
        println!("{day} {:>5.1} h", *m as f64 / 60.0);
    }
}
