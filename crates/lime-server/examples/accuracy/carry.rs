//! 答えで決まった文節を、次の打鍵に持ち越す規則のうち、採用しなかったもの。
//!
//! 採用した規則は `Shown::continued`（辞書も語を切る位置まで持ち越す）。ここは、それと
//! 比べるために、持ち越す文節の数で決める規則を測る側で作り直したもの。

use lime_core::converter::Shown;
use lime_core::{Converter, Segment};

/// 答えで決まった文節を、どこまで持ち越すか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carry {
    /// 辞書の変換でも語が切れる位置まで（`Shown::continued`。採用）。
    Boundary,
    /// 打ったときは、後ろの n 文節を除いてすべて。消したときは、読みに合うものすべて。
    AllButLast(usize),
}

/// 先頭から、読みが `kana` の先頭と合う文節の数。
fn fitting(segments: &[Segment], kana: &str) -> usize {
    let mut end = 0;
    segments
        .iter()
        .take_while(|s| {
            let next = end + s.reading.len();
            let fits = kana.get(end..next) == Some(s.reading.as_str());
            end = next;
            fits
        })
        .count()
}

/// `settled` 個の先頭の文節が答えで決まっている `shown` を、`kana` まで続ける。
/// 続けたあとの表示と、答えで決まった先頭の文節の数。
pub fn carry_by_count(
    converter: &Converter,
    shown: &Shown,
    settled: usize,
    kana: &str,
    last: usize,
) -> (Shown, usize) {
    let segments = shown.segments();
    if settled == 0 {
        return (Shown::dictionary(converter, kana), 0);
    }
    if shown.reading() == kana {
        return (shown.clone(), settled);
    }
    let fits = fitting(segments, kana);
    let kept = if fits == segments.len() {
        settled.saturating_sub(last)
    } else {
        fits.min(settled)
    };
    if kept == 0 {
        return (Shown::dictionary(converter, kana), 0);
    }
    let carried = Shown::plain(converter.convert_after(&segments[..kept], kana));
    (carried, kept)
}
