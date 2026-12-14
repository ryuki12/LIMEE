//! What the second opinion adds to a keystroke, on the thread that handles it: the
//! `refine_request` of the session and the hand-over to the client (`after_key`).
//! Run in release with `cargo run --release -p lime-tsf --example keystroke_cost`.
//!
//! The dictionary is `LIME_DICT` or `data/build/lime.dict`; without one, a tiny
//! in-memory dictionary stands in (the kana is the same, the lookups are cheaper).

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use lime_core::{Dictionary, Key, Learning, Session};
use lime_fake_server::{FakeServer, Script, unique_pipe_name};
use lime_tsf::refinement::Refinement;
use lime_tsf::state::Shared;

const SENTENCES: [&str; 3] = [
    "kyouhaiitenkidesune",
    "watashinonamaehanakadadesu",
    "konosisutemuhatottemobenridesu",
];
const ROUNDS: usize = 120;
/// A fast typist's gap, long enough for the worker to be asleep again at the next key.
const PACED: Duration = Duration::from_millis(3);

#[derive(Default)]
struct Memory(Mutex<HashMap<String, String>>);

impl Learning for Memory {
    fn lookup(&self, reading: &str) -> Option<String> {
        self.0.lock().unwrap().get(reading).cloned()
    }

    fn record(&self, reading: &str, surface: &str) {
        self.0
            .lock()
            .unwrap()
            .insert(reading.into(), surface.into());
    }

    fn forget(&self, reading: &str, _surface: &str) {
        self.0.lock().unwrap().remove(reading);
    }
}

fn dictionary() -> Arc<Dictionary> {
    let path = std::env::var_os("LIME_DICT")
        .map_or_else(|| PathBuf::from("data/build/lime.dict"), PathBuf::from);
    Arc::new(Dictionary::open(&path).unwrap_or_else(|e| {
        panic!("cannot open {} ({e}); set LIME_DICT", path.display());
    }))
}

struct Samples(Vec<u128>);

impl Samples {
    fn report(&mut self, label: &str) {
        self.0.sort_unstable();
        let at = |p: f64| self.0[((self.0.len() - 1) as f64 * p) as usize] as f64 / 1000.0;
        let mean = self.0.iter().sum::<u128>() as f64 / self.0.len() as f64 / 1000.0;
        println!(
            "  {label:<22} n={:<5} mean {mean:>7.2} us  p50 {:>7.2}  p90 {:>7.2}  p99 {:>7.2}  max {:>8.2}",
            self.0.len(),
            at(0.5),
            at(0.9),
            at(0.99),
            *self.0.last().unwrap() as f64 / 1000.0,
        );
    }
}

fn run(label: &str, pipe: &str, pause: Duration) {
    let learning = Arc::new(Memory::default());
    let shared = Rc::new(Shared::with_session(Session::new(dictionary(), learning)));
    let refinement = Refinement::start(Rc::clone(&shared), 1, Some(pipe)).expect("window");
    let (mut request, mut after_key) = (Samples(Vec::new()), Samples(Vec::new()));
    for round in 0..ROUNDS {
        for letter in SENTENCES[round % SENTENCES.len()].chars() {
            let _ = shared.session.borrow_mut().handle(Key::Char(letter));
            *shared.view.borrow_mut() = shared.session.borrow().view();
            let started = Instant::now();
            let _ = shared.session.borrow().refine_request();
            request.0.push(started.elapsed().as_nanos());
            let started = Instant::now();
            refinement.after_key();
            after_key.0.push(started.elapsed().as_nanos());
            thread::sleep(pause);
        }
        let _ = shared.session.borrow_mut().handle(Key::Enter);
        *shared.view.borrow_mut() = shared.session.borrow().view();
        refinement.after_key();
    }
    println!("{label}");
    request.report("refine_request");
    after_key.report("after_key (whole)");
    let started = Instant::now();
    drop(refinement);
    println!(
        "  dropping it took {:.2} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );
}

fn main() {
    for (pause, mode) in [
        (PACED, "paced, 3 ms between keys"),
        (Duration::ZERO, "burst"),
    ] {
        println!("== {mode}");
        let present = unique_pipe_name();
        let server = FakeServer::start(&present, |kana| Script::Answer(kana.to_owned()));
        run("server present", &present, pause);
        server.stop();
        run("server absent", &unique_pipe_name(), pause);
        let hung = unique_pipe_name();
        let _server = FakeServer::start(&hung, |_| Script::Silent);
        run("server hung", &hung, pause);
    }
}
