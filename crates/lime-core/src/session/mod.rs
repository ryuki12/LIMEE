//! The composition as a state machine: keys in, a `Reaction` and a `View` out.
//!
//! Everything the IME does between the first keystroke and the commit lives
//! here, free of Windows types, so the TSF layer only translates keys and
//! draws `View`. See docs/SPEC.md "操作" for the behavior this encodes.

use std::sync::Arc;

use crate::converter::Converter;
use crate::dict::Dictionary;
use crate::learning::Learning;

mod candidates;
mod english;
mod kana;
mod live;
mod resize;
mod selecting;
mod symbols;
mod typed;
mod unit;

use live::Live;
use selecting::Selecting;

const FULL_WIDTH_SPACE: &str = "\u{3000}";

/// A key after the TSF layer has resolved modifiers and keyboard layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A printable character typed without Ctrl or Alt: romaji letters, digits and the
    /// ASCII symbols the keyboard layout produces.
    Char(char),
    /// A numeric keypad key (`0` to `9`, `+ - * / .`). Always the character as typed.
    Numpad(char),
    /// A key with no meaning while composing (Delete, Home, End, ...) that must not
    /// reach the application either.
    NoOp,
    Backspace,
    Enter,
    Escape,
    Space,
    ShiftSpace,
    /// The 変換 key.
    Henkan,
    /// The 無変換 key.
    Muhenkan,
    Up,
    Down,
    Left,
    Right,
    ShiftLeft,
    ShiftRight,
    /// F6 to F10.
    Function(FunctionKey),
    CtrlDelete,
    /// 半角/全角, or Alt + ` on a US layout.
    ToggleMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionKey {
    Hiragana,
    FullKatakana,
    HalfKatakana,
    FullAlphanumeric,
    HalfAlphanumeric,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    #[default]
    Japanese,
    Alphanumeric,
}

/// What the TSF layer must do after a key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reaction {
    /// False: the key was not ours; let the application have it.
    pub consumed: bool,
    /// Text to insert as final before showing the new `View`.
    pub commit: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentStyle {
    /// Live conversion, not yet looked at by the user.
    Live,
    /// The segment the candidate window belongs to.
    Focused,
    /// A segment the user has already moved past while selecting.
    Converted,
    /// Romaji letters not yet turned into kana.
    Pending,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreeditSegment {
    pub text: String,
    pub style: SegmentStyle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CandidateList {
    pub items: Vec<String>,
    pub selected: usize,
}

/// Everything the TSF layer needs to draw. An empty `preedit` means no composition.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub mode: InputMode,
    pub preedit: Vec<PreeditSegment>,
    pub candidates: Option<CandidateList>,
}

pub struct Session {
    dict: Arc<Dictionary>,
    learning: Arc<dyn Learning>,
    mode: InputMode,
    state: State,
}

enum State {
    Idle,
    Live(Live),
    Selecting(Selecting),
}

/// What a key leads to: the next state and what the TSF layer must do.
struct Step {
    state: State,
    reaction: Reaction,
}

impl Step {
    fn consumed(state: State) -> Step {
        Step {
            state,
            reaction: Reaction {
                consumed: true,
                commit: None,
            },
        }
    }

    fn ignored(state: State) -> Step {
        Step {
            state,
            reaction: Reaction::default(),
        }
    }

    fn commit(state: State, text: String) -> Step {
        Step {
            state,
            reaction: Reaction {
                consumed: true,
                commit: Some(text),
            },
        }
    }
}

/// The read-only collaborators every transition needs.
struct Ctx<'a> {
    dict: &'a Dictionary,
    learning: &'a dyn Learning,
}

impl<'a> Ctx<'a> {
    fn converter(&self) -> Converter<'a> {
        Converter::with_learning(self.dict, self.learning)
    }
}

impl InputMode {
    fn toggled(self) -> InputMode {
        match self {
            InputMode::Japanese => InputMode::Alphanumeric,
            InputMode::Alphanumeric => InputMode::Japanese,
        }
    }
}

impl State {
    /// Text to hand to the application when the composition ends for a reason other than Enter.
    fn into_commit(self, ctx: &Ctx) -> Option<String> {
        match self {
            State::Idle => None,
            State::Live(live) => Some(live.commit_text(ctx)),
            State::Selecting(selecting) => Some(selecting.commit(ctx)),
        }
    }
}

/// Keys that change the mode while nothing is being composed.
fn idle_mode_key(mode: InputMode, key: Key) -> Option<InputMode> {
    match (mode, key) {
        (_, Key::Henkan) => Some(InputMode::Japanese),
        (InputMode::Japanese, Key::Muhenkan) => Some(InputMode::Alphanumeric),
        _ => None,
    }
}

