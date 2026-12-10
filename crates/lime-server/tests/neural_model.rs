//! 実物のモデルを読む。モデルがなければ、飛ばさずに失敗する。

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use common::*;
use lime_client::Client;
use lime_protocol::Segment;
use lime_server::{find_model_dir, inference_threads, Converter, KarukanRefiner, NeuralConverter};

fn model_dir() -> PathBuf {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    find_model_dir(&repo).unwrap_or_else(|| {
        panic!("the neural model is missing: run `cargo xtask model` (searched from {repo:?})")
    })
}

fn loaded() -> NeuralConverter {
    let (refiner, _) = KarukanRefiner::load(&model_dir(), inference_threads()).expect("load");
    let converter = NeuralConverter::default();
    converter.install(refiner);
    converter
}

fn surface(segments: &[Segment]) -> String {
    segments.iter().map(|s| s.surface.as_str()).collect()
}

#[test]
fn the_model_converts_kana_to_kanji() {
    let converter = loaded();

    let segments = converter.convert("きょうはいいてんきですね");

    assert_eq!(surface(&segments), "今日はいい天気ですね");
    assert_eq!(segments[0].reading, "きょうはいいてんきですね");
}

#[test]
fn the_model_answers_through_the_server() {
    let name = unique_pipe_name();
    let _server = TestServer::start(&name, Arc::new(loaded()));
    let client = Client::new(&name);

    let segments = client.convert("きょうはいいてんきですね", TIMEOUT).unwrap();

    assert_eq!(surface(&segments), "今日はいい天気ですね");
}

#[test]
fn conversion_is_deterministic_across_a_live_prefix_run() {
    let converter = loaded();
    let kana = "にほんごをにゅうりょくする";
    let whole = surface(&converter.convert(kana));

    for end in kana.char_indices().map(|(i, _)| i).skip(1) {
        converter.convert(&kana[..end]);
    }

    assert_eq!(surface(&converter.convert(kana)), whole);
}
