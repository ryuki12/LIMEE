//! Pure rendering of a `View`'s preedit: the text to put in the document and
//! the attribute ranges to put on it. TSF counts text in UTF-16 units, so every
//! offset here is one.

use std::ops::Range;

use lime_core::{PreeditSegment, SegmentStyle};

/// A run of the composition text that shares one display attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: SegmentStyle,
}

/// What the edit session writes into the document for a preedit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderedPreedit {
    pub text: Vec<u16>,
    pub spans: Vec<Span>,
}

impl RenderedPreedit {
    /// The span the candidate window sits under: the focused segment, or the
    /// whole text when no segment is focused.
    pub fn anchor(&self) -> Range<usize> {
        self.spans
            .iter()
            .find(|span| span.style == SegmentStyle::Focused)
            .map_or(0..self.text.len(), |span| span.range.clone())
    }
}

pub fn render_preedit(segments: &[PreeditSegment]) -> RenderedPreedit {
    let mut rendered = RenderedPreedit::default();
    for segment in segments {
        let start = rendered.text.len();
        rendered.text.extend(segment.text.encode_utf16());
        let end = rendered.text.len();
        if end > start {
            rendered.spans.push(Span {
                range: start..end,
                style: segment.style,
            });
        }
    }
    rendered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(text: &str, style: SegmentStyle) -> PreeditSegment {
        PreeditSegment {
            text: text.to_string(),
            style,
        }
    }

    #[test]
    fn empty_preedit_renders_nothing() {
        let rendered = render_preedit(&[]);
        assert!(rendered.text.is_empty());
        assert!(rendered.spans.is_empty());
        assert_eq!(rendered.anchor(), 0..0);
    }

    #[test]
    fn spans_follow_segments_in_utf16_units() {
        let rendered = render_preedit(&[
            seg("今日は", SegmentStyle::Converted),
            seg("天気", SegmentStyle::Focused),
            seg("ky", SegmentStyle::Pending),
        ]);
        assert_eq!(rendered.text.len(), 7);
        assert_eq!(
            rendered.spans,
            vec![
                Span {
                    range: 0..3,
                    style: SegmentStyle::Converted
                },
                Span {
                    range: 3..5,
                    style: SegmentStyle::Focused
                },
                Span {
                    range: 5..7,
                    style: SegmentStyle::Pending
                },
            ]
        );
    }

    #[test]
    fn characters_outside_the_bmp_count_as_two_units() {
        let rendered = render_preedit(&[
            seg("𠮷野", SegmentStyle::Live),
            seg("家", SegmentStyle::Live),
        ]);
        assert_eq!(rendered.spans[0].range, 0..3);
        assert_eq!(rendered.spans[1].range, 3..4);
    }

    #[test]
    fn empty_segments_produce_no_span() {
        let rendered =
            render_preedit(&[seg("", SegmentStyle::Live), seg("あ", SegmentStyle::Live)]);
        assert_eq!(
            rendered.spans,
            vec![Span {
                range: 0..1,
                style: SegmentStyle::Live
            }]
        );
    }

    #[test]
    fn anchor_is_the_focused_segment_or_everything() {
        let focused = render_preedit(&[
            seg("あ", SegmentStyle::Converted),
            seg("いう", SegmentStyle::Focused),
        ]);
        assert_eq!(focused.anchor(), 1..3);
        let live = render_preedit(&[seg("あい", SegmentStyle::Live)]);
        assert_eq!(live.anchor(), 0..2);
    }
}
