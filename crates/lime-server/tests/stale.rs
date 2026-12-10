mod common;

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::*;
use lime_client::{Client, ClientError};
use lime_server::{Refiner, RefinerConverter};

const WORK: Duration = Duration::from_millis(300);

/// 1 回の変換に `WORK` かかる。変換した読みを記録する。
struct Slow {
    converted: Arc<Mutex<Vec<String>>>,
}

impl Refiner for Slow {
    fn refine(&mut self, kana: &str) -> Option<String> {
        self.converted.lock().unwrap().push(kana.to_owned());
        thread::sleep(WORK);
        Some(format!("<{kana}>"))
    }
}

fn start_slow_server(name: &str) -> (TestServer, Arc<Mutex<Vec<String>>>) {
    let converted = Arc::new(Mutex::new(Vec::new()));
    let converter = RefinerConverter::default();
    converter.install(Slow {
        converted: Arc::clone(&converted),
    });
    (TestServer::start(name, Arc::new(converter)), converted)
}

#[test]
fn a_request_abandoned_while_queued_is_never_converted() {
    let name = unique_pipe_name();
    let (_server, converted) = start_slow_server(&name);
    let busy = {
        let client = Client::new(&name);
        thread::spawn(move || client.convert("busy", TIMEOUT))
    };
    thread::sleep(WORK / 3);

    // 変換エンジンは "busy" で塞がっている。待ちきれずに接続を捨てる打鍵。
    let impatient = Client::new(&name);
    let result = impatient.convert("impatient", Duration::from_millis(50));
    assert!(matches!(result, Err(ClientError::Timeout)));
    drop(impatient);

    assert_eq!(
        busy.join().unwrap().unwrap(),
        vec![segment_of("busy", "<busy>")]
    );
    thread::sleep(WORK * 2);
    assert_eq!(*converted.lock().unwrap(), vec!["busy"]);
}

#[test]
fn the_next_keystroke_is_answered_right_after_an_abandoned_one() {
    let name = unique_pipe_name();
    let (_server, converted) = start_slow_server(&name);
    let client = Client::new(&name);

    let abandoned = client.convert("ab", Duration::from_millis(50));
    assert!(matches!(abandoned, Err(ClientError::Timeout)));
    let started = Instant::now();
    let answer = client.convert("abc", TIMEOUT).unwrap();

    assert_eq!(answer, vec![segment_of("abc", "<abc>")]);
    // 捨てられた "ab" の変換が走り終わるのを待つのは 1 回分まで。
    assert!(started.elapsed() < WORK * 3, "{:?}", started.elapsed());
    assert_eq!(converted.lock().unwrap().last().unwrap(), "abc");
}

fn segment_of(reading: &str, surface: &str) -> lime_protocol::Segment {
    lime_protocol::Segment {
        reading: reading.to_owned(),
        surface: surface.to_owned(),
    }
}
