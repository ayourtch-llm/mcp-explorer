//! ratatui rendering (pure; content comes from `App`).

use crate::tui::{App, ParamField};
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};
use ratatui::Frame;

pub fn render(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(frame.area());

    render_header(frame, chunks[0], app);
    render_body(frame, chunks[1], app);
    render_footer(frame, chunks[2], app);
}

fn render_header(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let title = Line::from(vec![
        Span::styled("mcp-explorer", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        Span::raw(format!("  -  {} tool(s)", app.tools.len())),
    ]);
    let header = Paragraph::new(title).block(Block::default().borders(Borders::ALL));
    frame.render_widget(header, area);
}

fn render_body(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(area);

    render_tools(frame, columns[0], app);
    render_details(frame, columns[1], app);
}

fn render_tools(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let items: Vec<ListItem> = app
        .tools
        .iter()
        .map(|tool| ListItem::new(tool.name.as_str()))
        .collect();
    let list = List::new(items)
        .block(Block::default().title(" Methods ").borders(Borders::ALL))
        .highlight_symbol("> ")
        .highlight_style(Style::default().fg(Color::Black).bg(Color::Yellow));
    let mut state = ratatui::widgets::ListState::default().with_selected(Some(app.selected));
    frame.render_stateful_widget(list, area, &mut state);
}

fn render_details(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let mut lines: Vec<Line> = Vec::new();
    match app.selected_tool() {
        Some(tool) => {
            lines.push(Line::from(vec![
                Span::styled(tool.name.clone(), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            ]));
            if let Some(description) = &tool.description {
                lines.push(Line::from(Span::raw(description.clone())));
            }
            lines.push(Line::from(""));
            if let Some(form) = &app.form {
                lines.push(Line::from(Span::styled("Call", Style::default().add_modifier(Modifier::BOLD))));
                for (index, (param, value)) in form.params.iter().zip(form.values.iter()).enumerate() {
                    let marker = if index == form.cursor { "> " } else { "  " };
                    let style = if index == form.cursor {
                        Style::default().fg(Color::Black).bg(Color::Yellow)
                    } else {
                        Style::default()
                    };
                    lines.push(Line::from(vec![
                        Span::styled(
                            format!(
                                "{} {} {:<20} {:<22} {}",
                                marker,
                                param_marker(param),
                                param.name,
                                param_meta(param),
                                format!("\"{}\"", value)
                            ),
                            style,
                        ),
                    ]));
                }
                if form.params.is_empty() {
                    lines.push(Line::from("  (no parameters)"));
                }
            } else {
                lines.push(Line::from(Span::styled("Parameters", Style::default().add_modifier(Modifier::BOLD))));
                let params = app.params_for(tool);
                if params.is_empty() {
                    lines.push(Line::from("  (none)"));
                }
                for param in &params {
                    lines.push(Line::from(format!(
                        "  {} {:<16} {}",
                        param_marker(param),
                        param.name,
                        param_meta(param)
                    )));
                }
            }
            if let Some(outcome) = &app.result {
                lines.push(Line::from(""));
                let label = if outcome.is_error { "Result (error)" } else { "Result" };
                let style = if outcome.is_error {
                    Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
                };
                lines.push(Line::from(Span::styled(label, style)));
                for text_line in outcome.text.lines() {
                    lines.push(Line::from(Span::raw(text_line.to_string())));
                }
            }
        }
        None => {
            lines.push(Line::from("No tools available."));
        }
    }
    let details = Paragraph::new(lines)
        .block(Block::default().title(" Details ").borders(Borders::ALL))
        .wrap(ratatui::widgets::Wrap { trim: false });
    frame.render_widget(details, area);
}

fn param_marker(param: &ParamField) -> &'static str {
    if param.required {
        "*"
    } else {
        " "
    }
}

fn param_meta(param: &ParamField) -> String {
    format!("{} ({})", param.type_hint, if param.required { "required" } else { "optional" })
}

fn render_footer(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let help = if app.form.is_some() {
        "↑/↓ params   enter: submit   esc: back   backspace: edit   ctrl+c: quit"
    } else {
        "↑/↓ or k/j: navigate   enter/c: call tool   q: quit"
    };
    let footer = Paragraph::new(Line::from(Span::styled(help, Style::default().fg(Color::DarkGray))));
    frame.render_widget(footer, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::App;
    use crate::mcp::ToolInfo;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use serde_json::json;

    fn tool(name: &str, description: Option<&str>, schema: serde_json::Value) -> ToolInfo {
        ToolInfo { name: name.to_string(), description: description.map(String::from), input_schema: schema }
    }

    fn render_to_string(app: &App, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let mut screen = String::new();
        for y in 0..height {
            for x in 0..width {
                screen.push_str(buffer[(x, y)].symbol());
            }
            screen.push('\n');
        }
        screen
    }

    #[test]
    fn render_shows_tool_names_and_details() {
        let app = App::new(vec![
            tool("get_weather", Some("Get current weather"), json!({
                "type": "object",
                "properties": { "city": {"type": "string"} },
                "required": ["city"]
            })),
            tool("add", None, json!({"type": "object", "properties": {}})),
        ]);
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("get_weather"), "screen:\n{screen}");
        assert!(screen.contains("add"), "screen:\n{screen}");
        assert!(screen.contains("Get current weather"), "screen:\n{screen}");
        assert!(screen.contains("city"), "screen:\n{screen}");
    }

    #[test]
    fn render_shows_required_and_optional_params() {
        let app = App::new(vec![tool(
            "get_weather",
            Some("Weather"),
            json!({
                "type": "object",
                "properties": {
                    "city": {"type": "string"},
                    "days": {"type": "number"}
                },
                "required": ["city"]
            }),
        )]);
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("required"), "screen:\n{screen}");
        assert!(screen.contains("optional"), "screen:\n{screen}");
        assert!(screen.contains("number"), "screen:\n{screen}");
        assert!(screen.contains("* city"), "required marker missing:\n{screen}");
        assert!(!screen.contains("xyzzy"), "no marker should leak:\n{screen}");
    }

    #[test]
    fn render_shows_call_form_with_cursor_and_values() {
        let mut app = App::new(vec![tool(
            "get_weather",
            Some("Weather"),
            json!({
                "type": "object",
                "properties": { "city": {"type": "string"} },
                "required": ["city"]
            }),
        )]);
        app.enter_call_form();
        app.push_char('P');
        app.push_char('a');
        app.push_char('r');
        app.push_char('i');
        app.push_char('s');
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("Call"), "screen:\n{screen}");
        assert!(screen.contains("Paris"), "screen:\n{screen}");
        assert!(screen.contains("enter: submit"), "screen:\n{screen}");
        // cursor marker on the active row
        let row = screen
            .lines()
            .find(|l| l.contains("Paris"))
            .expect("row with typed value");
        assert!(row.contains(">") && row.contains("* city"), "cursor marker missing: {row:?}");
    }

    #[test]
    fn render_shows_result() {
        let mut app = App::new(vec![tool("t", None, json!({"type": "object", "properties": {}}))]);
        app.set_result(false, "sunny, 22C".to_string());
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("Result"), "screen:\n{screen}");
        assert!(screen.contains("sunny, 22C"), "screen:\n{screen}");
    }

    #[test]
    fn render_cursor_row_is_highlighted() {
        let mut app = App::new(vec![tool(
            "get_weather",
            None,
            json!({
                "type": "object",
                "properties": { "city": {"type": "string"} },
                "required": ["city"]
            }),
        )]);
        app.enter_call_form();
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let mut found = false;
        for y in 0..30u16 {
            for x in 0..100u16 {
                if buffer[(x, y)].symbol() == ">" {
                    assert_eq!(buffer[(x, y)].bg, Color::Yellow);
                    found = true;
                }
            }
        }
        assert!(found, "cursor marker not found");
    }

    #[test]
    fn render_with_no_tools_shows_empty_message() {
        let app = App::new(vec![]);
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("No tools available"), "screen:\n{screen}");
        assert!(screen.contains("0 tool(s)"), "screen:\n{screen}");
    }
}
