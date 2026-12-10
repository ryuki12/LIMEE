//! Candidate selection after Space: one focused segment, its candidate list, and the
//! segments around it.

use crate::converter::Segment;

use super::candidates;
use super::live::Live;
use super::{CandidateList, Ctx, Key, PreeditSegment, Reaction, SegmentStyle, State, Step};

/// Keys 1 to 9 choose within the page of this many items that holds the selection.
const PAGE_SIZE: usize = 9;

#[derive(Clone)]
struct Chosen {
    reading: String,
    surface: String,
    /// The user selected a candidate for this segment; only these are learned.
    picked: bool,
}

impl Chosen {
    fn from_converted(segment: Segment) -> Chosen {
        Chosen {
            reading: segment.reading,
            surface: segment.surface,
            picked: false,
        }
    }
}

pub(super) struct Selecting {
    /// The typing state Escape goes back to.
    live: Live,
    segments: Vec<Chosen>,
    focus: usize,
    pub(super) list: CandidateList,
}

enum Resize {
    Shrink,
    Extend,
}

pub(super) fn open(live: Live, ctx: &Ctx) -> Step {
    let segments = live
        .segments(&ctx.converter())
        .into_iter()
        .map(Chosen::from_converted)
        .collect();
    let live = live.with_conversion();
    let selecting = Selecting::focused_on(live, segments, 0, ctx);
    Step::consumed(State::Selecting(selecting))
}

impl Selecting {
    fn focused_on(live: Live, segments: Vec<Chosen>, focus: usize, ctx: &Ctx) -> Selecting {
        let list = candidates::build(ctx, &segments[focus].reading, &segments[focus].surface);
        Selecting {
            live,
            segments,
            focus,
            list,
        }
    }

    fn refresh_list(self, ctx: &Ctx) -> Selecting {
        Selecting::focused_on(self.live, self.segments, self.focus, ctx)
    }

    pub(super) fn preedit(&self) -> Vec<PreeditSegment> {
        self.segments
            .iter()
            .enumerate()
            .map(|(i, segment)| PreeditSegment {
                text: segment.surface.clone(),
                style: if i == self.focus {
                    SegmentStyle::Focused
                } else {
                    SegmentStyle::Converted
                },
            })
            .collect()
    }

    /// The whole text, learning every choice the user made on the way.
    pub(super) fn commit(&self, ctx: &Ctx) -> String {
        for chosen in self.segments.iter().filter(|c| c.picked) {
            ctx.learning.record(&chosen.reading, &chosen.surface);
        }
        self.segments.iter().map(|c| c.surface.as_str()).collect()
    }

    fn select(mut self, index: usize) -> Selecting {
        let chosen = &mut self.segments[self.focus];
        chosen.surface = self.list.items[index].clone();
        chosen.picked = true;
        self.list.selected = index;
        self
    }

    fn step(self, forward: bool) -> Selecting {
        let len = self.list.items.len();
        let selected = self.list.selected;
        let next = if forward {
            (selected + 1) % len
        } else {
            (selected + len - 1) % len
        };
        self.select(next)
    }

    fn pick_on_page(self, number: usize) -> Selecting {
        let index = self.list.selected / PAGE_SIZE * PAGE_SIZE + number - 1;
        if index < self.list.items.len() {
            self.select(index)
        } else {
            self
        }
    }

    fn move_focus(self, forward: bool, ctx: &Ctx) -> Selecting {
        let target = if forward {
            (self.focus + 1).min(self.segments.len() - 1)
        } else {
            self.focus.saturating_sub(1)
        };
        if target == self.focus {
            return self;
        }
        Selecting::focused_on(self.live, self.segments, target, ctx)
    }

    fn forget(mut self, ctx: &Ctx) -> Selecting {
        let chosen = &mut self.segments[self.focus];
        ctx.learning.forget(&chosen.reading, &chosen.surface);
        chosen.picked = false;
        self.refresh_list(ctx)
    }

    /// Moves the end of the focused segment by one kana and converts the text after it
    /// afresh; segments before the focus keep what the user has seen and chosen.
    fn resize(self, how: Resize, ctx: &Ctx) -> Selecting {
        let focused = &self.segments[self.focus];
        let after: String = self.segments[self.focus + 1..]
            .iter()
            .map(|c| c.reading.as_str())
            .collect();
        let Some((reading, rest)) = split_for(how, &focused.reading, &after) else {
            return self;
        };
        let converter = ctx.converter();
        let mut segments = self.segments[..self.focus].to_vec();
        segments.push(Chosen {
            surface: candidates::best_surface(ctx, &reading, &converter),
            reading,
            picked: false,
        });
        segments.extend(
            converter
                .convert(&rest)
                .into_iter()
                .map(Chosen::from_converted),
        );
        Selecting::focused_on(self.live, segments, self.focus, ctx)
    }
}

/// New focused reading and the text after it, or `None` when it cannot move that way.
fn split_for(how: Resize, focused: &str, after: &str) -> Option<(String, String)> {
    match how {
        Resize::Shrink => {
            let last = focused.chars().next_back()?;
            let keep = focused.len() - last.len_utf8();
            (keep > 0).then(|| (focused[..keep].to_string(), format!("{last}{after}")))
        }
        Resize::Extend => {
            let first = after.chars().next()?;
            let rest = &after[first.len_utf8()..];
            Some((format!("{focused}{first}"), rest.to_string()))
        }
    }
}

pub(super) fn on_key(sel: Selecting, key: Key, ctx: &Ctx) -> Step {
    let next = |sel: Selecting| Step::consumed(State::Selecting(sel));
    match key {
        Key::Space | Key::Henkan | Key::Down => next(sel.step(true)),
        Key::ShiftSpace | Key::Up => next(sel.step(false)),
        Key::Char(c @ '1'..='9') => next(sel.pick_on_page(c as usize - '0' as usize)),
        Key::Left => next(sel.move_focus(false, ctx)),
        Key::Right => next(sel.move_focus(true, ctx)),
        Key::ShiftLeft => next(sel.resize(Resize::Shrink, ctx)),
        Key::ShiftRight => next(sel.resize(Resize::Extend, ctx)),
        Key::CtrlDelete => next(sel.forget(ctx)),
        Key::Enter => Step::commit(State::Idle, sel.commit(ctx)),
        Key::Escape | Key::Backspace => Step::consumed(State::Live(sel.live)),
        Key::Char(c) => commit_then_type(sel, c, ctx),
        _ => next(sel),
    }
}

/// Commits everything and lets `c` begin the next composition, if it can.
fn commit_then_type(sel: Selecting, c: char, ctx: &Ctx) -> Step {
    let text = sel.commit(ctx);
    match Live::start_if_allowed(c, &ctx.converter()) {
        Some(live) => Step::commit(State::Live(live), text),
        None => Step {
            state: State::Idle,
            reaction: Reaction {
                consumed: false,
                commit: Some(text),
            },
        },
    }
}
