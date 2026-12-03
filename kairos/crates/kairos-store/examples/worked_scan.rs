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
    let spans = kairos_store::worked::exclusive(spans);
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
