//! かな漢字変換の正解率を、辞書とニューラルで並べて測る。
//!
//! 問題は AJIMEE-Bench（日本語Wikipedia入力誤りデータセット v2 ベース、CC BY-SA 3.0）の
//! 200 件。リポジトリには入れず、`cargo xtask bench-data` が `data/ajimee/` に取得する。
//!
//! ```text
//! cargo xtask bench-data
//! cargo run --release -p lime-server --example accuracy [-- --failures] [-- --reverse]
//! ```
//! 辞書は `LIME_DICT` か `data/build/lime.dict`、モデルは `cargo xtask model` が置く場所から読む。
//! 辞書の `Converter` は左文脈を受け取れないので、辞書の行は文脈なしだけ。ニューラルは文脈なしと、
//! 文脈ありの項目に `context_text` を渡した行の両方を測る。`--reverse` は項目を逆順で
//! 流し、ニューラルの答えが並び順に左右されないことの確認に使う。
//!
//! ニューラルは、既定では時間で打ち切らない。サーバーと同じ 250 ms の上限を掛けたいときは
//! `--server-budget` を付ける（CPU が混んでいると、時間切れの分だけ答えが変わる）。
//!
//! `--live` は、正解率の代わりに、文を 1 文字ずつ打ったときの表示の行き来（ちらつき）を測る
//! （`accuracy/live.rs`）。各接頭辞の答えを先に集めるので、全 200 件で 1〜2 分かかる。

#[path = "accuracy/carry.rs"]
mod carry;
#[path = "accuracy/data.rs"]
mod data;
#[path = "accuracy/faithful.rs"]
mod faithful;
#[path = "accuracy/live.rs"]
mod live;
#[path = "accuracy/live_report.rs"]
mod live_report;
#[path = "accuracy/neural.rs"]
mod neural;
#[path = "accuracy/read_back.rs"]
mod read_back;
#[path = "accuracy/report.rs"]
mod report;
#[path = "accuracy/reversals.rs"]
mod reversals;
#[path = "accuracy/score.rs"]
mod score;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use data::{Item, load_items};
use lime_core::{Converter as DictConverter, Dictionary};
use lime_server::{Converter, KarukanRefiner, NeuralConverter, find_model_dir, inference_threads};
use neural::{CONVERT_BUDGET, Engine, Output};
use read_back::{ReadBack, read_back};
use report::{Record, Report};

const DATA_FILE: &str = "data/ajimee/evaluation_items.json";
const DICT_FILE: &str = "data/build/lime.dict";
const DICT_ENV: &str = "LIME_DICT";

struct Args {
    failures: bool,
    reverse: bool,
    server_budget: bool,
    live: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        failures: false,
        reverse: false,
        server_budget: false,
        live: false,
    };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--failures" => args.failures = true,
            "--reverse" => args.reverse = true,
            "--server-budget" => args.server_budget = true,
            "--live" => args.live = true,
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(args)
}

fn exe_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("exe path");
    exe.parent().expect("exe dir").to_path_buf()
}

/// 実行ファイルの親をたどって、リポジトリの `relative` を探す。
fn find_in_repository(relative: &str) -> Option<PathBuf> {
    exe_dir()
        .ancestors()
        .map(|dir| dir.join(relative))
        .find(|path| path.is_file())
}

fn dictionary_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os(DICT_ENV) {
        return Ok(PathBuf::from(path));
    }
    find_in_repository(DICT_FILE)
        .ok_or_else(|| format!("no dictionary: set {DICT_ENV} or run `cargo xtask dict`"))
}

fn join_surfaces(segments: &[lime_protocol::Segment]) -> String {
    segments.iter().map(|s| s.surface.as_str()).collect()
}

/// `items` を順に（`reverse` なら逆順に）変換して、項目の並びのまま返す。
fn convert_all<T: Clone>(
    items: &[Item],
    reverse: bool,
    mut convert: impl FnMut(usize, &Item) -> T,
) -> Vec<T> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    if reverse {
        order.reverse();
    }
    let mut outputs: Vec<Option<T>> = vec![None; items.len()];
    for at in order {
        outputs[at] = Some(convert(at, &items[at]));
    }
    outputs.into_iter().map(|o| o.expect("converted")).collect()
}

