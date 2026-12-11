//! Terminal demo: type romaji and watch the whole sentence get re-converted per key.
//!
//! Space opens candidates, Enter commits. Tab toggles the mode (半角/全角), F2 is 無変換
//! and F3 is 変換. Choices are learned in a file in the temp directory, not in `%APPDATA%`.

mod keys;
mod view;

use std::error::Error;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use crossterm::cursor::{MoveToColumn, MoveUp};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::queue;
use crossterm::style::Print;
use crossterm::terminal::{self, Clear, ClearType};
use lime_core::{Dictionary, Learning, NoLearning, Session};
use lime_learning::SqliteLearning;

const DEFAULT_DICT: &str = "../../data/build/lime.dict";
const LEARNING_FILE: &str = "lime-demo-learning.db";

/// Restores the terminal even when the loop exits through an error or panic.
struct RawModeGuard;

impl RawModeGuard {
    fn enable() -> io::Result<RawModeGuard> {
        terminal::enable_raw_mode()?;
        Ok(RawModeGuard)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

/// Erases the two composition lines, if they are on screen.
fn erase(out: &mut impl Write, drawn: bool) -> io::Result<()> {
    if drawn {
        queue!(out, MoveUp(1))?;
    }
    queue!(out, MoveToColumn(0), Clear(ClearType::FromCursorDown))
}

fn draw(out: &mut impl Write, session: &Session) -> io::Result<bool> {
    let view = session.view();
    if view.preedit.is_empty() && view.candidates.is_none() {
        return Ok(false);
    }
    queue!(
        out,
        Print(view::preedit_line(&view)),
        Print("\r\n"),
        Print(view::status_line(&view))
    )?;
    Ok(true)
}

enum Action {
    Continue,
    Quit,
}

fn handle_event(
    event: crossterm::event::KeyEvent,
    session: &mut Session,
    out: &mut impl Write,
    drawn: &mut bool,
) -> io::Result<Action> {
    let ctrl_c =
        event.modifiers.contains(KeyModifiers::CONTROL) && event.code == KeyCode::Char('c');
    if ctrl_c {
        return Ok(Action::Quit);
    }
    let Some(key) = keys::map_key(event) else {
        return Ok(Action::Continue);
    };
    let reaction = session.handle(key);
    if key == lime_core::Key::Escape && !reaction.consumed {
        return Ok(Action::Quit);
    }
    erase(out, *drawn)?;
    if let Some(text) = reaction.commit {
        queue!(out, Print(format!("確定: {text}\r\n")))?;
    }
    *drawn = draw(out, session)?;
    out.flush()?;
    Ok(Action::Continue)
}

/// First CLI argument, else the dictionary `cargo xtask dict` builds in the workspace.
fn dict_path() -> PathBuf {
    std::env::args_os().nth(1).map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(DEFAULT_DICT),
        PathBuf::from,
    )
}

fn open_dictionary() -> Result<Dictionary, Box<dyn Error>> {
    let path = dict_path();
    Dictionary::open(&path).map_err(|e| {
        format!(
            "cannot open dictionary {} ({e}); run `cargo xtask dict` or pass a path",
            path.display()
        )
        .into()
    })
}

fn open_learning() -> Arc<dyn Learning> {
    match SqliteLearning::open(std::env::temp_dir().join(LEARNING_FILE)) {
        Ok(store) => Arc::new(store),
        Err(_) => Arc::new(NoLearning),
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let dict = open_dictionary()?;
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("lime-demo needs an interactive terminal (stdin/stdout is not a TTY)".into());
    }
    let _guard = RawModeGuard::enable()?;
    let mut out = io::stdout();
    let mut session = Session::new(Arc::new(dict), open_learning());
    let mut drawn = false;
    queue!(
        out,
        Print("LIMEE ライブ変換デモ  Space: 候補  Enter: 確定  Tab: モード  Esc/Ctrl+C: 終了\r\n")
    )?;
    out.flush()?;
    loop {
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if let Action::Quit = handle_event(key, &mut session, &mut out, &mut drawn)? {
            queue!(out, Print("\r\n"))?;
            out.flush()?;
            return Ok(());
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lime-demo: {e}");
            ExitCode::FAILURE
        }
    }
}
