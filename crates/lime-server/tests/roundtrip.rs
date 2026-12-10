mod common;

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use common::*;
use lime_client::{Client, ClientError};
use lime_server::ServeError;

#[test]
fn convert_returns_the_converters_output() {
    let name = unique_pipe_name();
    let _server = TestServer::start(&name, identity());
    let client = Client::new(&name);

    let segments = client.convert("きょう", TIMEOUT).unwrap();

    assert_eq!(segments, vec![segment("きょう")]);
}

#[test]
fn empty_kana_is_answered() {
    let name = unique_pipe_name();
    let _server = TestServer::start(&name, identity());
    let client = Client::new(&name);

    assert_eq!(client.convert("", TIMEOUT).unwrap(), vec![segment("")]);
}

#[test]
fn concurrent_clients_each_get_their_own_answers() {
    let name = unique_pipe_name();
    let _server = TestServer::start(&name, identity());

    let workers: Vec<_> = (0..4)
        .map(|id| {
            let name = name.clone();
            thread::spawn(move || {
                let client = Client::new(&name);
                for i in 0..100 {
                    let kana = format!("client{id}-{i}");
                    assert_eq!(
                        client.convert(&kana, TIMEOUT).unwrap(),
                        vec![segment(&kana)]
                    );
                }
            })
        })
        .collect();

    for w in workers {
        w.join().unwrap();
    }
}

#[test]
fn a_slow_conversion_times_out_without_stalling_other_clients() {
    let name = unique_pipe_name();
    let delay = Duration::from_millis(600);
    let _server = TestServer::start(&name, Arc::new(FakeConverter { delay }));
    let slow = Client::new(&name);
    let other = Client::new(&name);

    let slow_call = thread::spawn(move || {
        let started = Instant::now();
        let result = slow.convert("slow", Duration::from_millis(100));
        (result, started.elapsed(), slow)
    });
    thread::sleep(Duration::from_millis(30));

    let started = Instant::now();
    assert_eq!(
        other.convert("fast", TIMEOUT).unwrap(),
        vec![segment("fast")]
    );
    assert!(started.elapsed() < delay / 2);

    let (result, waited, slow) = slow_call.join().unwrap();
    assert!(matches!(result, Err(ClientError::Timeout)));
    assert!(waited < Duration::from_millis(400), "{waited:?}");

    // 遅れて完了した "slow" の答えが、次の要求の答えとして返ってはならない。
    assert_eq!(
        slow.convert("next", TIMEOUT).unwrap(),
        vec![segment("next")]
    );
    thread::sleep(delay);
    assert_eq!(
        slow.convert("last", TIMEOUT).unwrap(),
        vec![segment("last")]
    );
}

#[test]
fn no_server_is_unavailable_quickly() {
    let client = Client::new(unique_pipe_name());

    let started = Instant::now();
    let result = client.convert("あ", TIMEOUT);

    assert!(matches!(result, Err(ClientError::Unavailable)));
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[test]
fn repeated_requests_to_a_dead_server_do_not_wait() {
    let client = Client::new(unique_pipe_name());
    let _ = client.convert("あ", TIMEOUT);

    let started = Instant::now();
    for _ in 0..100 {
        assert!(matches!(
            client.convert("あ", TIMEOUT),
            Err(ClientError::Unavailable)
        ));
    }
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[test]
fn client_recovers_after_the_server_restarts() {
    let name = unique_pipe_name();
    let server = TestServer::start(&name, identity());
    let client = Client::new(&name);
    assert!(client.convert("before", TIMEOUT).is_ok());

    server.stop();
    assert!(matches!(
        client.convert("down", TIMEOUT),
        Err(ClientError::Unavailable)
    ));

    let _restarted = TestServer::start(&name, identity());
    let recovered = (0..50).find_map(|_| {
        client.convert("after", TIMEOUT).ok().or_else(|| {
            thread::sleep(Duration::from_millis(100));
            None
        })
    });
    assert_eq!(recovered, Some(vec![segment("after")]));
}

#[test]
fn a_restart_between_two_requests_is_invisible_to_the_caller() {
    let name = unique_pipe_name();
    let server = TestServer::start(&name, identity());
    let client = Client::new(&name);
    assert!(client.convert("before", TIMEOUT).is_ok());

    server.stop();
    let _restarted = TestServer::start(&name, identity());

    assert_eq!(
        client.convert("after", TIMEOUT).unwrap(),
        vec![segment("after")]
    );
}

#[test]
fn a_second_server_on_the_same_name_is_refused() {
    let name = unique_pipe_name();
    let _first = TestServer::start(&name, identity());

    let second = TestServer::try_start(&name, identity());

    assert!(matches!(second, Err(ServeError::AlreadyRunning)));
}

#[test]
fn a_malformed_frame_drops_only_that_connection() {
    let name = unique_pipe_name();
    let _server = TestServer::start(&name, identity());
    let good = Client::new(&name);
    assert!(good.convert("a", TIMEOUT).is_ok());

    let mut bad = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&name)
        .unwrap();
    bad.write_all(&u32::MAX.to_le_bytes()).unwrap();
    let mut buf = [0u8; 1];
    // サーバーが接続を閉じるので、読み出しは EOF かエラーで終わる。
    assert!(matches!(bad.read(&mut buf), Ok(0) | Err(_)));

    assert_eq!(good.convert("b", TIMEOUT).unwrap(), vec![segment("b")]);
    let fresh = Client::new(&name);
    assert_eq!(fresh.convert("c", TIMEOUT).unwrap(), vec![segment("c")]);
}

#[test]
fn dropping_a_client_does_not_disturb_the_server() {
    let name = unique_pipe_name();
    let _server = TestServer::start(&name, identity());
    for i in 0..20 {
        let client = Client::new(&name);
        let kana = format!("k{i}");
        assert_eq!(
            client.convert(&kana, TIMEOUT).unwrap(),
            vec![segment(&kana)]
        );
    }
}

#[test]
fn dropping_a_client_after_a_timeout_returns_promptly() {
    let name = unique_pipe_name();
    let delay = Duration::from_secs(1);
    let _server = TestServer::start(&name, Arc::new(FakeConverter { delay }));
    let client = Client::new(&name);
    assert!(matches!(
        client.convert("slow", Duration::from_millis(50)),
        Err(ClientError::Timeout)
    ));

    let started = Instant::now();
    drop(client);

    assert!(started.elapsed() < Duration::from_millis(500));
}
