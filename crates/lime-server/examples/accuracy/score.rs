//! 1 件の採点と、それを畳み込む集計。

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Score {
    /// 許容される答えのどれかと完全に一致した。
    pub exact: bool,
    /// 許容される答えのうち、最も近いものとの文字誤り率。
    pub cer: f64,
}

/// `answers` のどれかと一致すれば正解。誤り率は、答えごとの
/// 編集距離 / 答えの文字数 の最小値（AJIMEE-Bench の `utils.py` と同じ）。
pub fn score(output: &str, answers: &[String]) -> Score {
    let out: Vec<char> = output.chars().collect();
    let cer = answers
        .iter()
        .map(|answer| {
            let reference: Vec<char> = answer.chars().collect();
            edit_distance(&reference, &out) as f64 / reference.len().max(1) as f64
        })
        .fold(f64::INFINITY, f64::min);
    Score {
        exact: answers.iter().any(|answer| answer == output),
        cer,
    }
}

/// 挿入・削除・置換を 1 とする、文字単位の編集距離。
pub fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(ca != cb))
                .min(above + 1)
                .min(row[j] + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Summary {
    pub items: usize,
    pub exact: usize,
    cer_sum: f64,
}

impl Summary {
    fn with(self, score: Score) -> Summary {
        Summary {
            items: self.items + 1,
            exact: self.exact + usize::from(score.exact),
            cer_sum: self.cer_sum + score.cer,
        }
    }

    pub fn exact_percent(&self) -> f64 {
        percent(self.exact, self.items)
    }

    pub fn mean_cer(&self) -> f64 {
        self.cer_sum / self.items.max(1) as f64
    }
}

pub fn summarize(scores: impl IntoIterator<Item = Score>) -> Summary {
    scores.into_iter().fold(Summary::default(), Summary::with)
}

fn percent(part: usize, whole: usize) -> f64 {
    100.0 * part as f64 / whole.max(1) as f64
}

/// 辞書とニューラルの正誤の組み合わせ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quadrant {
    BothRight,
    OnlyDictionary,
    OnlyNeural,
    BothWrong,
}

impl Quadrant {
    pub const ALL: [Quadrant; 4] = [
        Quadrant::BothRight,
        Quadrant::OnlyDictionary,
        Quadrant::OnlyNeural,
        Quadrant::BothWrong,
    ];

    pub fn of(dictionary_right: bool, neural_right: bool) -> Quadrant {
        match (dictionary_right, neural_right) {
            (true, true) => Quadrant::BothRight,
            (true, false) => Quadrant::OnlyDictionary,
            (false, true) => Quadrant::OnlyNeural,
            (false, false) => Quadrant::BothWrong,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Quadrant::BothRight => "both right",
            Quadrant::OnlyDictionary => "only dictionary right",
            Quadrant::OnlyNeural => "only neural right",
            Quadrant::BothWrong => "both wrong",
        }
    }
}

/// 昇順に並べた `sorted` の、`p`（0〜1）に当たる値。
pub fn percentile(sorted: &[Duration], p: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let rank = (sorted.len() as f64 * p).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answers(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn matching_any_accepted_answer_is_exact() {
        let accepted = answers(&["家計を助けるため", "家計を助ける為"]);

        assert!(score("家計を助ける為", &accepted).exact);
        assert!(!score("家計を助けるタメ", &accepted).exact);
    }

    #[test]
    fn error_rate_is_edit_distance_over_the_closest_answers_length() {
        let accepted = answers(&["abcd", "abxyz"]);

        let near = score("abce", &accepted);

        assert_eq!(near.cer, 0.25);
    }

    #[test]
    fn an_exact_answer_has_no_error() {
        assert_eq!(score("あい", &answers(&["あい"])).cer, 0.0);
    }

    #[test]
    fn edit_distance_counts_characters_not_bytes() {
        let a: Vec<char> = "漢字".chars().collect();
        let b: Vec<char> = "感字".chars().collect();

        assert_eq!(edit_distance(&a, &b), 1);
        assert_eq!(edit_distance(&a, &[]), 2);
        let kitten: Vec<char> = "kitten".chars().collect();
        let sitting: Vec<char> = "sitting".chars().collect();
        assert_eq!(edit_distance(&kitten, &sitting), 3);
    }

    #[test]
    fn a_summary_folds_scores_into_rate_and_mean() {
        let summary = summarize([
            Score {
                exact: true,
                cer: 0.0,
            },
            Score {
                exact: false,
                cer: 0.5,
            },
            Score {
                exact: false,
                cer: 0.25,
            },
            Score {
                exact: true,
                cer: 0.0,
            },
        ]);

        assert_eq!((summary.items, summary.exact), (4, 2));
        assert_eq!(summary.exact_percent(), 50.0);
        assert_eq!(summary.mean_cer(), 0.1875);
    }

    #[test]
    fn an_empty_summary_does_not_divide_by_zero() {
        let summary = summarize([]);

        assert_eq!(summary.exact_percent(), 0.0);
        assert_eq!(summary.mean_cer(), 0.0);
    }

    #[test]
    fn the_four_outcomes_are_told_apart() {
        assert_eq!(Quadrant::of(true, true), Quadrant::BothRight);
        assert_eq!(Quadrant::of(true, false), Quadrant::OnlyDictionary);
        assert_eq!(Quadrant::of(false, true), Quadrant::OnlyNeural);
        assert_eq!(Quadrant::of(false, false), Quadrant::BothWrong);
    }

    #[test]
    fn percentile_picks_the_nearest_rank() {
        let ms = |n| Duration::from_millis(n);
        let sorted: Vec<Duration> = (1..=100).map(ms).collect();

        assert_eq!(percentile(&sorted, 0.50), ms(50));
        assert_eq!(percentile(&sorted, 0.99), ms(99));
        assert_eq!(percentile(&[], 0.5), Duration::ZERO);
    }
}
