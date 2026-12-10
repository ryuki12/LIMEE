//! Plain-text rendering of a `View` for the terminal.

use lime_core::{CandidateList, InputMode, SegmentStyle, View};

const SEPARATOR: &str = "|";

pub fn preedit_line(view: &View) -> String {
    let parts: Vec<String> = view
        .preedit
        .iter()
        .map(|segment| match segment.style {
            SegmentStyle::Focused => format!("[{}]", segment.text),
            _ => segment.text.clone(),
        })
        .collect();
    format!("入力: {}", parts.join(SEPARATOR))
}

fn candidates_text(list: &CandidateList) -> String {
    list.items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let marker = if i == list.selected { ">" } else { " " };
            format!("{marker}{}.{item}", i + 1)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn status_line(view: &View) -> String {
    let mode = match view.mode {
        InputMode::Japanese => "[あ]",
        InputMode::Alphanumeric => "[A]",
    };
    match &view.candidates {
        Some(list) => format!("{mode} 候補: {}", candidates_text(list)),
        None => mode.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lime_core::PreeditSegment;

    fn segment(text: &str, style: SegmentStyle) -> PreeditSegment {
        PreeditSegment {
            text: text.into(),
            style,
        }
    }

    #[test]
    fn the_focused_segment_is_bracketed_and_segments_are_separated() {
        let view = View {
            mode: InputMode::Japanese,
            preedit: vec![
                segment("記者", SegmentStyle::Focused),
                segment("の", SegmentStyle::Converted),
            ],
            candidates: None,
        };
        assert_eq!(preedit_line(&view), "入力: [記者]|の");
    }

    #[test]
    fn candidates_are_numbered_with_the_selection_marked() {
        let view = View {
            mode: InputMode::Japanese,
            preedit: Vec::new(),
            candidates: Some(CandidateList {
                items: vec!["記者".into(), "貴社".into()],
                selected: 1,
            }),
        };
        assert_eq!(status_line(&view), "[あ] 候補:  1.記者 >2.貴社");
    }
}