fn convert_with_dictionary(dict: &Dictionary, item: &Item) -> Output {
    let started = Instant::now();
    let segments = DictConverter::new(dict).convert(&item.kana);
    let text = segments.iter().map(|s| s.surface.as_str()).collect();
    Output::converted(text, started.elapsed())
}

/// サーバーが実際に使う `NeuralConverter` の答え。直接呼んだ答えとの突き合わせに使う。
fn production_answers(items: &[Item], model_dir: &Path) -> Result<Vec<String>, String> {
    let (refiner, _) = KarukanRefiner::load(model_dir, inference_threads())
        .map_err(|e| format!("cannot load the model: {e}"))?;
    let converter = NeuralConverter::default();
    converter.install(refiner);
    Ok(items
        .iter()
        .map(|item| join_surfaces(&converter.convert(&item.kana)))
        .collect())
}

/// 答えを読み直す。辞書と同じく、1 回目は辞書のページが読み込まれる分が混ざるので、
/// 時間は 2 回目で測る。
fn read_back_all(
    items: &[Item],
    reverse: bool,
    dict: &Dictionary,
    neural: &[Output],
) -> Vec<ReadBack> {
    let once = || {
        convert_all(items, reverse, |at, item| {
            read_back(dict, item, &neural[at].text)
        })
    };
    once();
    once()
}

fn run_live(items: &[Item], dict: &Dictionary, engine: &Engine) {
    let typings: Vec<_> = items
        .iter()
        .map(|item| live_report::typing_of(engine, &item.kana))
        .collect();
    live_report::print(dict, &typings, items);
}

fn run(args: &Args) -> Result<(), String> {
    let data_path = find_in_repository(DATA_FILE)
        .ok_or("no benchmark data: run `cargo xtask bench-data`".to_owned())?;
    let items = load_items(&data_path)?;
    let dict_path = dictionary_path()?;
    let dict =
        Dictionary::open(&dict_path).map_err(|e| format!("{}: {e:?}", dict_path.display()))?;
    let model_dir = find_model_dir(&exe_dir()).ok_or("no model: run `cargo xtask model`")?;
    let engine = Engine::load(&model_dir, args.server_budget.then_some(CONVERT_BUDGET))?;
    if args.live {
        run_live(&items, &dict, &engine);
        return Ok(());
    }

    // 1 回目は辞書のページが読み込まれる分が混ざるので、時間は 2 回目で測る。
    convert_all(&items, args.reverse, |_, item| {
        convert_with_dictionary(&dict, item)
    });
    let dictionary = convert_all(&items, args.reverse, |_, item| {
        convert_with_dictionary(&dict, item)
    });
    let neural = convert_all(&items, args.reverse, |_, item| {
        engine.convert(&item.kana, "")
    });
    let neural_ctx = convert_all(&items, args.reverse, |at, item| {
        if item.has_context() {
            engine.convert(&item.kana, &item.context)
        } else {
            neural[at].clone()
        }
    });
    let production = production_answers(&items, &model_dir)?;
    let read_backs = read_back_all(&items, args.reverse, &dict, &neural);

    let records: Vec<Record> = items
        .iter()
        .enumerate()
        .map(|(at, item)| Record {
            item,
            dictionary: dictionary[at].clone(),
            neural: neural[at].clone(),
            neural_ctx: neural_ctx[at].clone(),
            read_back: read_backs[at].clone(),
            production: production[at].clone(),
        })
        .collect();
    let tokenizer = tokenizers::Tokenizer::from_file(model_dir.join("tokenizer.json"))
        .map_err(|e| format!("cannot read tokenizer.json: {e}"))?;
    let report = Report {
        records: &records,
        dict: &dict,
        dict_path: &dict_path,
        tokenizer: &tokenizer,
        reverse: args.reverse,
    };
    report.print(args.failures);
    Ok(())
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("accuracy: {message}");
            return ExitCode::FAILURE;
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("accuracy: {message}");
            ExitCode::FAILURE
        }
    }
}
