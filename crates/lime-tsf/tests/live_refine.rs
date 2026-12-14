//! The text service against real TSF: a dictionary conversion shows at once and the
//! neural server's answer replaces it later. Nothing is registered or written to the
//! registry; the user's learning database is not opened (the session is built here).

mod common;

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use common::desk::{Desk, VK_BACK, VK_RETURN, VK_SPACE, session};
use common::pump::pump_until;
use lime_fake_server::{FakeServer, Script, unique_pipe_name};

const WAIT: Duration = Duration::from_secs(5);
/// The write bit of a lock request: the service's edits, not its read-only look at the field.
const WRITE: u32 = 4;
const SETTLE: Duration = Duration::from_millis(300);
/// What きょう becomes with and without the neural engine's opinion.
const DICTIONARY: &str = "今日";
const NEURAL: &str = "京";

/// Holds the server's answers back until the test lets them go.
#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    fn open(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }

    /// A gate nobody opens must not hang the server's teardown.
    fn wait(&self) {
        let (lock, opened) = &*self.0;
        let guard = lock.lock().unwrap();
        let _ = opened.wait_timeout_while(guard, WAIT, |open| !*open);
    }
}

/// A desk, and a server that answers きょう with 京 once the gate is open.
struct Scene {
    desk: Desk,
    server: FakeServer,
    gate: Gate,
}

impl Drop for Scene {
    fn drop(&mut self) {
        self.gate.open();
    }
}

fn scene() -> Option<Scene> {
    scene_answering(|kana| match kana {
        "きょう" => Script::Answer(NEURAL.into()),
        _ => Script::NoAnswer,
    })
}

fn scene_answering(answer: fn(&str) -> Script) -> Option<Scene> {
    let (name, gate) = (unique_pipe_name(), Gate::default());
    let waiting = gate.clone();
    let server = FakeServer::start(&name, move |kana| {
        waiting.wait();
        answer(kana)
    });
    let desk = Desk::open(session(), &name)?;
    Some(Scene { desk, server, gate })
}

fn wait_until_asked(scene: &Scene, kana: &str) {
    let seen = || scene.server.requests().iter().any(|k| k == kana);
    assert!(pump_until(WAIT, seen), "the server was never asked {kana}");
}

