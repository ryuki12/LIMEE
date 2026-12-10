//! Terminal demo: type romaji and watch the whole sentence get re-converted per key.

use std::error::Error;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use crossterm::cursor::{MoveToColumn, MoveUp};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::queue;
use crossterm::style::Print;
use crossterm::terminal::{self, Clear, ClearType};
use lime_core::{Dictionary, LiveEngine};

const SEPARATOR: &str = "|";
const DEFAULT_DICT: &str = "../../data/build/lime.dict";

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

fn kana_line(engine: &LiveEngine) -> String {
    format!("かな: {}", engine.kana())
}

fn converted_line(engine: &LiveEngine) -> String {
    let surfaces: Vec<String> = engine.segments().into_iter().map(|s| s.surface).collect();
    let converted = surfaces.concat();
    let preedit = engine.preedit();
    let pending = preedit.strip_prefix(&converted).unwrap_or_default();
    let mut parts = surfaces;
    if !pending.is_empty() {
        parts.push(pending.to_string());
    }
    format!("変換: {}", parts.join(SEPARATOR))
}

fn redraw(out: &mut impl Write, engine: &LiveEngine, drawn: bool) -> io::Result<()> {
    if drawn {
        queue!(out, MoveUp(1))?;
    }
    queue!(
        out,
        MoveToColumn(0),
        Clear(ClearType::FromCursorDown),
        Print(kana_line(engine)),
        Print("\r\n"),
        Print(converted_line(engine))
    )?;
    out.flush()
}

fn commit_line(out: &mut impl Write, text: &str, drawn: bool) -> io::Result<()> {
    if drawn {
        queue!(out, MoveUp(1))?;
    }
    queue!(
        out,
        MoveToColumn(0),
        Clear(ClearType::FromCursorDown),
        Print(format!("確定: {text}\r\n"))
    )?;
    out.flush()
}

enum Action {
    Continue,
    Quit,
}

fn handle_key(
    key: KeyEvent,
    engine: &mut LiveEngine,
    out: &mut impl Write,
    drawn: &mut bool,
) -> io::Result<Action> {
    let ctrl_c = key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
    if key.code == KeyCode::Esc || ctrl_c {
        return Ok(Action::Quit);
    }
    match key.code {
        KeyCode::Enter if !engine.is_empty() => {
            let text = engine.commit();
            commit_line(out, &text, *drawn)?;
            *drawn = false;
        }
        KeyCode::Backspace => {
            engine.backspace();
        }
        KeyCode::Char(c) => {
            engine.push_char(c);
        }
        _ => return Ok(Action::Continue),
    }
    if !engine.is_empty() || *drawn {
        redraw(out, engine, *drawn)?;
        *drawn = true;
    }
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

fn run() -> Result<(), Box<dyn Error>> {
    let dict = open_dictionary()?;
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("lime-demo needs an interactive terminal (stdin/stdout is not a TTY)".into());
    }
    let _guard = RawModeGuard::enable()?;
    let mut out = io::stdout();
    let mut engine = LiveEngine::new(Arc::new(dict));
    let mut drawn = false;
    queue!(
        out,
        Print("LIME ライブ変換デモ  Enter: 確定  Esc/Ctrl+C: 終了\r\n")
    )?;
    out.flush()?;
    loop {
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if let Action::Quit = handle_key(key, &mut engine, &mut out, &mut drawn)? {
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
