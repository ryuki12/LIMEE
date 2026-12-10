//! 2 段目の変換。karukan-engine（llama.cpp）でかなを漢字かな交じり文に直す。
//! モデルはローカルのファイルから読むだけで、実行時にネットワークは使わない。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use karukan_engine::kanji::KanjiError;
use karukan_engine::{KanaKanjiConverter, ModelSource};

use crate::refiner::{Refiner, RefinerConverter};

/// `cargo xtask model` が置く場所と同じ。
pub const MODEL_SUBDIR: &str = "data/models/jinen-v2-xsmall";
pub const GGUF_NAME: &str = "jinen-v2-xsmall-Q8_0.gguf";
/// 推論スレッド数の上限。xsmall は 4 と 8 で p50 が同じ（約 8 ms）で、p99 は 8 のほうが小さい
/// （16.8 ms と 13.1 ms）。16 では 8 より遅くなった。
pub const MAX_THREADS: usize = 8;
/// 1 回の変換にかける時間の上限。通常は十数 ms なので、超えたなら CPU を取り合っている。
/// かなをそのまま見せて次の打鍵に進むほうが、待たせるより入力が止まらない。
const CONVERT_BUDGET: Duration = Duration::from_millis(250);
/// 初回の変換で文脈の確保とモデルのページインが起きるので、起動時に済ませる。
const WARM_UP_READINGS: [&str; 2] = ["きょうはいいてんきですね", "かんじ"];

pub type NeuralConverter = RefinerConverter<KarukanRefiner>;

#[derive(Debug, thiserror::Error)]
pub enum NeuralError {
    #[error("cannot load the model at {}: {source}", path.display())]
    Load { path: PathBuf, source: KanjiError },
    #[error("the model loaded but the warm-up conversion failed: {0}")]
    WarmUp(KanjiError),
}

/// 起動にかかった時間の内訳。
#[derive(Debug, Clone, Copy)]
pub struct LoadTimings {
    /// GGUF とトークナイザーの読み込み。
    pub model: Duration,
    pub warm_up: Duration,
}

pub struct KarukanRefiner {
    engine: KanaKanjiConverter,
}

impl KarukanRefiner {
    /// `model_dir` から読み込み、`threads` で動くようにして、ウォームアップまで済ませる。
    pub fn load(model_dir: &Path, threads: u32) -> Result<(Self, LoadTimings), NeuralError> {
        let gguf = model_dir.join(GGUF_NAME);
        let started = Instant::now();
        let mut engine = KanaKanjiConverter::from_source(&ModelSource::Path(gguf.clone()), "jinen")
            .map_err(|source| NeuralError::Load { path: gguf, source })?;
        engine.set_n_threads(threads);
        let model = started.elapsed();

        let started = Instant::now();
        for reading in WARM_UP_READINGS {
            engine
                .convert(reading, "", 1)
                .map_err(NeuralError::WarmUp)?;
        }
        let warm_up = started.elapsed();
        Ok((Self { engine }, LoadTimings { model, warm_up }))
    }
}

impl Refiner for KarukanRefiner {
    fn refine(&mut self, kana: &str) -> Option<String> {
        let deadline = Instant::now() + CONVERT_BUDGET;
        // 失敗や時間切れは、この打鍵だけかなのまま見せる。次の打鍵がやり直す。
        self.engine
            .convert_within(kana, "", 1, Some(deadline))
            .ok()?
            .into_iter()
            .next()
    }
}

/// 物理コア数と `MAX_THREADS` の小さいほう。
pub fn inference_threads() -> u32 {
    let threads = num_cpus::get_physical().clamp(1, MAX_THREADS);
    u32::try_from(threads).unwrap_or(1)
}

/// `start` とその親をたどって、モデルのあるディレクトリを探す。
/// インストール先では `start` 自身（exe のあるところ）、開発中は `target/release` の祖先のリポジトリで見つかる。
pub fn find_model_dir(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .map(|dir| dir.join(MODEL_SUBDIR))
        .find(|dir| dir.join(GGUF_NAME).is_file())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lime-neural-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn place_model(root: &Path) -> PathBuf {
        let dir = root.join(MODEL_SUBDIR);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(GGUF_NAME), b"x").unwrap();
        dir
    }

    #[test]
    fn the_model_next_to_the_exe_is_found() {
        let root = scratch("installed");
        let model = place_model(&root);

        assert_eq!(find_model_dir(&root), Some(model));
    }

    #[test]
    fn a_dev_build_finds_the_model_in_the_repository_above_target() {
        let root = scratch("dev");
        let model = place_model(&root);
        let exe_dir = root.join("target/release");
        fs::create_dir_all(&exe_dir).unwrap();

        assert_eq!(find_model_dir(&exe_dir), Some(model));
    }

    #[test]
    fn no_model_anywhere_is_none() {
        let root = scratch("empty");

        assert_eq!(find_model_dir(&root), None);
    }

    #[test]
    fn a_missing_model_is_an_error_not_a_crash() {
        let missing = scratch("missing");

        let err = KarukanRefiner::load(&missing, 1).err().expect("must fail");

        assert!(matches!(err, NeuralError::Load { .. }));
    }

    #[test]
    fn threads_stay_within_the_cap() {
        assert!((1..=MAX_THREADS as u32).contains(&inference_threads()));
    }
}