/// Without pumping: the answers are made and posted, but the thread has not looked yet.
fn wait_for_replies(scene: &Scene, count: usize) {
    let deadline = std::time::Instant::now() + WAIT;
    while scene.server.replies() < count {
        assert!(
            std::time::Instant::now() < deadline,
            "the server never replied"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    // The reply has to cross the pipe and the mailbox before it is posted.
    std::thread::sleep(Duration::from_millis(50));
}

#[test]
fn the_dictionary_shows_first_then_the_answer_replaces_it() {
    let Some(scene) = scene() else { return };
    scene.desk.type_romaji("kyou");
    assert_eq!(scene.desk.text(), DICTIONARY);
    wait_until_asked(&scene, "きょう");
    assert_eq!(
        scene.desk.text(),
        DICTIONARY,
        "the answer is still held back"
    );

    scene.gate.open();

    assert!(
        pump_until(WAIT, || scene.desk.text() == NEURAL),
        "{}",
        scene.desk.text()
    );
    assert_eq!(scene.desk.text_through_tsf(), NEURAL);
}

#[test]
fn enter_before_the_answer_commits_the_dictionary_and_the_late_answer_changes_nothing() {
    let Some(scene) = scene() else { return };
    scene.desk.type_romaji("kyou");
    wait_until_asked(&scene, "きょう");

    assert!(scene.desk.press(VK_RETURN));
    scene.gate.open();
    wait_for_replies(&scene, 1);
    pump_until(SETTLE, || false);

    assert_eq!(scene.desk.text(), DICTIONARY);
    // The late answer started no composition: the next key begins a fresh one.
    scene.desk.type_romaji("a");
    assert_eq!(scene.desk.text(), format!("{DICTIONARY}あ"));
}

#[test]
fn space_before_the_answer_keeps_the_candidate_list() {
    let Some(scene) = scene() else { return };
    scene.desk.type_romaji("kyou");
    wait_until_asked(&scene, "きょう");
    assert!(scene.desk.press(VK_SPACE));
    let listed = scene.desk.text();

    scene.gate.open();
    pump_until(SETTLE, || false);

    assert_eq!(
        scene.desk.text(),
        listed,
        "the answer must not touch the list"
    );
    assert!(scene.desk.press(VK_RETURN));
    assert_eq!(scene.desk.text(), listed);
}

#[test]
fn a_new_composition_is_not_disturbed_by_an_answer_for_the_old_one() {
    let Some(scene) = scene() else { return };
    scene.desk.type_romaji("kyou");
    wait_until_asked(&scene, "きょう");
    assert!(scene.desk.press(VK_RETURN));
    scene.desk.type_romaji("a");

    scene.gate.open();
    wait_for_replies(&scene, 2);
    pump_until(SETTLE, || false);

    assert_eq!(scene.desk.text(), format!("{DICTIONARY}あ"));
    assert!(scene.desk.press(VK_RETURN));
    assert_eq!(scene.desk.text(), format!("{DICTIONARY}あ"));
}

#[test]
fn an_answer_that_arrives_inside_a_key_is_applied_after_it_and_not_lost() {
    let Some(scene) = scene() else { return };
    scene.desk.type_romaji("kyou");
    wait_until_asked(&scene, "きょう");
    scene.gate.open();
    wait_for_replies(&scene, 1);
    // From here the host dispatches messages whenever the service calls into it.
    scene.desk.doc.before_each_lock(|flags| {
        if flags & WRITE != 0 {
            common::pump::drain();
        }
    });

    scene.desk.type_romaji("k");

    assert_eq!(
        scene.desk.text(),
        format!("{DICTIONARY}k"),
        "applied inside the key"
    );
    assert!(pump_until(WAIT, || scene.desk.text() == format!("{NEURAL}k")));
}

#[test]
fn the_same_word_typed_again_is_asked_again() {
    let Some(scene) = scene() else { return };
    scene.gate.open();
    // One key makes the whole kana, so no shorter kana comes between the two askings.
    scene.desk.type_romaji("a");
    // Asked and answered: two askings made before the worker looks are one, by design.
    wait_until_asked(&scene, "あ");
    assert!(scene.desk.press(VK_RETURN));

    scene.desk.type_romaji("a");

    let asked = || {
        scene
            .server
            .requests()
            .iter()
            .filter(|k| *k == "あ")
            .count()
    };
    assert!(
        pump_until(WAIT, || asked() == 2),
        "{:?}",
        scene.server.requests()
    );
}

#[test]
fn the_same_kana_is_not_asked_twice_while_it_is_being_composed() {
    let Some(scene) = scene() else { return };
    scene.gate.open();
    scene.desk.type_romaji("kyou");
    assert!(pump_until(WAIT, || scene.desk.text() == NEURAL));

    // A letter of romaji not yet settled leaves the kana as it was.
    scene.desk.type_romaji("k");
    assert!(scene.desk.press(VK_BACK));
    pump_until(SETTLE, || false);

    let asked: Vec<_> = scene
        .server
        .requests()
        .into_iter()
        .filter(|k| k == "きょう")
        .collect();
    assert_eq!(asked.len(), 1, "{asked:?}");
}

#[test]
fn a_server_with_no_answer_leaves_the_dictionarys_text() {
    let Some(scene) = scene_answering(|_| Script::NoAnswer) else {
        return;
    };
    scene.desk.type_romaji("kyouk");
    scene.gate.open();
    wait_until_asked(&scene, "きょう");
    pump_until(SETTLE, || false);

    assert!(
        scene.desk.text().starts_with(DICTIONARY),
        "{}",
        scene.desk.text()
    );
    assert!(!scene.desk.text().contains(NEURAL));
}

#[test]
fn without_a_server_typing_is_exactly_as_before() {
    let Some(desk) = Desk::open(session(), &unique_pipe_name()) else {
        return;
    };

    desk.type_romaji("kyou");
    assert_eq!(desk.text(), DICTIONARY);
    pump_until(SETTLE, || false);

    assert_eq!(desk.text(), DICTIONARY);
    assert!(desk.press(VK_RETURN));
    assert_eq!(desk.text(), DICTIONARY);
}

#[test]
fn a_hung_server_does_not_slow_the_keys_down() {
    let name = unique_pipe_name();
    let _server = FakeServer::start(&name, |_| Script::Silent);
    let Some(desk) = Desk::open(session(), &name) else {
        return;
    };

    let started = std::time::Instant::now();
    desk.type_romaji("kyou");
    let typing = started.elapsed();

    assert_eq!(desk.text(), DICTIONARY);
    assert!(typing < Duration::from_millis(500), "{typing:?}");
    drop(desk);
}

#[test]
fn an_answer_after_deactivation_and_release_reaches_nothing() {
    let Some(scene) = scene() else { return };
    scene.desk.type_romaji("kyou");
    wait_until_asked(&scene, "きょう");
    // SAFETY: the service was activated by `Desk`.
    unsafe { scene.desk.service.Deactivate() }.expect("deactivate");

    scene.gate.open();
    pump_until(SETTLE, || false);

    assert_eq!(scene.desk.text(), DICTIONARY);
}

#[test]
fn nothing_is_asked_in_a_password_field() {
    let Some(scene) = scene() else { return };
    scene.desk.doc.make_password_field();
    scene.gate.open();

    let eaten = scene.desk.press(0x41);
    pump_until(SETTLE, || false);

    assert!(!eaten, "the IME must stay out of a password field");
    assert_eq!(scene.desk.text(), "");
    assert!(
        scene.server.requests().is_empty(),
        "{:?}",
        scene.server.requests()
    );
}

#[test]
fn nothing_is_asked_where_the_application_switched_the_keyboard_off() {
    let Some(scene) = scene() else { return };
    scene.desk.disable_keyboard();
    scene.gate.open();

    let eaten = scene.desk.press(0x41);
    pump_until(SETTLE, || false);

    assert!(!eaten);
    assert_eq!(scene.desk.text(), "");
    assert!(
        scene.server.requests().is_empty(),
        "{:?}",
        scene.server.requests()
    );
}

#[test]
fn an_ordinary_field_is_asked_so_the_two_tests_above_prove_something() {
    let Some(scene) = scene() else { return };
    scene.gate.open();

    assert!(scene.desk.press(0x41));

    wait_until_asked(&scene, "あ");
}
