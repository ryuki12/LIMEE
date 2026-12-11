//! The candidate window as pure data: which rows to show, how big the window
//! is, where it goes and which colours it uses. Drawing and the Win32 window
//! live in `candidate_window`; nothing here touches Windows.
//!
//! Sizes are in device-independent pixels (1/96 inch) until `scale` converts
//! them to the monitor's pixels.

use lime_core::CandidateList;
use windows::Win32::Foundation::{POINT, RECT};

/// Candidates per page; the digits 1 to 9 pick a row of the current page.
pub const PAGE_SIZE: usize = 9;

pub const FONT_SIZE: f32 = 14.0;
pub const FOOTER_FONT_SIZE: f32 = 11.0;
pub const ROW_HEIGHT: f32 = 28.0;
pub const FOOTER_HEIGHT: f32 = 22.0;
pub const PADDING_X: f32 = 8.0;
pub const PADDING_Y: f32 = 6.0;
pub const NUMBER_WIDTH: f32 = 20.0;
pub const NUMBER_GAP: f32 = 6.0;
pub const MIN_TEXT_WIDTH: f32 = 96.0;
pub const ROW_RADIUS: f32 = 4.0;
/// Space between the composition and the window, in device pixels.
pub const ANCHOR_GAP_PX: i32 = 2;
const BASE_DPI: u32 = 96;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The digit that selects this row, 1 to 9.
    pub number: usize,
    pub text: String,
}

/// The page of candidates containing the selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub rows: Vec<Row>,
    /// Index into `rows` of the selected candidate.
    pub highlight: usize,
    /// "selected / total", shown only when the list does not fit one page.
    pub footer: Option<String>,
}

pub fn page_of(list: &CandidateList) -> Page {
    let total = list.items.len();
    let selected = list.selected.min(total.saturating_sub(1));
    let first = selected / PAGE_SIZE * PAGE_SIZE;
    let rows = list
        .items
        .iter()
        .skip(first)
        .take(PAGE_SIZE)
        .enumerate()
        .map(|(i, text)| Row {
            number: i + 1,
            text: text.clone(),
        })
        .collect();
    let footer = (total > PAGE_SIZE).then(|| format!("{}/{}", selected + 1, total));
    Page {
        rows,
        highlight: selected - first,
        footer,
    }
}

/// Window size in DIPs for rows whose text is `text_widths` wide.
pub fn window_size(text_widths: &[f32], has_footer: bool) -> (f32, f32) {
    let widest = text_widths.iter().copied().fold(MIN_TEXT_WIDTH, f32::max);
    let width = PADDING_X * 2.0 + NUMBER_WIDTH + NUMBER_GAP + widest;
    let footer = if has_footer { FOOTER_HEIGHT } else { 0.0 };
    let height = PADDING_Y * 2.0 + ROW_HEIGHT * text_widths.len() as f32 + footer;
    (width, height)
}

/// Top edge of row `index`, in DIPs.
pub fn row_top(index: usize) -> f32 {
    PADDING_Y + ROW_HEIGHT * index as f32
}

pub fn scale(dips: f32, dpi: u32) -> i32 {
    (dips * dpi as f32 / BASE_DPI as f32).round() as i32
}

/// Top-left corner for a window of `size` (device pixels): under `anchor`
/// when it fits in `work`, otherwise above it, otherwise pushed back inside.
pub fn place(anchor: RECT, size: (i32, i32), work: RECT) -> POINT {
    let (width, height) = size;
    let below = anchor.bottom + ANCHOR_GAP_PX;
    let above = anchor.top - ANCHOR_GAP_PX - height;
    let y = if below + height <= work.bottom {
        below
    } else if above >= work.top {
        above
    } else {
        (work.bottom - height).max(work.top)
    };
    let x = anchor.left.min(work.right - width).max(work.left);
    POINT { x, y }
}

/// Colours as `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub background: u32,
    pub border: u32,
    pub text: u32,
    pub number: u32,
    pub highlight: u32,
    pub highlight_text: u32,
}

