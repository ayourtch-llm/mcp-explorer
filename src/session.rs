//! Interactive TUI session (terminal setup, event loop).

use crate::mcp::{McpClient, ToolInfo};
use crate::render::render;
use crate::tui::{App, Focus, PendingCall};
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

pub async fn run_session(client: &mut McpClient, tools: Vec<ToolInfo>, server_info: Option<crate::mcp::ServerInfo>) -> Result<()> {
    let _guard = TerminalGuard::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout()))?;
    let mut app = App::new(tools);
    app.server_info = server_info;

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

        if app.pending_call.is_some() {
            tokio::select! {
                _ = await_pending_call(app) => {
                    needs_draw = true;
                }
                _ = tokio::time::sleep(Duration::from_millis(50)) => {
                    if event::poll(Duration::from_millis(0))? {
                        match event::read()? {
                            Event::Key(key) => {
                                if handle_key(app, client, key).await? {
                                    return Ok(());
                                }
                                needs_draw = true;
                            }
                            _ => {}
                        }
                    }
                }
            }
            continue;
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

    if key.code == KeyCode::Tab && app.prompt_name.is_none() && !app.picker_open && !app.help_open {
        app.focus = match app.focus {
            Focus::Tools => Focus::Result,
            Focus::Result => Focus::Tools,
            Focus::Form => Focus::Result,
        };
        return Ok(false);
    }

    if app.prompt_name.is_some() {
        handle_prompt_key(app, key);
        return Ok(false);
    }
    if app.picker_open {
        handle_picker_key(app, key);
        return Ok(false);
    }
    if app.help_open {
        match key.code {
            KeyCode::Char('?') | KeyCode::Esc | KeyCode::Char('q') => {
                app.help_open = false;
            }
            _ => {}
        }
        return Ok(false);
    }
    if app.form.is_some() && app.focus == Focus::Form {
        handle_form_key(app, client, key).await
    } else if app.focus == Focus::Result {
        handle_result_key(app, key)
    } else {
        handle_list_key(app, key)
    }
}

fn handle_result_key(app: &mut App, key: KeyEvent) -> Result<bool> {
    if key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char('a') | KeyCode::Char('A'))
    {
        app.open_accumulate_prompt();
        return Ok(false);
    }
    match key.code {
        KeyCode::Char('q') => return Ok(true),
        KeyCode::Esc | KeyCode::Enter => {
            app.exit_call_form();
            app.focus = Focus::Tools;
        }
        KeyCode::Char('a') => app.open_accumulate_prompt(),
        KeyCode::Down | KeyCode::Char('j') => app.move_field(1),
        KeyCode::Up | KeyCode::Char('k') => app.move_field(-1),
        KeyCode::PageUp => app.scroll_result(-1),
        KeyCode::PageDown => app.scroll_result(1),
        KeyCode::Char('?') => { app.help_open = true; }
        _ => {}
    }
    Ok(false)
}

fn handle_prompt_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => app.prompt_cancel(),
        KeyCode::Enter => app.prompt_confirm(),
        KeyCode::Backspace => app.prompt_backspace(),
        KeyCode::Char(c) => app.prompt_push_char(c),
        _ => {}
    }
}

fn handle_picker_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => app.close_picker(),
        KeyCode::Enter => {
            app.fill_current_param_from_picker();
        }
        KeyCode::Down | KeyCode::Char('j') => app.picker_move(1),
        KeyCode::Up | KeyCode::Char('k') => app.picker_move(-1),
        _ => {}
    }
}

