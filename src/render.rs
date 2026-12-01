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

fn render_footer(frame: &mut Frame, area: ratatui::layout::Rect, _app: &App) {
    let help = Line::from(vec![Span::styled(
        "↑/↓ or k/j: navigate   q: quit",
        Style::default().fg(Color::DarkGray),
    )]);
    let footer = Paragraph::new(help);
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
        terminal.draw(|frame| render(frame, app)).unwrap();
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
    }

    #[test]
    fn render_with_no_tools_shows_empty_message() {
        let app = App::new(vec![]);
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("No tools available"), "screen:\n{screen}");
        assert!(screen.contains("0 tool(s)"), "screen:\n{screen}");
    }
}
