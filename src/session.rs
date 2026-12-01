//! Interactive TUI session (terminal setup, event loop).

use crate::mcp::{McpClient, ToolInfo};
use crate::render::render;
use crate::tui::App;
use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use crossterm::{execute, terminal::EnterAlternateScreen, terminal::LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::time::Duration;

pub struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<Self> {
        enable_raw_mode().context("failed to enable raw mode")?;
        execute!(std::io::stdout(), EnterAlternateScreen).context("failed to enter alternate screen")?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(std::io::stdout(), LeaveAlternateScreen);
    }
}

pub async fn run_session(client: &mut McpClient, tools: Vec<ToolInfo>) -> Result<()> {
    let _guard = TerminalGuard::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout()))?;
    let mut app = App::new(tools);

    event_loop(&mut app, client, &mut terminal).await
}

async fn event_loop(
    app: &mut App,
    client: &mut McpClient,
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
) -> Result<()> {
    let mut needs_draw = true;
    loop {
        if needs_draw {
            terminal.draw(|frame| render(frame, app))?;
            needs_draw = false;
        }

        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) => {
                    if handle_key(app, client, key).await? {
                        return Ok(());
                    }
                }
                Event::Resize(..) => {}
                _ => {}
            }
            needs_draw = true;
        }
    }
}

async fn handle_key(app: &mut App, client: &mut McpClient, key: KeyEvent) -> Result<bool> {
    if key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('q'))
    {
        return Ok(true);
    }

    if app.form.is_some() {
        handle_form_key(app, client, key).await
    } else {
        handle_list_key(app, key)
    }
}

fn handle_list_key(app: &mut App, key: KeyEvent) -> Result<bool> {
    match key.code {
        KeyCode::Char('q') | KeyCode::Esc => return Ok(true),
        KeyCode::Char('j') | KeyCode::Down => app.select_next(),
        KeyCode::Char('k') | KeyCode::Up => app.select_prev(),
        KeyCode::Enter | KeyCode::Char('c') => app.enter_call_form(),
        _ => {}
    }
    Ok(false)
}

async fn handle_form_key(app: &mut App, client: &mut McpClient, key: KeyEvent) -> Result<bool> {
    match key.code {
        KeyCode::Esc => app.exit_call_form(),
        KeyCode::Enter => submit_form(app, client).await?,
        KeyCode::Down => app.move_param(1),
        KeyCode::Up => app.move_param(-1),
        KeyCode::Backspace => app.backspace(),
        KeyCode::Char(c) => app.push_char(c),
        _ => {}
    }
    Ok(false)
}

async fn submit_form(app: &mut App, client: &mut McpClient) -> Result<()> {
    let arguments = match app.build_arguments() {
        Ok(args) => args,
        Err(err) => {
            app.set_result(true, err.to_string());
            return Ok(());
        }
    };
    let tool_name = match app.selected_tool() {
        Some(tool) => tool.name.clone(),
        None => return Ok(()),
    };
    match client.call_tool(&tool_name, arguments).await {
        Ok(result) => app.set_result(result.is_error, result.text()),
        Err(err) => app.set_result(true, format!("{err}")),
    }
    Ok(())
}
