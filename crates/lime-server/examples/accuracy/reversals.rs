//! 表示が「A → B → A」と行き来した回数を数える。

use lime_core::converter::Shown;

/// 表示中の 1 語。読みの何文字目から何文字、何と表示しているか。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    start: usize,
    len: usize,
    text: String,
}

pub fn cells(shown: &Shown) -> Vec<Cell> {
    let mut at = 0;
    let mut cells = Vec::new();
    for word in shown.segments().iter().flat_map(|s| &s.words) {
        let len = word.reading.chars().count();
        cells.push(Cell {
            start: at,
            len,
            text: word.surface.clone(),
        });
        at += len;
    }
    cells
}

/// 読みの文字ごとに、それを覆う語。
fn cell_per_char(cells: &[Cell]) -> Vec<&Cell> {
    cells
        .iter()
        .flat_map(|cell| std::iter::repeat_n(cell, cell.len))
        .collect()
}

/// 読みの 1 文字について、表示が変わった履歴の末尾 2 つ。
#[derive(Default)]
struct History {
    now: Option<Cell>,
    before: Option<Cell>,
}

/// 見せた字が行き来した数。ある語が、ほかの語に変わり、また元の語に戻ったら 1 回。
/// 語の先頭の文字でだけ数えるので、長い語が 1 回で何回にもならない。
#[derive(Default)]
pub struct Reversals {
    per_char: Vec<History>,
    pub count: usize,
}

impl Reversals {
    pub fn see(&mut self, frame: &[Cell], counted: bool) {
        let covering = cell_per_char(frame);
        self.per_char.truncate(covering.len());
        for (at, cell) in covering.into_iter().enumerate() {
            let Some(history) = self.per_char.get_mut(at) else {
                self.per_char.push(History {
                    now: Some(cell.clone()),
                    before: None,
                });
                continue;
            };
            if history.now.as_ref() == Some(cell) {
                continue;
            }
            if counted && cell.start == at && history.before.as_ref() == Some(cell) {
                self.count += 1;
            }
            history.before = history.now.replace(cell.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(start: usize, len: usize, text: &str) -> Cell {
        Cell {
            start,
            len,
            text: text.into(),
        }
    }

    fn count(frames: &[Vec<Cell>]) -> usize {
        let mut reversals = Reversals::default();
        frames.iter().for_each(|f| reversals.see(f, true));
        reversals.count
    }

    #[test]
    fn a_word_that_changes_and_changes_back_is_one_reversal() {
        let (a, b) = (cell(0, 2, "今日"), cell(0, 2, "京"));
        assert_eq!(
            count(&[vec![a.clone()], vec![b.clone()], vec![a.clone()]]),
            1
        );
        assert_eq!(
            count(&[vec![a.clone()], vec![b], vec![a.clone(), cell(2, 1, "は")]]),
            1
        );
    }

    #[test]
    fn a_change_that_is_not_undone_is_not_a_reversal() {
        let words = |text: &str| vec![cell(0, 2, text)];
        assert_eq!(count(&[words("今日"), words("京"), words("教")]), 0);
        assert_eq!(
            count(&[words("今日"), words("京"), words("教"), words("今日")]),
            0
        );
    }

    #[test]
    fn a_long_word_counts_once() {
        let long = |text: &str| vec![cell(0, 4, text)];
        assert_eq!(count(&[long("電気"), long("伝記"), long("電気")]), 1);
    }

    #[test]
    fn text_that_is_typed_for_the_first_time_is_not_a_reversal() {
        let frames = [
            vec![cell(0, 1, "あ")],
            vec![cell(0, 1, "あ"), cell(1, 1, "い")],
        ];
        assert_eq!(count(&frames), 0);
    }

    #[test]
    fn deleted_text_forgets_its_history() {
        let two = |b: &str| vec![cell(0, 1, "あ"), cell(1, 1, b)];
        let frames = [two("い"), two("う"), vec![cell(0, 1, "あ")], two("い")];
        assert_eq!(count(&frames), 0);
    }
}