fn handle_list_key(app: &mut App, key: KeyEvent) -> Result<bool> {
    if key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char('a') | KeyCode::Char('A'))
    {
        app.open_accumulate_prompt();
        return Ok(false);
    }
    match key.code {
        KeyCode::Char('q') | KeyCode::Esc => return Ok(true),
        KeyCode::Char('j') | KeyCode::Down => app.select_next(),
        KeyCode::Char('k') | KeyCode::Up => app.select_prev(),
        KeyCode::Enter | KeyCode::Char('c') => app.enter_call_form(),
        KeyCode::Char('a') => app.open_accumulate_prompt(),
        KeyCode::Home => app.jump_to_tool(0),
        KeyCode::End => app.jump_to_tool(usize::MAX),
        KeyCode::Char('?') => { app.help_open = true; }
        KeyCode::PageUp => app.scroll_result(-1),
        KeyCode::PageDown => app.scroll_result(1),
        _ => {}
    }
    Ok(false)
}

fn spawn_submit_task(app: &mut App, client: &mut McpClient) {
    if app.pending_call.is_some() {
        return;
    }
    let arguments = match app.build_arguments() {
        Ok(args) => args,
        Err(err) => {
            app.set_result(true, err.to_string());
            return;
        }
    };
    let Some(tool_name) = app.selected_tool().map(|tool| tool.name.clone()) else {
        return;
    };
    let status_text = format!("calling {} …", tool_name);
    let mut client_clone = client.clone();
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    tokio::spawn(async move {
        let result = client_clone.call_tool(&tool_name, arguments).await;
        let _ = tx.send(result).await;
    });
    app.status = Some(status_text);
    app.pending_call = Some(PendingCall { rx });
}

async fn await_pending_call(app: &mut App) {
    if let Some(pending) = app.pending_call.as_mut() {
        let received = pending.rx.recv().await;
        app.pending_call = None;
        match received {
            Some(Ok(result)) => app.set_result(result.is_error, result.text()),
            Some(Err(err)) => app.set_result(true, format!("{err}")),
            None => {}
        }
    }
}

