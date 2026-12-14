//! ニューラル変換を、サーバーの `KarukanRefiner` と同じ設定でプロセス内から呼ぶ。
//!
//! `KarukanRefiner` は左文脈を渡せず、失敗を `None` に潰す。この例は文脈ありの行と、
//! 時間切れ・失敗の数え分けが要るので、同じエンジンを直接呼ぶ。サーバーと同じ答えに
//! なっていることは、実行のたびに `NeuralConverter` と突き合わせて確かめる。

use std::path::Path;
use std::time::{Duration, Instant};

use karukan_engine::kanji::KanjiError;
use karukan_engine::{KanaKanjiConverter, ModelSource};
use lime_server::{GGUF_NAME, inference_threads};

/// `lime-server/src/neural.rs` の `CONVERT_BUDGET` と同じ。
pub const CONVERT_BUDGET: Duration = Duration::from_millis(250);
/// `neural.rs` の `WARM_UP_READINGS` と同じ。
const WARM_UP_READINGS: [&str; 2] = ["きょうはいいてんきですね", "かんじ"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fate {
    Converted,
    /// サーバーなら、かなのまま見せる。
    TimedOut,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Output {
    pub text: String,
    pub fate: Fate,
    pub elapsed: Duration,
}

impl Output {
    pub fn converted(text: String, elapsed: Duration) -> Output {
        Output {
            text,
            fate: Fate::Converted,
            elapsed,
        }
    }
}

pub struct Engine {
    engine: KanaKanjiConverter,
    /// `None` なら時間で打ち切らない。サーバーと同じ上限を掛けると、CPU が混んでいる間に
    /// 答えが変わって、同じ入力でも毎回同じ数字にならない。
    budget: Option<Duration>,
}

impl Engine {
    pub fn load(model_dir: &Path, budget: Option<Duration>) -> Result<Engine, String> {
        let gguf = model_dir.join(GGUF_NAME);
        let mut engine = KanaKanjiConverter::from_source(&ModelSource::Path(gguf), "jinen")
            .map_err(|e| format!("cannot load the model: {e}"))?;
        engine.set_n_threads(inference_threads());
        for reading in WARM_UP_READINGS {
            engine
                .convert(reading, "", 1)
                .map_err(|e| format!("warm-up failed: {e}"))?;
        }
        Ok(Engine { engine, budget })
    }

    /// 時間切れや失敗は、サーバーと同じくかなのままの出力にして、理由を `fate` に残す。
    pub fn convert(&self, reading: &str, context: &str) -> Output {
        let started = Instant::now();
        let deadline = self.budget.map(|budget| started + budget);
        let answer = self.engine.convert_within(reading, context, 1, deadline);
        let elapsed = started.elapsed();
        match answer.map(|candidates| candidates.into_iter().next()) {
            Ok(Some(text)) if !text.is_empty() => Output::converted(text, elapsed),
            Ok(_) => Output::fallback(reading, Fate::Failed("empty".into()), elapsed),
            Err(KanjiError::Timeout) => Output::fallback(reading, Fate::TimedOut, elapsed),
            Err(e) => Output::fallback(reading, Fate::Failed(e.to_string()), elapsed),
        }
    }
}

impl Output {
    fn fallback(reading: &str, fate: Fate, elapsed: Duration) -> Output {
        Output {
            text: reading.to_owned(),
            fate,
            elapsed,
        }
    }
}
