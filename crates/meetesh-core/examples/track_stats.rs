//! How many tracks does Meetesh make? A read-only measurement on YOUR database (it never writes).
//!
//! Usage: `cargo run -p meetesh-core --example track_stats -- <path to meetesh.db> [--sample N]`
//!
//! It prints three numbers (see docs/bench/tracks/README.md, "Is it too many tracks?"):
//!   1. tracks touched per meeting, and per 30 minutes of meeting (target: median 1-2 for a 30 minute meeting);
//!   2. the share of tracks that only one meeting touches (target: under about 30%);
//!   3. with `--sample N`, N evenly spread stretches filed under a track (track name and the first 120
//!      characters of the stretch) so you can mark by hand whether each filing is right (target: 80% or more).
//! Only the first two are numbers that are safe to share. The sample prints a little meeting text to your own
//! terminal and nowhere else; leave `--sample` off to print numbers only.

use std::collections::{BTreeMap, BTreeSet};

use meetesh_core::db::{seg_state, Db};

fn median(v: &mut Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let m = v.len() / 2;
    if v.len() % 2 == 1 {
        v[m]
    } else {
        (v[m - 1] + v[m]) / 2.0
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: track_stats <path to meetesh.db> [--sample N]");
        std::process::exit(2);
    };
    let sample: usize = args.iter().position(|a| a == "--sample").and_then(|i| args.get(i + 1)).and_then(|n| n.parse().ok()).unwrap_or(0);
    let db = match Db::open_read_only(path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let tracks = db.tracks().expect("tracks");
    let meetings = db.list_meetings().expect("meetings");

    let mut per_meeting = Vec::new();
    let mut per_30 = Vec::new();
    let mut meetings_of_track: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    let mut filed: Vec<(String, String)> = Vec::new();
    for m in &meetings {
        let segs = db.track_segments_of_meeting(m.id).expect("segments");
        let assigned: Vec<_> = segs.iter().filter(|s| s.state == seg_state::ASSIGNED && s.track_id.is_some()).collect();
        let ids: BTreeSet<i64> = assigned.iter().filter_map(|s| s.track_id).collect();
        for t in &ids {
            meetings_of_track.entry(*t).or_default().insert(m.id);
        }
        // Only meetings that have been looked at by the track filer and are at least 5 minutes long count.
        if m.duration_ms >= 5 * 60_000 && !segs.is_empty() {
            per_meeting.push(ids.len() as f64);
            per_30.push(ids.len() as f64 * 30.0 / (m.duration_ms as f64 / 60_000.0));
        }
        for s in assigned {
            let name = tracks.iter().find(|t| Some(t.id) == s.track_id).map(|t| t.name.clone()).unwrap_or_default();
            filed.push((name, s.excerpt.chars().take(120).collect()));
        }
    }
    let single = tracks.iter().filter(|t| meetings_of_track.get(&t.id).map_or(0, |s| s.len()) <= 1).count();

    println!("meetings looked at: {}", per_meeting.len());
    println!("tracks in total: {}", tracks.len());
    println!("tracks touched per meeting (median): {:.1}", median(&mut per_meeting.clone()));
    println!("tracks per 30 minutes of meeting (median): {:.1}", median(&mut per_30));
    if tracks.is_empty() {
        println!("tracks touched by only one meeting: n/a");
    } else {
        println!("tracks touched by only one meeting: {} of {} ({:.0}%)", single, tracks.len(), 100.0 * single as f64 / tracks.len() as f64);
    }
    if sample > 0 && !filed.is_empty() {
        println!("\nSample for hand marking (right track? yes/no):");
        let step = (filed.len() as f64 / sample as f64).max(1.0);
        let mut i = 0.0;
        let mut n = 0;
        while (i as usize) < filed.len() && n < sample {
            let (name, text) = &filed[i as usize];
            println!("{:>2}. [{}] {}", n + 1, name, text.replace('\n', " "));
            i += step;
            n += 1;
        }
    }
}
