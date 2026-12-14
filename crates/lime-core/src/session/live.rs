//! Live conversion: the whole input is re-converted after every keystroke.

use crate::converter::Segment;
use crate::learning::{bunsetsu_key, raw_input_key};
use crate::romaji::RomajiConverter;

use super::kana;
use super::selecting;
use super::symbols;
use super::typed::{Run, Typed, Unit};
use super::{Ctx, FunctionKey, Key, PreeditSegment, SegmentStyle, State, Step};

/// What the preedit shows: the live conversion, or one script forced by F6 to F10.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rendering {
    Converted,
    Forced(FunctionKey),
}

/// Where the shown conversion comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Basis {
    /// The dictionary alone.
    Dictionary,
    /// The neural engine's answer for exactly the kana typed so far, read back as words.
    Answer,
}

#[derive(Clone)]
pub(super) struct Live {
    romaji: RomajiConverter,
    typed: Typed,
    /// Conversion of the settled kana; kept so that `view` does not convert again.
    converted: Vec<Segment>,
    /// The whole input is a typed text the user chose before, shown as one segment.
    learned_typed: bool,
    basis: Basis,
    rendering: Rendering,
}

fn joined(segments: &[Segment]) -> String {
    segments.iter().map(|s| s.surface.as_str()).collect()
}

/// A capital starts an alphabet run, as Shift+letter does in other IMEs.
fn starts_composition(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '-' | ',' | '.') || symbols::full_width(c).is_some()
}

fn accepts(c: char) -> bool {
    starts_composition(c) || c.is_ascii_digit()
}

fn forces_typed_letters(key: FunctionKey) -> bool {
    matches!(
        key,
        FunctionKey::FullAlphanumeric | FunctionKey::HalfAlphanumeric
    )
}

impl Live {
    /// Starts a composition with `c` only if `c` may begin one.
    pub(super) fn start_if_allowed(c: char, ctx: &Ctx) -> Option<Live> {
        starts_composition(c).then(|| Live::start(c, ctx)).flatten()
    }

    fn start(c: char, ctx: &Ctx) -> Option<Live> {
        let empty = Live {
            romaji: RomajiConverter::new(),
            typed: Typed::default(),
            converted: Vec::new(),
            learned_typed: false,
            basis: Basis::Dictionary,
            rendering: Rendering::Converted,
        };
        let live = empty.typed(c, ctx);
        (!live.romaji.is_empty()).then_some(live)
    }

    fn typed(mut self, c: char, ctx: &Ctx) -> Live {
        if c.is_ascii_uppercase() || self.typed.in_alphabet_run() {
            self.push_literal(c, c, Run::Alphabet);
        } else if c.is_ascii_digit() {
            self.push_literal(c, c, Run::Romaji);
        } else if let Some(full) = self.symbol_form(c) {
            self.push_literal(c, full, Run::Romaji);
        } else {
            self.push_romaji(c);
        }
        self.rendering = Rendering::Converted;
        self.reconvert(ctx)
    }

    /// A keypad key: the character as typed, never a romaji symbol (`.` is not 。).
    fn typed_literal(mut self, c: char, ctx: &Ctx) -> Live {
        self.push_literal(c, c, Run::Romaji);
        self.rendering = Rendering::Converted;
        self.reconvert(ctx)
    }

