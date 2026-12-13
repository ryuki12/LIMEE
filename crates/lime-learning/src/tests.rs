use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lime_core::Learning;
use tempfile::TempDir;

use crate::SqliteLearning;

fn db_path(dir: &TempDir) -> PathBuf {
    dir.path().join("learning.db")
}

fn open_pair() -> (TempDir, SqliteLearning, SqliteLearning) {
    let dir = TempDir::new().unwrap();
    let path = db_path(&dir);
    let a = SqliteLearning::open_with(&path, Duration::ZERO).unwrap();
    let b = SqliteLearning::open_with(&path, Duration::ZERO).unwrap();
    (dir, a, b)
}

#[test]
fn a_recorded_choice_is_found_again() {
    let dir = TempDir::new().unwrap();
    let store = SqliteLearning::open(db_path(&dir)).unwrap();
    assert_eq!(store.lookup("きしゃ"), None);
    store.record("きしゃ", "貴社");
    assert_eq!(store.lookup("きしゃ").as_deref(), Some("貴社"));
}

#[test]
fn the_most_recent_choice_overwrites_the_previous_one() {
    let dir = TempDir::new().unwrap();
    let store = SqliteLearning::open(db_path(&dir)).unwrap();
    store.record("きしゃ", "貴社");
    store.record("きしゃ", "汽車");
    assert_eq!(store.lookup("きしゃ").as_deref(), Some("汽車"));
}

#[test]
fn another_process_sees_a_recorded_choice() {
    let (_dir, a, b) = open_pair();
    a.record("きしゃ", "貴社");
    assert_eq!(b.lookup("きしゃ").as_deref(), Some("貴社"));
    b.record("きしゃ", "汽車");
    assert_eq!(a.lookup("きしゃ").as_deref(), Some("汽車"));
}

#[test]
fn choices_persist_across_reopening() {
    let dir = TempDir::new().unwrap();
    SqliteLearning::open(db_path(&dir))
        .unwrap()
        .record("きしゃ", "貴社");
    let reopened = SqliteLearning::open(db_path(&dir)).unwrap();
    assert_eq!(reopened.lookup("きしゃ").as_deref(), Some("貴社"));
}

#[test]
fn forget_removes_the_choice_for_every_process() {
    let (_dir, a, b) = open_pair();
    a.record("きしゃ", "貴社");
    assert_eq!(b.lookup("きしゃ").as_deref(), Some("貴社"));
    b.forget("きしゃ", "貴社");
    assert_eq!(b.lookup("きしゃ"), None);
    assert_eq!(a.lookup("きしゃ"), None);
}

#[test]
fn forget_keeps_a_different_surface_for_the_same_reading() {
    let (_dir, a, b) = open_pair();
    a.record("きしゃ", "汽車");
    b.forget("きしゃ", "貴社");
    assert_eq!(a.lookup("きしゃ").as_deref(), Some("汽車"));
}

#[test]
fn lookups_do_not_look_at_the_file_again_within_the_interval() {
    let dir = TempDir::new().unwrap();
    let path = db_path(&dir);
    let a = SqliteLearning::open_with(&path, Duration::from_secs(3600)).unwrap();
    let b = SqliteLearning::open_with(&path, Duration::ZERO).unwrap();
    b.record("きしゃ", "貴社");
    assert_eq!(a.lookup("きしゃ"), None);
}

#[test]
fn lookups_look_at_the_file_again_once_the_interval_has_passed() {
    let dir = TempDir::new().unwrap();
    let path = db_path(&dir);
    let a = SqliteLearning::open_with(&path, Duration::from_millis(10)).unwrap();
    let b = SqliteLearning::open_with(&path, Duration::ZERO).unwrap();
    b.record("きしゃ", "貴社");
    // Waits only until the choice shows up, so a slow machine cannot make this flaky.
    let deadline = Instant::now() + Duration::from_secs(10);
    while a.lookup("きしゃ").is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(a.lookup("きしゃ").as_deref(), Some("貴社"));
}

#[test]
fn a_write_blocked_by_another_process_is_still_respected_and_retried() {
    let (dir, a, b) = open_pair();
    let blocker = rusqlite::Connection::open(db_path(&dir)).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    a.record("きしゃ", "貴社");
    assert_eq!(a.lookup("きしゃ").as_deref(), Some("貴社"));
    assert_eq!(b.lookup("きしゃ"), None);
    blocker.execute_batch("COMMIT").unwrap();
    assert_eq!(a.lookup("きしゃ").as_deref(), Some("貴社"));
    assert_eq!(b.lookup("きしゃ").as_deref(), Some("貴社"));
}

#[test]
fn a_file_that_is_not_a_database_is_an_error() {
    let dir = TempDir::new().unwrap();
    let path = db_path(&dir);
    fs::write(&path, vec![0x5a; 4096]).unwrap();
    assert!(SqliteLearning::open(&path).is_err());
}

#[test]
fn an_unopenable_path_is_an_error() {
    let dir = TempDir::new().unwrap();
    assert!(SqliteLearning::open(dir.path().join("missing").join("learning.db")).is_err());
}

#[test]
fn the_store_can_be_shared_between_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<SqliteLearning>();
}
