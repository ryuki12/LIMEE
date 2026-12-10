//! Live conversion: the whole input is re-converted after every keystroke.

use crate::converter::{Converter, Segment};
use crate::romaji::RomajiConverter;

use super::kana;
use super::selecting;
use super::{Ctx, FunctionKey, Key, PreeditSegment, SegmentStyle, State, Step};

/// Kana (or a literal) together with the keystrokes that produced it, so that
/// Backspace removes both and F9/F10 can show what was typed.
#[derive(Clone)]
struct Unit {
    raw: String,
    kana: String,
}

/// What the preedit shows: the live conversion, or one script forced by F6 to F10.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rendering {
    Converted,
    Forced(FunctionKey),
}

#[derive(Clone)]
pub(super) struct Live {
    romaji: RomajiConverter,
    units: Vec<Unit>,
    /// Conversion of the settled kana; kept so that `view` does not convert again.
    converted: Vec<Segment>,
    rendering: Rendering,
}

fn starts_composition(c: char) -> bool {
    c.is_ascii_lowercase() || matches!(c, '-' | ',' | '.')
}

fn is_literal(c: char) -> bool {
    c.is_ascii_digit() || c.is_ascii_uppercase()
}

fn accepts(c: char) -> bool {
    starts_composition(c) || c == '\'' || is_literal(c)
}

impl Live {
    /// Starts a composition with `c` only if `c` may begin one.
    pub(super) fn start_if_allowed(c: char, converter: &Converter) -> Option<Live> {
        starts_composition(c)
            .then(|| Live::start(c, converter))
            .flatten()
    }

    fn start(c: char, converter: &Converter) -> Option<Live> {
        let empty = Live {
            romaji: RomajiConverter::new(),
            units: Vec::new(),
            converted: Vec::new(),
            rendering: Rendering::Converted,
        };
        let live = empty.typed(c, converter);
        (!live.romaji.is_empty()).then_some(live)
    }

    fn typed(mut self, c: char, converter: &Converter) -> Live {
        if is_literal(c) {
            self.push_literal(c);
        } else {
            self.push_romaji(c);
        }
        self.rendering = Rendering::Converted;
        self.reconvert(converter)
    }

    fn push_romaji(&mut self, c: char) {
        let before = self.romaji.kana().len();
        let mut raw = self.romaji.pending();
        raw.push(c);
        if !self.romaji.push(c) {
            return;
        }
        let left = self.romaji.pending().chars().count();
        let used = raw.chars().count() - left;
        let grown = self.romaji.kana()[before..].to_string();
        if !grown.is_empty() {
            self.units.push(Unit {
                raw: raw.chars().take(used).collect(),
                kana: grown,
            });
        }
    }

    fn push_literal(&mut self, c: char) {
        self.settle();
        self.romaji.push_literal(c);
        self.units.push(Unit {
            raw: c.to_string(),
            kana: c.to_string(),
        });
    }

    /// Turns pending letters into kana (a lone `n` becomes ん).
    fn settle(&mut self) {
        let raw = self.romaji.pending();
        if raw.is_empty() {
            return;
        }
        let before = self.romaji.kana().len();
        self.romaji.finish();
        let kana = self.romaji.kana()[before..].to_string();
        self.units.push(Unit { raw, kana });
    }

    fn reconvert(mut self, converter: &Converter) -> Live {
        self.converted = converter.convert(self.romaji.kana());
        self
    }

    pub(super) fn settled(mut self, converter: &Converter) -> Live {
        if self.romaji.pending().is_empty() {
            return self;
        }
        self.settle();
        self.reconvert(converter)
    }

    /// Deletes a pending letter or else a kana; `None` when nothing is left.
    fn backspace(mut self, converter: &Converter) -> Option<Live> {
        if !self.romaji.pending().is_empty() {
            self.romaji.backspace();
        } else if let Some(unit) = self.units.pop() {
            unit.kana.chars().for_each(|_| {
                self.romaji.backspace();
            });
        }
        self.rendering = Rendering::Converted;
        (!self.romaji.is_empty()).then(|| self.reconvert(converter))
    }

    fn forced(self, key: FunctionKey, converter: &Converter) -> Live {
        let mut live = self.settled(converter);
        live.rendering = Rendering::Forced(key);
        live
    }

    pub(super) fn with_conversion(mut self) -> Live {
        self.rendering = Rendering::Converted;
        self
    }

    pub(super) fn segments(&self, converter: &Converter) -> Vec<Segment> {
        self.clone().settled(converter).converted
    }

    fn raw(&self) -> String {
        let typed: String = self.units.iter().map(|u| u.raw.as_str()).collect();
        typed + &self.romaji.pending()
    }

    fn forced_text(&self, key: FunctionKey) -> String {
        let kana = self.romaji.kana();
        match key {
            FunctionKey::Hiragana => kana::to_hiragana(kana),
            FunctionKey::FullKatakana => kana::to_katakana(kana),
            FunctionKey::HalfKatakana => kana::to_half_width_katakana(kana),
            FunctionKey::FullAlphanumeric => kana::to_full_width_ascii(&self.raw()),
            FunctionKey::HalfAlphanumeric => self.raw(),
        }
    }

    pub(super) fn commit_text(self, converter: &Converter) -> String {
        let live = self.settled(converter);
        match live.rendering {
            Rendering::Converted => live.converted.iter().map(|s| s.surface.as_str()).collect(),
            Rendering::Forced(key) => live.forced_text(key),
        }
    }

    pub(super) fn preedit(&self) -> Vec<PreeditSegment> {
        let segment = |text: String, style| PreeditSegment { text, style };
        if let Rendering::Forced(key) = self.rendering {
            return vec![segment(self.forced_text(key), SegmentStyle::Live)];
        }
        let live = self
            .converted
            .iter()
            .map(|s| segment(s.surface.clone(), SegmentStyle::Live));
        let pending = self.romaji.pending();
        let pending = (!pending.is_empty()).then(|| segment(pending, SegmentStyle::Pending));
        live.chain(pending).collect()
    }
}

pub(super) fn on_key(live: Live, key: Key, ctx: &Ctx) -> Step {
    let converter = ctx.converter();
    match key {
        Key::Char(c) if accepts(c) => Step::consumed(State::Live(live.typed(c, &converter))),
        Key::Char(_) => {
            let text = live.commit_text(&converter);
            Step {
                state: State::Idle,
                reaction: super::Reaction {
                    consumed: false,
                    commit: Some(text),
                },
            }
        }
        Key::Backspace => {
            Step::consumed(live.backspace(&converter).map_or(State::Idle, State::Live))
        }
        Key::Enter => Step::commit(State::Idle, live.commit_text(&converter)),
        Key::Escape => Step::consumed(State::Idle),
        Key::Space | Key::Henkan => selecting::open(live, ctx),
        Key::Muhenkan => {
            let target = match live.rendering {
                Rendering::Forced(FunctionKey::FullKatakana) => FunctionKey::Hiragana,
                _ => FunctionKey::FullKatakana,
            };
            Step::consumed(State::Live(live.forced(target, &converter)))
        }
        Key::Function(function) => Step::consumed(State::Live(live.forced(function, &converter))),
        Key::CtrlDelete => Step::ignored(State::Live(live)),
        _ => Step::consumed(State::Live(live)),
    }
}
