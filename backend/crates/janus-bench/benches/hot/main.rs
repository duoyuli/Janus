//! What the service's hot paths cost, each at a few sizes, as one line of JSON a case: the instructions one
//! time through takes, its cycles and its thread's time. A file of made-up work goes with it, so the same
//! bench built beside the sources of two versions compares them.
//!
//! `--list` names the cases, `--only WORD` takes those with the word in their name, `--size N` one size,
//! `--for SECONDS` goes on with them that long, for a look at where the time goes.

mod count;
mod samples;

use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_model::record::log::Event;
use janus_view::preview::{Conversation, Previews};
use serde_json::json;
use std::hint::black_box;
use std::time::{Duration, Instant};

/// A piece of work ready to be done over and over.
type Work = Box<dyn FnMut()>;

struct Case {
    name: &'static str,
    /// What a size counts.
    of: &'static str,
    sizes: [usize; 3],
    make: fn(usize) -> Work,
}

const LOG: [usize; 3] = [1_000, 4_000, 16_000];

const CASES: &[Case] = &[
    Case { name: "events.append", of: "events on record", sizes: LOG, make: append },
    Case { name: "events.read", of: "events", sizes: LOG, make: read },
    Case { name: "record.fold", of: "events", sizes: LOG, make: fold },
    Case { name: "usage.ledger", of: "events", sizes: LOG, make: ledger },
    Case { name: "stream.frame", of: "characters previewed", sizes: [500, 2_000, 8_000], make: frame },
    Case { name: "diff.read", of: "lines", sizes: [1_000, 4_000, 16_000], make: diff },
    Case { name: "diff.pieces", of: "lines of the file", sizes: [500, 2_000, 8_000], make: pieces },
    Case { name: "search.rank", of: "records", sizes: [100, 400, 1_600], make: rank },
];

/// A database with a chat of `size` events in it.
fn stored(name: &str, size: usize) -> (janus_store::Db, Event) {
    let (db, _) = janus_kernel::testkit::temp_db(&format!("{name}-{size}"));
    let events = samples::chat(size);
    db.conn().execute_batch("BEGIN").unwrap();
    for e in &events {
        janus_kernel::records::insert_event_in(&db.conn(), e).unwrap();
    }
    db.conn().execute_batch("COMMIT").unwrap();
    let call = events.into_iter().rev().find(|e| e.kind == "tool.call").unwrap();
    (db, call)
}

fn append(size: usize) -> Work {
    let (db, e) = stored("append", size);
    Box::new(move || _ = black_box(db.insert_event(&e).unwrap()))
}

fn read(size: usize) -> Work {
    let (db, e) = stored("read", size);
    Box::new(move || drop(black_box(db.events(&e.record_id, 0).unwrap())))
}

fn fold(size: usize) -> Work {
    let events = samples::chat(size);
    Box::new(move || drop(black_box(janus_view::fold(&events))))
}

fn ledger(size: usize) -> Work {
    let events = samples::chat(size);
    Box::new(move || drop(black_box(janus_agents::usage::ledger(&events))))
}

/// A reply of `size` characters so far, previewed once more: what one frame costs, ten a second while an
/// agent writes.
fn frame(size: usize) -> Work {
    let mut previews = Previews::new(Lang::Zh, "/w/app".into());
    let said = json!({ "kind": "say", "actor": "lead", "subtask": null, "text": samples::prose(size), "thought": "", "seq": 7 });
    let shown = [Conversation::Member("lead".into())];
    Box::new(move || {
        previews.apply(black_box(&said));
        drop(black_box(previews.frame(&shown, 7).map(|f| f.to_string())));
    })
}

fn diff(size: usize) -> Work {
    let text = samples::diff(size);
    Box::new(move || drop(black_box(janus_model::run::diff::read(text.as_bytes(), |_| true).unwrap())))
}

fn pieces(size: usize) -> Work {
    let (old, new) = samples::rewritten(size);
    Box::new(move || drop(black_box(janus_model::run::diff::pieces(&old, &new, 4_000))))
}

fn rank(size: usize) -> Work {
    let memories = samples::memories(size);
    Box::new(move || {
        let docs: Vec<Vec<(f64, &str)>> =
            memories.iter().map(|(t, b)| vec![(3.0, t.as_str()), (1.0, b.as_str())]).collect();
        drop(black_box(janus_base::search::rank("导出 分页 rounding", &docs)));
    })
}

fn main() {
    let (mut list, mut only, mut size, mut going) = (false, Vec::new(), None, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{a} takes a value"));
        match a.as_str() {
            "--list" => list = true,
            "--only" => only.push(value()),
            "--size" => size = Some(value().parse::<usize>().expect("a size")),
            "--for" => going = Some(Duration::from_secs(value().parse().expect("seconds"))),
            // Cargo's own.
            "--bench" => {}
            _ => panic!("unknown argument {a}"),
        }
    }
    for case in CASES.iter().filter(|c| only.is_empty() || only.iter().any(|w| c.name.contains(w))) {
        for n in case.sizes.into_iter().filter(|n| size.is_none_or(|s| s == *n)) {
            if list {
                println!("{}", json!({ "name": case.name, "size": n, "of": case.of }));
                continue;
            }
            let mut work = (case.make)(n);
            if let Some(going) = going {
                let from = Instant::now();
                while from.elapsed() < going {
                    work();
                }
                continue;
            }
            let c = count::cost(&mut *work);
            println!(
                "{}",
                json!({
                    "name": case.name, "size": n, "of": case.of, "times": c.times,
                    "instructions": c.instructions, "cycles": c.cycles, "cpuNs": c.nanoseconds,
                })
            );
        }
    }
}
