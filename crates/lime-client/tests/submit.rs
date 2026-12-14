use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use lime_client::{Answer, Client, ClientError};
use lime_fake_server::{FakeServer, Script, unique_pipe_name};

const WAIT: Duration = Duration::from_secs(5);
/// 何も来ないことを確かめるときに待つ長さ。
const QUIET: Duration = Duration::from_millis(300);

fn listening(name: &str) -> (Client, Receiver<Answer>) {
    let (tx, rx) = mpsc::channel();
    let client = Client::with_listener(name, move |answer| {
        let _ = tx.send(answer);
    });
    (client, rx)
}

fn upper(kana: &str) -> Script {
    Script::Answer(format!("<{kana}>"))
}

#[test]
fn an_answer_reaches_the_listener_with_the_kana_it_is_for() {
    let name = unique_pipe_name();
    let _server = FakeServer::start(&name, upper);
    let (client, answers) = listening(&name);

    client.submit("きょう");

    assert_eq!(
        answers.recv_timeout(WAIT).unwrap(),
        Answer {
            kana: "きょう".into(),
            surface: "<きょう>".into()
        }
    );
}

#[test]
fn segments_of_an_answer_are_joined_into_one_surface() {
    let name = unique_pipe_name();
    let _server = FakeServer::start(&name, |kana| {
        let part = |surface: &str| lime_client::Segment {
            reading: kana.to_owned(),
            surface: surface.to_owned(),
        };
        Script::Segments(vec![part("今日"), part("は")])
    });
    let (client, answers) = listening(&name);

    client.submit("きょうは");

    assert_eq!(answers.recv_timeout(WAIT).unwrap().surface, "今日は");
}

#[test]
fn no_answer_tells_the_listener_nothing() {
    let name = unique_pipe_name();
    let server = FakeServer::start(&name, |kana| match kana {
        "まだ" => Script::NoAnswer,
        other => upper(other),
    });
    let (client, answers) = listening(&name);

    client.submit("まだ");
    wait_until_seen(&server, 1);
    assert!(answers.recv_timeout(QUIET).is_err());

    client.submit("もう");
    assert_eq!(answers.recv_timeout(WAIT).unwrap().kana, "もう");
}

#[test]
fn an_answer_equal_to_the_kana_is_still_an_answer() {
    let name = unique_pipe_name();
    let _server = FakeServer::start(&name, |kana| Script::Answer(kana.to_owned()));
    let (client, answers) = listening(&name);

    client.submit("かな");

    assert_eq!(answers.recv_timeout(WAIT).unwrap().surface, "かな");
}

#[test]
fn only_the_newest_kana_waits_while_a_request_is_in_flight() {
    let name = unique_pipe_name();
    let server = FakeServer::start(&name, |kana| match kana {
        "あ" => Script::After(Duration::from_millis(300), Box::new(upper(kana))),
        other => upper(other),
    });
    let (client, answers) = listening(&name);

    client.submit("あ");
    wait_until_seen(&server, 1);
    for kana in ["あい", "あいう", "あいうえ", "あいうえお"] {
        client.submit(kana);
    }

    let surfaces: Vec<String> = (0..2)
        .map(|_| answers.recv_timeout(WAIT).unwrap().kana)
        .collect();
    assert_eq!(surfaces, ["あ", "あいうえお"]);
    assert_eq!(server.requests(), ["あ", "あいうえお"]);
}

#[test]
fn a_late_answer_is_passed_on_even_when_newer_kana_has_been_submitted() {
    let name = unique_pipe_name();
    let server = FakeServer::start(&name, |kana| {
        Script::After(Duration::from_millis(150), Box::new(upper(kana)))
    });
    let (client, answers) = listening(&name);

    client.submit("あ");
    wait_until_seen(&server, 1);
    client.submit("あい");

    assert_eq!(answers.recv_timeout(WAIT).unwrap().kana, "あ");
    assert_eq!(answers.recv_timeout(WAIT).unwrap().kana, "あい");
}

#[test]
fn dropping_the_client_does_not_wait_for_a_request_the_server_never_answers() {
    let name = unique_pipe_name();
    let server = FakeServer::start(&name, |_| Script::Silent);
    let (client, answers) = listening(&name);
    client.submit("あ");
    wait_until_seen(&server, 1);

    let started = Instant::now();
    drop(client);

    assert!(
        started.elapsed() < lime_client::REQUEST_DEADLINE / 2,
        "{:?}",
        started.elapsed()
    );
    assert!(answers.try_recv().is_err());
}

#[test]
fn dropping_the_client_ends_the_worker_before_returning() {
    let name = unique_pipe_name();
    let _server = FakeServer::start(&name, upper);
    let (tx, rx) = mpsc::channel();
    let client = Client::with_listener(&name, move |answer| {
        let _ = tx.send(answer);
    });
    client.submit("あ");
    rx.recv_timeout(WAIT).unwrap();

    drop(client);

    // ワーカーが持っていた送り側が全部落ちている。まだ生きていれば `Empty` になる。
    assert!(matches!(
        rx.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
}

#[test]
fn a_restarted_server_is_used_again_without_the_caller_doing_anything() {
    let name = unique_pipe_name();
    let first = FakeServer::start(&name, upper);
    let (client, answers) = listening(&name);
    client.submit("あ");
    answers.recv_timeout(WAIT).unwrap();

    first.stop();
    let _second = FakeServer::start(&name, |kana| Script::Answer(format!("2:{kana}")));
    client.submit("い");

    assert_eq!(answers.recv_timeout(WAIT).unwrap().surface, "2:い");
}

#[test]
fn an_absent_server_is_silent_and_a_late_one_is_picked_up() {
    let name = unique_pipe_name();
    let (client, answers) = listening(&name);

    for kana in ["あ", "あい", "あいう"] {
        client.submit(kana);
    }
    assert!(answers.recv_timeout(QUIET).is_err());

    let _server = FakeServer::start(&name, upper);
    // 失敗のあとの待ち時間（250 ms）が明けるまで、打鍵のたびに出し直す。
    let deadline = Instant::now() + WAIT;
    let answer = loop {
        client.submit("あいうえ");
        match answers.recv_timeout(Duration::from_millis(100)) {
            Ok(answer) => break answer,
            Err(_) if Instant::now() < deadline => {}
            Err(e) => panic!("no answer from the late server: {e}"),
        }
    };
    assert_eq!(answer.surface, "<あいうえ>");
}

#[test]
fn a_panicking_listener_does_not_stop_later_answers() {
    let name = unique_pipe_name();
    let _server = FakeServer::start(&name, upper);
    let (tx, rx) = mpsc::channel();
    let client = Client::with_listener(&name, move |answer| {
        if answer.kana == "ぱ" {
            panic!("listener failure");
        }
        let _ = tx.send(answer);
    });

    client.submit("ぱ");
    std::thread::sleep(QUIET);
    client.submit("ま");

    assert_eq!(rx.recv_timeout(WAIT).unwrap().kana, "ま");
}

#[test]
fn the_blocking_convert_reports_no_answer_as_an_error() {
    let name = unique_pipe_name();
    let _server = FakeServer::start(&name, |_| Script::NoAnswer);
    let client = Client::new(&name);

    let result = client.convert("あ", WAIT);

    assert!(matches!(result, Err(ClientError::NoAnswer)));
}

fn wait_until_seen(server: &FakeServer, count: usize) {
    let deadline = Instant::now() + WAIT;
    while server.requests().len() < count {
        assert!(Instant::now() < deadline, "the server never saw {count}");
        std::thread::sleep(Duration::from_millis(2));
    }
}
