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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl_key(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    fn app() -> App {
        App::new(vec![
            ToolInfo {
                name: "echo".to_string(),
                description: None,
                input_schema: json!({
                    "type": "object",
                    "properties": { "text": {"type": "string"} },
                    "required": ["text"]
                }),
            },
            ToolInfo {
                name: "other".to_string(),
                description: None,
                input_schema: json!({"type": "object", "properties": {}}),
            },
        ])
    }

    fn client() -> McpClient {
        McpClient::new("http://127.0.0.1:1/unused")
    }

    #[tokio::test]
    async fn q_quits_in_list_mode() {
        let mut app = app();
        let mut client = client();
        assert!(handle_key(&mut app, &mut client, key(KeyCode::Char('q'))).await.unwrap());
    }

    #[tokio::test]
    async fn esc_quits_in_list_mode() {
        let mut app = app();
        let mut client = client();
        assert!(handle_key(&mut app, &mut client, key(KeyCode::Esc)).await.unwrap());
    }

    #[tokio::test]
    async fn ctrl_c_quits_in_both_modes() {
        let mut app = app();
        let mut client = client();
        assert!(handle_key(&mut app, &mut client, ctrl_key('c')).await.unwrap());
        // in form mode
        app.enter_call_form();
        assert!(handle_key(&mut app, &mut client, ctrl_key('c')).await.unwrap());
    }

    #[tokio::test]
    async fn j_moves_selection_in_list_mode() {
        let mut app = app();
        let mut client = client();
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Char('j'))).await.unwrap());
        assert_eq!(app.selected, 1);
    }

    #[tokio::test]
    async fn enter_opens_call_form_in_list_mode() {
        let mut app = app();
        let mut client = client();
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap());
        assert!(app.form.is_some());
    }

    #[tokio::test]
    async fn up_moves_selection_in_list_mode_and_wraps() {
        let mut app = app();
        let mut client = client();
        // starting at index 0, Up wraps to the last tool
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Up)).await.unwrap());
        assert_eq!(app.selected, 1);
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Char('k'))).await.unwrap());
        assert_eq!(app.selected, 0);
    }

    #[tokio::test]
    async fn up_moves_param_cursor_in_form_mode() {
        let mut app = app();
        let mut client = client();
        app.enter_call_form_with_params(vec![
            crate::tui::ParamField { name: "a".to_string(), required: false, type_hint: "string".to_string() },
            crate::tui::ParamField { name: "b".to_string(), required: false, type_hint: "string".to_string() },
            crate::tui::ParamField { name: "c".to_string(), required: false, type_hint: "string".to_string() },
        ]);
        handle_key(&mut app, &mut client, key(KeyCode::Down)).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Down)).await.unwrap();
        assert_eq!(app.form.as_ref().unwrap().cursor, 2);
        handle_key(&mut app, &mut client, key(KeyCode::Up)).await.unwrap();
        assert_eq!(app.form.as_ref().unwrap().cursor, 1);
    }

    #[tokio::test]
    async fn c_opens_call_form_in_list_mode() {
        let mut app = app();
        let mut client = client();
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Char('c'))).await.unwrap());
        assert!(app.form.is_some());
    }

    #[tokio::test]
    async fn char_types_into_current_param_in_form_mode() {
        let mut app = app();
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Char('h'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Char('i'))).await.unwrap();
        let form = app.form.as_ref().unwrap();
        assert_eq!(form.values[0], "hi");
    }

    #[tokio::test]
    async fn backspace_deletes_last_char_in_form_mode() {
        let mut app = app();
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Char('x'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Backspace)).await.unwrap();
        let form = app.form.as_ref().unwrap();
        assert_eq!(form.values[0], "");
    }

    #[tokio::test]
    async fn esc_exits_call_form() {
        let mut app = app();
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Esc)).await.unwrap());
        assert!(app.form.is_none());
    }

    #[tokio::test]
    async fn q_types_q_in_form_mode_instead_of_quitting() {
        let mut app = app();
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Char('q'))).await.unwrap());
        let form = app.form.as_ref().unwrap();
        assert_eq!(form.values[0], "q");
    }

    #[tokio::test]
    async fn enter_in_form_mode_submits_and_stores_result() {
        let mut app = app();
        let mut client = client();
        // open form with Enter from list mode
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        assert!(app.form.is_some());
        handle_key(&mut app, &mut client, key(KeyCode::Char('h'))).await.unwrap();
        // submit: the client points at a dead port, so the call fails and
        // the error is surfaced as a result instead of panicking.
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap());
        let result = app.result.as_ref().expect("expected a result to be stored");
        assert!(result.is_error);
    }

    #[tokio::test]
    async fn down_moves_param_cursor_in_form_mode() {
        let mut app = app();
        let mut client = client();
        app.enter_call_form_with_params(vec![
            crate::tui::ParamField { name: "a".to_string(), required: false, type_hint: "string".to_string() },
            crate::tui::ParamField { name: "b".to_string(), required: false, type_hint: "string".to_string() },
        ]);
        handle_key(&mut app, &mut client, key(KeyCode::Down)).await.unwrap();
        assert_eq!(app.form.as_ref().unwrap().cursor, 1);
    }
}
