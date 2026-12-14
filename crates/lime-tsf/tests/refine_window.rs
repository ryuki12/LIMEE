//! The real window, the real client and a scripted pipe server in this process:
//! an answer made on the client's worker thread comes out on the thread that owns
//! the window, which is the thread the text service lives on.

mod common;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::thread::{self, ThreadId};
use std::time::Duration;

use common::pump::{drain, pump_until};
use lime_client::{Answer, Client};
use lime_fake_server::{FakeServer, Script, unique_pipe_name};
use lime_tsf::refine_mail::Mailbox;
use lime_tsf::refine_window::{RefineWindow, post_answers};

const WAIT: Duration = Duration::from_secs(5);

/// A window whose handler records the answers it is given, and the thread it ran on.
struct Listening {
    window: RefineWindow,
    mailbox: Arc<Mailbox>,
    heard: Rc<RefCell<Vec<(Answer, ThreadId)>>>,
}

fn listening() -> Listening {
    let mailbox = Arc::new(Mailbox::new(post_answers));
    let heard = Rc::new(RefCell::new(Vec::new()));
    let on_mail = {
        let (mailbox, heard) = (Arc::clone(&mailbox), Rc::clone(&heard));
        Rc::new(move || {
            for answer in mailbox.take() {
                heard.borrow_mut().push((answer, thread::current().id()));
            }
        })
    };
    let window = RefineWindow::create(Arc::clone(&mailbox), on_mail).expect("window");
    Listening {
        window,
        mailbox,
        heard,
    }
}

fn client_for(name: &str, mailbox: &Arc<Mailbox>) -> Client {
    let mailbox = Arc::clone(mailbox);
    Client::with_listener(name, move |answer| mailbox.deliver(answer))
}

#[test]
fn an_answer_from_the_worker_thread_is_handled_on_the_window_thread() {
    let name = unique_pipe_name();
    let _server = FakeServer::start(&name, |kana| Script::Answer(format!("<{kana}>")));
    let heard = listening();
    let client = client_for(&name, &heard.mailbox);

    client.submit("きょう");

    assert!(pump_until(WAIT, || !heard.heard.borrow().is_empty()));
    let heard_now = heard.heard.borrow();
    let (answer, on) = &heard_now[0];
    assert_eq!(answer.kana, "きょう");
    assert_eq!(answer.surface, "<きょう>");
    assert_eq!(*on, thread::current().id());
    drop(heard_now);
    drop(client);
    drop(heard.window);
}

#[test]
fn nothing_is_handled_until_the_thread_pumps_messages() {
    let name = unique_pipe_name();
    let server = FakeServer::start(&name, |kana| Script::Answer(kana.to_owned()));
    let heard = listening();
    let client = client_for(&name, &heard.mailbox);

    client.submit("あ");
    while server.requests().is_empty() {
        thread::sleep(Duration::from_millis(1));
    }
    thread::sleep(Duration::from_millis(100));
    assert!(heard.heard.borrow().is_empty(), "handled without a pump");

    drain();
    assert_eq!(heard.heard.borrow().len(), 1);
}

#[test]
fn answers_come_out_in_the_order_they_were_made() {
    let name = unique_pipe_name();
    let _server = FakeServer::start(&name, |kana| Script::Answer(kana.to_owned()));
    let heard = listening();
    let client = client_for(&name, &heard.mailbox);

    for kana in ["あ", "い", "う"] {
        client.submit(kana);
        assert!(pump_until(WAIT, || {
            heard
                .heard
                .borrow()
                .last()
                .is_some_and(|(a, _)| a.kana == kana)
        }));
    }

    let kana: Vec<_> = heard
        .heard
        .borrow()
        .iter()
        .map(|(a, _)| a.kana.clone())
        .collect();
    assert_eq!(kana, ["あ", "い", "う"]);
}

#[test]
fn a_late_answer_after_the_window_is_gone_is_dropped_without_a_crash() {
    let name = unique_pipe_name();
    let server = FakeServer::start(&name, |kana| {
        Script::After(
            Duration::from_millis(200),
            Box::new(Script::Answer(kana.to_owned())),
        )
    });
    let heard = listening();
    let client = client_for(&name, &heard.mailbox);
    client.submit("あ");
    while server.requests().is_empty() {
        thread::sleep(Duration::from_millis(1));
    }

    drop(heard.window);
    thread::sleep(Duration::from_millis(400));
    drain();

    assert!(heard.heard.borrow().is_empty());
    drop(client);
}