    /// The full-width form of `c`, unless the romaji table takes it: a lone `n` makes
    /// an apostrophe the separator in `kan'i`.
    fn symbol_form(&self, c: char) -> Option<char> {
        let separates_hatsuon = c == '\'' && self.romaji.pending() == "n";
        symbols::full_width(c).filter(|_| !separates_hatsuon)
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
            self.typed.push(Unit {
                run: Run::Romaji,
                raw: raw.chars().take(used).collect(),
                kana: grown,
            });
        }
    }

    /// Appends `shown` for the keystroke `raw`.
    fn push_literal(&mut self, raw: char, shown: char, run: Run) {
        self.settle();
        self.romaji.push_literal(shown);
        self.typed.push(Unit {
            run,
            raw: raw.to_string(),
            kana: shown.to_string(),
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
        self.typed.push(Unit {
            run: Run::Romaji,
            raw,
            kana,
        });
    }

    fn reconvert(mut self, ctx: &Ctx) -> Live {
        let learned = self.learned_text(ctx);
        self.learned_typed = learned.is_some();
        self.basis = Basis::Dictionary;
        self.converted = match learned {
            Some(surface) => vec![Segment::literal(
                self.romaji.kana().to_string(),
                surface,
                ctx.dict.unknown_pos(),
            )],
            None => self.convert_runs(ctx),
        };
        self
    }

    /// What the user chose earlier for exactly the keystrokes typed so far.
    fn learned_text(&self, ctx: &Ctx) -> Option<String> {
        if self.typed.has_alphabet() {
            return None;
        }
        ctx.learning.lookup(&raw_input_key(&self.raw()))
    }

    /// Kana runs go through the converter; an alphabet run is one segment as typed.
    fn convert_runs(&self, ctx: &Ctx) -> Vec<Segment> {
        let converter = ctx.converter();
        if !self.typed.has_alphabet() {
            return converter.convert(self.romaji.kana());
        }
        self.typed
            .runs()
            .into_iter()
            .flat_map(|(run, kana)| match run {
                Run::Romaji => converter.convert(&kana),
                Run::Alphabet => vec![Segment::literal(kana.clone(), kana, ctx.dict.unknown_pos())],
            })
            .collect()
    }

    pub(super) fn settled(mut self, ctx: &Ctx) -> Live {
        if self.romaji.pending().is_empty() {
            return self;
        }
        self.settle();
        self.reconvert(ctx)
    }

    /// Deletes a pending letter or else one kana; `None` when nothing is left.
    fn backspace(mut self, ctx: &Ctx) -> Option<Live> {
        if !self.romaji.pending().is_empty() {
            self.romaji.backspace();
        } else if let Some(unit) = self.typed.pop() {
            self.romaji.backspace();
            if let Some(rest) = unit.without_last_kana() {
                self.typed.push(rest);
            }
        }
        self.rendering = Rendering::Converted;
        (!self.romaji.is_empty()).then(|| self.reconvert(ctx))
    }

    fn forced(self, key: FunctionKey, ctx: &Ctx) -> Live {
        let mut live = self.settled(ctx);
        live.rendering = Rendering::Forced(key);
        live
    }

    pub(super) fn with_conversion(mut self) -> Live {
        self.rendering = Rendering::Converted;
        self
    }

    /// The kana to ask the neural engine about: what the live text is made of, when it is
    /// the dictionary's and is one run of kana (digits and symbols typed in it are part of
    /// the reading). Nothing when the input is already settled by what the user chose, when
    /// it holds a typed alphabet run, or when something else than the conversion is shown.
    pub(super) fn refine_request(&self, ctx: &Ctx) -> Option<String> {
        let kana = self.romaji.kana();
        let askable = self.rendering == Rendering::Converted
            && self.basis == Basis::Dictionary
            && !self.typed.has_alphabet()
            && !kana.is_empty()
            && !self.decided_by_learning(kana, ctx);
        askable.then(|| kana.to_string())
    }

    /// Whatever the user taught for this whole input is shown whatever the engine says.
    fn decided_by_learning(&self, kana: &str, ctx: &Ctx) -> bool {
        self.learned_typed
            || ctx.learning.lookup(kana).is_some()
            || ctx.learning.lookup(&bunsetsu_key(kana)).is_some()
    }

    /// Shows `surface` as the conversion of `kana`, if the live text is exactly that
    /// reading and the dictionary can spell `surface` from it. Whether the view changed.
    pub(super) fn refine(&mut self, kana: &str, surface: &str, ctx: &Ctx) -> bool {
        if self.refine_request(ctx).as_deref() != Some(kana) {
            return false;
        }
        let Some(segments) = ctx.converter().convert_to(kana, surface) else {
            return false;
        };
        let changed = joined(&segments) != joined(&self.converted);
        self.converted = segments;
        self.basis = Basis::Answer;
        changed
    }

    pub(super) fn converted(&self) -> &[Segment] {
        &self.converted
    }

    pub(super) fn typed_runs(&self) -> &Typed {
        &self.typed
    }

    fn raw(&self) -> String {
        self.typed.raw() + &self.romaji.pending()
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

    /// The text to insert. Committing the typed letters of F9/F10 is a choice, so
    /// the same keystrokes show that text from the start next time.
    pub(super) fn commit_text(self, ctx: &Ctx) -> String {
        let live = self.settled(ctx);
        match live.rendering {
            Rendering::Converted => live.converted.iter().map(|s| s.surface.as_str()).collect(),
            Rendering::Forced(key) => {
                let text = live.forced_text(key);
                if forces_typed_letters(key) && !live.typed.has_alphabet() {
                    ctx.learning.record(&raw_input_key(&live.raw()), &text);
                }
                text
            }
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
        let pending = (!pending.is_empty() && !self.learned_typed)
            .then(|| segment(pending, SegmentStyle::Pending));
        live.chain(pending).collect()
    }
}

pub(super) fn on_key(live: Live, key: Key, ctx: &Ctx) -> Step {
    match key {
        Key::Char(c) if accepts(c) => Step::consumed(State::Live(live.typed(c, ctx))),
        Key::Numpad(c) => Step::consumed(State::Live(live.typed_literal(c, ctx))),
        Key::Char(_) => {
            let text = live.commit_text(ctx);
            Step {
                state: State::Idle,
                reaction: super::Reaction {
                    consumed: false,
                    commit: Some(text),
                },
            }
        }
        Key::Backspace => Step::consumed(live.backspace(ctx).map_or(State::Idle, State::Live)),
        Key::Enter => Step::commit(State::Idle, live.commit_text(ctx)),
        Key::Escape => Step::consumed(State::Idle),
        Key::Space | Key::Henkan => selecting::open(live, ctx),
        Key::Muhenkan => {
            let target = match live.rendering {
                Rendering::Forced(FunctionKey::FullKatakana) => FunctionKey::Hiragana,
                _ => FunctionKey::FullKatakana,
            };
            Step::consumed(State::Live(live.forced(target, ctx)))
        }
        Key::Function(function) => Step::consumed(State::Live(live.forced(function, ctx))),
        Key::CtrlDelete => Step::ignored(State::Live(live)),
        _ => Step::consumed(State::Live(live)),
    }
}