pub const ACCENT: u32 = 0x2D6AE3;

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            background: 0x2B2B2B,
            border: 0x454545,
            text: 0xF0F0F0,
            number: 0xA0A0A0,
            highlight: ACCENT,
            highlight_text: 0xFFFFFF,
        }
    } else {
        Palette {
            background: 0xFBFBFB,
            border: 0xD0D0D0,
            text: 0x1B1B1B,
            number: 0x707070,
            highlight: ACCENT,
            highlight_text: 0xFFFFFF,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(count: usize, selected: usize) -> CandidateList {
        CandidateList {
            items: (0..count).map(|i| format!("候補{i}")).collect(),
            selected,
        }
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn short_list_is_one_page_without_footer() {
        let page = page_of(&list(3, 1));
        assert_eq!(page.rows.len(), 3);
        assert_eq!(
            page.rows[0],
            Row {
                number: 1,
                text: "候補0".into()
            }
        );
        assert_eq!(page.highlight, 1);
        assert_eq!(page.footer, None);
    }

    #[test]
    fn long_list_shows_the_page_of_the_selection() {
        let page = page_of(&list(25, 11));
        assert_eq!(page.rows.len(), PAGE_SIZE);
        assert_eq!(page.rows[0].text, "候補9");
        assert_eq!(page.rows[0].number, 1);
        assert_eq!(page.highlight, 2);
        assert_eq!(page.footer.as_deref(), Some("12/25"));
    }

    #[test]
    fn last_page_may_be_short() {
        let page = page_of(&list(20, 19));
        assert_eq!(page.rows.len(), 2);
        assert_eq!(page.highlight, 1);
    }

    #[test]
    fn out_of_range_selection_is_clamped() {
        let page = page_of(&list(4, 99));
        assert_eq!(page.highlight, 3);
        let empty = page_of(&list(0, 0));
        assert!(empty.rows.is_empty());
    }

    #[test]
    fn window_size_grows_with_the_widest_row_and_footer() {
        let (w, h) = window_size(&[40.0, 200.0], false);
        assert_eq!(w, PADDING_X * 2.0 + NUMBER_WIDTH + NUMBER_GAP + 200.0);
        assert_eq!(h, PADDING_Y * 2.0 + ROW_HEIGHT * 2.0);
        let (narrow, with_footer) = window_size(&[10.0], true);
        assert_eq!(
            narrow,
            PADDING_X * 2.0 + NUMBER_WIDTH + NUMBER_GAP + MIN_TEXT_WIDTH
        );
        assert_eq!(with_footer, PADDING_Y * 2.0 + ROW_HEIGHT + FOOTER_HEIGHT);
    }

    #[test]
    fn scaling_follows_dpi() {
        assert_eq!(scale(28.0, 96), 28);
        assert_eq!(scale(28.0, 144), 42);
        assert_eq!(scale(10.0, 120), 13);
    }

    #[test]
    fn window_goes_under_the_anchor_when_it_fits() {
        let at = place(rect(100, 100, 160, 120), (200, 150), rect(0, 0, 1920, 1080));
        assert_eq!(
            at,
            POINT {
                x: 100,
                y: 120 + ANCHOR_GAP_PX
            }
        );
    }

    #[test]
    fn window_flips_above_near_the_bottom_edge() {
        let at = place(
            rect(100, 1000, 160, 1020),
            (200, 150),
            rect(0, 0, 1920, 1080),
        );
        assert_eq!(
            at,
            POINT {
                x: 100,
                y: 1000 - ANCHOR_GAP_PX - 150
            }
        );
    }

    #[test]
    fn window_is_kept_inside_when_neither_side_fits() {
        let work = rect(0, 0, 400, 300);
        let at = place(rect(10, 140, 60, 160), (200, 250), work);
        assert_eq!(at.y, 50);
    }

    #[test]
    fn window_is_pushed_in_from_the_right_edge() {
        let at = place(
            rect(1800, 100, 1850, 120),
            (200, 100),
            rect(0, 0, 1920, 1080),
        );
        assert_eq!(at.x, 1720);
    }

    #[test]
    fn work_area_of_a_second_monitor_is_respected() {
        let work = rect(1920, 0, 3840, 1040);
        let at = place(rect(1900, 100, 1950, 120), (200, 100), work);
        assert_eq!(at.x, 1920);
    }

    #[test]
    fn highlight_uses_the_accent_in_both_themes() {
        assert_eq!(palette(false).highlight, 0x2D6AE3);
        assert_eq!(palette(true).highlight, 0x2D6AE3);
        assert_ne!(palette(false).background, palette(true).background);
    }
}
