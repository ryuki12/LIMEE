// サインイン時に黒い窓を開かない。メッセージは `console` が親のコンソールにつなぐ。
#![windows_subsystem = "windows"]

mod console;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

use lime_server::{
    KarukanRefiner, NeuralConverter, ServeError, find_model_dir, inference_threads, serve_with,
};

const USAGE: &str = "usage: lime-server [--model-dir <dir>] [--pipe-name <name>]";

#[derive(Default)]
struct Args {
    model_dir: Option<PathBuf>,
    pipe_name: Option<String>,
}

#[tokio::main]
async fn main() -> ExitCode {
    console::attach_parent_console();
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("lime-server: {message}");
            return ExitCode::FAILURE;
        }
    };
    let model_dir = args.model_dir.or_else(default_model_dir);
    let name = match args.pipe_name.map_or_else(lime_protocol::pipe_name, Ok) {
        Ok(name) => name,
        Err(e) => {
            eprintln!("lime-server: cannot determine the pipe name: {e}");
            return ExitCode::FAILURE;
        }
    };
    let converter = Arc::new(NeuralConverter::default());
    let shutdown = async {
        // Ctrl+C のハンドラーを登録できなければ、止める手段がないだけなので動き続ける。
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    // パイプ名を先に押さえる。別のサーバーがいるなら、モデルを読み込まずに終わる。
    // 読み込みが終わるまでの要求には、かなをそのまま返す。
    let result = serve_with(&name, converter.clone(), shutdown, || {
        load_in_background(converter, model_dir);
    })
    .await;
    match result {
        Ok(()) | Err(ServeError::AlreadyRunning) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lime-server: {e}");
            ExitCode::FAILURE
        }
    }
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args::default();
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--model-dir" => parsed.model_dir = Some(PathBuf::from(value()?)),
            "--pipe-name" => parsed.pipe_name = Some(value()?),
            _ => return Err(format!("unknown argument {flag:?}\n{USAGE}")),
        }
    }
    Ok(parsed)
}

fn default_model_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    find_model_dir(exe.parent()?)
}

/// 読み込みに失敗してもサーバーは止めない。かなのままで答え続ける。
fn load_in_background(converter: Arc<NeuralConverter>, model_dir: Option<PathBuf>) {
    let Some(model_dir) = model_dir else {
        eprintln!(
            "lime-server: no model found; run `cargo xtask model`. Answering with kana only."
        );
        return;
    };
    let spawned = thread::Builder::new()
        .name("lime-model-loader".into())
        .spawn(
            move || match KarukanRefiner::load(&model_dir, inference_threads()) {
                Ok((refiner, _timings)) => converter.install(refiner),
                Err(e) => eprintln!("lime-server: {e}. Answering with kana only."),
            },
        );
    if let Err(e) = spawned {
        eprintln!("lime-server: cannot start the model loader: {e}. Answering with kana only.");
    }
}