async fn handle_form_key(app: &mut App, client: &mut McpClient, key: KeyEvent) -> Result<bool> {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        if matches!(key.code, KeyCode::Char('a') | KeyCode::Char('A')) {
            app.open_accumulate_prompt();
            return Ok(false);
        }
        if matches!(key.code, KeyCode::Char('f') | KeyCode::Char('F')) {
            app.open_picker();
            return Ok(false);
        }
    }
    if key.code == KeyCode::PageDown {
        app.scroll_result(1);
        return Ok(false);
    }
    if key.code == KeyCode::PageUp {
        app.scroll_result(-1);
        return Ok(false);
    }
    match key.code {
        KeyCode::Esc => app.exit_call_form(),
        KeyCode::Enter => spawn_submit_task(app, client),
        KeyCode::Down => app.move_param(1),
        KeyCode::Up => app.move_param(-1),
        KeyCode::Backspace => app.backspace(),
        KeyCode::Char(c) => app.push_char(c),
        _ => {}
    }
    Ok(false)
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
    async fn accumulate_prompt_opens_on_a_in_list_mode() {
        let mut app = app();
        app.set_result(false, "result-text".to_string());
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Char('a'))).await.unwrap();
        assert!(app.prompt_name.is_some());
    }

    #[tokio::test]
    async fn accumulate_without_result_shows_status() {
        let mut app = app();
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Char('a'))).await.unwrap();
        assert!(app.prompt_name.is_none());
        assert_eq!(app.status.as_deref(), Some("no result to accumulate"));
    }

    #[tokio::test]
    async fn ctrl_a_accumulates_in_form_mode() {
        let mut app = app();
        app.set_result(false, "result-text".to_string());
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        handle_key(&mut app, &mut client, ctrl_key('a')).await.unwrap();
        assert!(app.prompt_name.is_some());
    }

    #[tokio::test]
    async fn ctrl_a_and_a_both_open_accumulate_prompt() {
        let mut app = app();
        app.set_result(false, "result-text".to_string());
        let mut client = client();
        handle_key(&mut app, &mut client, ctrl_key('a')).await.unwrap();
        assert!(app.prompt_name.is_some());
    }

    #[tokio::test]
    async fn prompt_confirm_creates_accumulator() {
        let mut app = app();
        app.set_result(false, "result-text".to_string());
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Char('a'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Char('n'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Char('a'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        assert_eq!(app.accumulators.len(), 1);
        assert_eq!(app.accumulators[0].name, "na");
        assert_eq!(app.accumulators[0].value, "result-text");
    }

    #[tokio::test]
    async fn prompt_esc_cancels() {
        let mut app = app();
        app.set_result(false, "result-text".to_string());
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Char('a'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Esc)).await.unwrap();
        assert!(app.prompt_name.is_none());
        assert!(app.accumulators.is_empty());
    }

    #[tokio::test]
    async fn ctrl_f_opens_picker_in_form_mode() {
        let mut app = app();
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        // no accumulators yet: status + picker stays closed
        handle_key(&mut app, &mut client, ctrl_key('f')).await.unwrap();
        assert!(!app.picker_open);
        assert_eq!(app.status.as_deref(), Some("no accumulators to fill from"));
    }

    #[tokio::test]
    async fn picker_enter_fills_and_closes() {
        let mut app = app();
        app.set_result(false, "result-text".to_string());
        let mut client = client();
        // accumulate one slot
        handle_key(&mut app, &mut client, key(KeyCode::Char('a'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Char('s'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        assert_eq!(app.accumulators.len(), 1);
        // back to tools, then open the call form
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        handle_key(&mut app, &mut client, ctrl_key('f')).await.unwrap();
        assert!(app.picker_open);
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap());
        assert!(!app.picker_open);
        let form = app.form.as_ref().unwrap();
        assert_eq!(form.values[0], "result-text");
    }

    #[tokio::test]
    async fn picker_lists_accumulators_with_wrap() {
        let mut app = app();
        app.set_result(false, "result-text".to_string());
        let mut client = client();
        // accumulate two slots
        for name in ["first", "second"] {
            handle_key(&mut app, &mut client, key(KeyCode::Char('a'))).await.unwrap();
            for c in name.chars() {
                handle_key(&mut app, &mut client, key(KeyCode::Char(c))).await.unwrap();
            }
            handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        }
        // back to tools, then open the call form
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        handle_key(&mut app, &mut client, ctrl_key('f')).await.unwrap();
        assert_eq!(app.picker_current_index(), Some(0));
        handle_key(&mut app, &mut client, key(KeyCode::Down)).await.unwrap();
        assert_eq!(app.picker_current_index(), Some(1));
        handle_key(&mut app, &mut client, key(KeyCode::Down)).await.unwrap();
        assert_eq!(app.picker_current_index(), Some(0));
    }

    #[tokio::test]
    async fn esc_in_result_focus_closes_form_and_returns_to_tools() {
        let mut app = app();
        app.set_result(false, "{\"a\":1}".to_string());
        assert_eq!(app.focus, Focus::Result);
        app.enter_call_form();
        assert_eq!(app.focus, Focus::Form);
        // re-enter result focus like the submit path does
        app.set_result(false, "{\"a\":1}".to_string());
        assert_eq!(app.focus, Focus::Result);
        let mut client = client();
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Esc)).await.unwrap());
        assert!(app.form.is_none());
        assert_eq!(app.focus, Focus::Tools);
    }

    #[tokio::test]
    async fn question_mark_toggles_help_modal() {
        let mut app = app();
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Char('?'))).await.unwrap();
        assert!(app.help_open);
        handle_key(&mut app, &mut client, key(KeyCode::Char('?'))).await.unwrap();
        assert!(!app.help_open);
    }

    #[tokio::test]
    async fn help_modal_esc_closes_without_quitting() {
        let mut app = app();
        let mut client = client();
        app.help_open = true;
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Esc)).await.unwrap());
        assert!(!app.help_open);
    }

    #[tokio::test]
    async fn help_modal_q_closes_help_but_does_not_quit() {
        let mut app = app();
        let mut client = client();
        app.help_open = true;
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Char('q'))).await.unwrap());
        assert!(!app.help_open);
    }

    #[tokio::test]
    async fn tab_cycles_tools_to_result_and_back() {
        let mut app = app();
        let mut client = client();
        assert_eq!(app.focus, Focus::Tools);
        handle_key(&mut app, &mut client, key(KeyCode::Tab)).await.unwrap();
        assert_eq!(app.focus, Focus::Result);
        handle_key(&mut app, &mut client, key(KeyCode::Tab)).await.unwrap();
        assert_eq!(app.focus, Focus::Tools);
    }

    #[tokio::test]
    async fn tab_from_form_jumps_to_result() {
        let mut app = app();
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        assert_eq!(app.focus, Focus::Form);
        handle_key(&mut app, &mut client, key(KeyCode::Tab)).await.unwrap();
        assert_eq!(app.focus, Focus::Result);
        // form stays open
        assert!(app.form.is_some());
    }

    #[tokio::test]
    async fn tab_is_ignored_inside_prompt_modal() {
        let mut app = app();
        let mut client = client();
        app.set_result(false, "{\"a\":1}".to_string());
        handle_key(&mut app, &mut client, key(KeyCode::Char('a'))).await.unwrap();
        assert!(app.prompt_name.is_some());
        // Tab in a prompt types a character (default prompt handling) — not a focus switch
        handle_key(&mut app, &mut client, key(KeyCode::Tab)).await.unwrap();
        assert!(app.prompt_name.is_some());
    }

    #[tokio::test]
    async fn tab_is_ignored_inside_picker_modal() {
        let mut app = app();
        let mut client = client();
        app.set_result(false, "{\"a\":1}".to_string());
        handle_key(&mut app, &mut client, key(KeyCode::Char('a'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Char('s'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        app.open_picker();
        assert!(app.picker_open);
        handle_key(&mut app, &mut client, key(KeyCode::Tab)).await.unwrap();
        assert!(app.picker_open);
    }

    #[tokio::test]
    async fn question_mark_toggles_help_modal_in_result_focus() {
        let mut app = app();
        app.set_result(false, "{\"a\":1}".to_string());
        let mut client = client();
        assert!(!handle_key(&mut app, &mut client, key(KeyCode::Char('?'))).await.unwrap());
        assert!(app.help_open);
        handle_key(&mut app, &mut client, key(KeyCode::Esc)).await.unwrap();
        assert!(!app.help_open);
    }

    #[tokio::test]
    async fn esc_in_result_focus_without_form_returns_to_tools() {
        let mut app = app();
        app.set_result(false, "{\"a\":1}".to_string());
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Esc)).await.unwrap();
        assert_eq!(app.focus, Focus::Tools);
    }

    #[tokio::test]
    async fn page_down_scrolls_details_in_list_mode() {
        let mut app = app();
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::PageDown)).await.unwrap();
        assert_eq!(app.result_scroll, 1);
        handle_key(&mut app, &mut client, key(KeyCode::PageUp)).await.unwrap();
        assert_eq!(app.result_scroll, 0);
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
        assert!(app.pending_call.is_some(), "expected a pending call");
        assert!(app.status.as_deref().unwrap_or("").starts_with("calling echo"), "status: {:?}", app.status);
        await_pending_call(&mut app).await;
        assert!(app.pending_call.is_none());
        let result = app.result.as_ref().expect("expected a result to be stored");
        assert!(result.is_error);
    }

    #[tokio::test]
    async fn spawn_submit_task_is_single_flight() {
        let mut app = app();
        let mut client = client();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Char('h'))).await.unwrap();
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        // second Enter while the first call is in flight must not spawn another
        handle_key(&mut app, &mut client, key(KeyCode::Enter)).await.unwrap();
        await_pending_call(&mut app).await;
        assert!(app.pending_call.is_none());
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