fn idle_key(key: Key, ctx: &Ctx) -> Step {
    match key {
        Key::Char(c) => Live::start_if_allowed(c, ctx).map_or_else(
            || Step::ignored(State::Idle),
            |live| Step::consumed(State::Live(live)),
        ),
        Key::Space => Step::commit(State::Idle, FULL_WIDTH_SPACE.to_string()),
        _ => Step::ignored(State::Idle),
    }
}

impl Session {
    pub fn new(dict: Arc<Dictionary>, learning: Arc<dyn Learning>) -> Session {
        Session {
            dict,
            learning,
            mode: InputMode::default(),
            state: State::Idle,
        }
    }

    fn ctx(&self) -> Ctx<'_> {
        Ctx {
            dict: &self.dict,
            learning: &*self.learning,
        }
    }

    pub fn handle(&mut self, key: Key) -> Reaction {
        let state = std::mem::replace(&mut self.state, State::Idle);
        let ctx = Ctx {
            dict: &self.dict,
            learning: &*self.learning,
        };
        let (mode, step) = route(self.mode, state, key, &ctx);
        self.mode = mode;
        self.state = step.state;
        step.reaction
    }

    pub fn view(&self) -> View {
        let (preedit, candidates) = match &self.state {
            State::Idle => (Vec::new(), None),
            State::Live(live) => (live.preedit(), None),
            State::Selecting(selecting) => (selecting.preedit(), Some(selecting.list.clone())),
        };
        View {
            mode: self.mode,
            preedit,
            candidates,
        }
    }

    /// What to ask the neural engine after a key: the kana of the live text, so that its
    /// answer can be shown in place of the dictionary's conversion. `None` when there is
    /// nothing to ask: no composition, the candidate list or an F6 to F10 form on screen,
    /// alphanumeric mode, a typed alphabet run in the input, the input already settled by
    /// what the user chose, or an answer for this text already shown.
    ///
    /// Digits and symbols typed among the kana are part of the kana, so the engine sees
    /// them as typed (`2005ねん`, `あり（`); a symbol comes back in the width the reading
    /// has. The kana can be the same as after the previous key, when only a letter of
    /// romaji not yet settled was typed; a caller that has asked already should not ask
    /// again.
    pub fn refine_request(&self) -> Option<String> {
        match &self.state {
            State::Live(live) if self.mode == InputMode::Japanese => {
                live.refine_request(&self.ctx())
            }
            _ => None,
        }
    }

    /// Shows the neural engine's `surface` for `kana`, which `refine_request` returned.
    /// Returns whether what is shown changed.
    ///
    /// `kana` is the reading now or the start of it, as an answer can come after more was
    /// typed. For the start, `surface` is read back for it and continued to the reading by
    /// the rule of `Shown::continued`; it never replaces what an answer as long or longer
    /// settled. Otherwise, after Backspace, in the candidate list, with nothing typed, or
    /// in an F6 to F10 form, it changes nothing. It is read back as dictionary words
    /// (`Converter::convert_to`), so a `surface` that does not spell `kana` changes nothing
    /// either. What the user chose before still wins over it. Space then opens the
    /// candidates of its bunsetsu with the shown text first, and Enter commits it.
    pub fn refine(&mut self, kana: &str, surface: &str) -> bool {
        let ctx = Ctx {
            dict: &self.dict,
            learning: &*self.learning,
        };
        match &mut self.state {
            State::Live(live) if self.mode == InputMode::Japanese => {
                live.refine(kana, surface, &ctx)
            }
            _ => false,
        }
    }

    /// Drops the composition without committing, e.g. after the application ended it.
    pub fn reset(&mut self) {
        self.state = State::Idle;
    }
}

fn route(mode: InputMode, state: State, key: Key, ctx: &Ctx) -> (InputMode, Step) {
    if key == Key::ToggleMode {
        let commit = state.into_commit(ctx);
        let step = Step {
            state: State::Idle,
            reaction: Reaction {
                consumed: true,
                commit,
            },
        };
        return (mode.toggled(), step);
    }
    if matches!(state, State::Idle)
        && let Some(next) = idle_mode_key(mode, key)
    {
        return (next, Step::consumed(State::Idle));
    }
    let step = match (mode, state) {
        (InputMode::Alphanumeric, state) => Step::ignored(state),
        (InputMode::Japanese, State::Idle) => idle_key(key, ctx),
        (InputMode::Japanese, State::Live(live)) => live::on_key(live, key, ctx),
        (InputMode::Japanese, State::Selecting(sel)) => selecting::on_key(sel, key, ctx),
    };
    (mode, step)
}

#[cfg(test)]
mod tests;
