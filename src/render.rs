//! ratatui rendering (pure; content comes from `App`).

use crate::json_view::highlight_lines;
use crate::tui::{App, Focus, ParamField};
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};
use ratatui::Frame;

pub fn result_pane_height(frame_height: u16) -> u16 {
    let target = frame_height / 3;
    target.clamp(7, 14)
}

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(result_pane_height(area.height)),
            Constraint::Length(1),
        ])
        .split(area);

    render_header(frame, chunks[0], app);
    render_body(frame, chunks[1], app);
    render_result(frame, chunks[2], app);
    render_footer(frame, chunks[3], app);
    render_modals(frame, app);
}

fn render_header(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let mut spans = vec![Span::styled("mcp-explorer", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))];
    match &app.server_info {
        Some(info) => {
            spans.push(Span::raw(format!("  ·  {}", info.server_name)));
            spans.push(Span::styled(format!("  v{}", info.server_version), Style::default().fg(Color::DarkGray)));
        }
        None => {}
    }
    spans.push(Span::raw(format!("  ·  {} tool(s)", app.tools.len())));
    let header = Paragraph::new(Line::from(spans));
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

fn render_result(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let block = Block::default().title(result_title(app)).borders(Borders::ALL);
    let content_rows = area.height.saturating_sub(2) as usize;
    let fields = app.result_fields();
    let lines: Vec<Line> = if fields.is_empty() {
        match &app.result {
            Some(outcome) => vec![Line::from(Span::styled(
                outcome.text.clone(),
                Style::default().fg(Color::DarkGray),
            ))],
            None => vec![Line::from(Span::styled(
                "No result yet — call a tool (Enter/c)",
                Style::default().fg(Color::DarkGray),
            ))],
        }
    } else {
        fields
            .iter()
            .enumerate()
            .map(|(index, node)| result_node_line(node, index == app.field_selected, app.focus == Focus::Result))
            .collect()
    };
    let max_scroll = fields.len().saturating_sub(content_rows);
    let scroll = app.result_scroll.min(max_scroll);
    let pane = Paragraph::new(lines)
        .block(block)
        .scroll((scroll as u16, 0));
    frame.render_widget(pane, area);
}

fn result_title(app: &App) -> String {
    match &app.result {
        Some(outcome) => {
            let timestamp = crate::tui::utc_timestamp_string(outcome.timestamp);
            if outcome.is_error {
                format!(" Result (error) · {timestamp} ")
            } else {
                format!(" Result · {timestamp} ")
            }
        }
        None => " Result ".to_string(),
    }
}

fn result_node_line<'a>(node: &'a crate::tui::TreeNode, selected: bool, focused: bool) -> Line<'a> {
    let marker = if selected { "> " } else { "  " };
    let indent = "  ".repeat(node.depth);
    let marker_style = if selected && focused {
        Style::default().fg(Color::Black).bg(Color::Yellow)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let mut spans: Vec<Span> = vec![Span::styled(marker, marker_style), Span::styled(indent, marker_style)];
    for hline in highlight_lines(&node.display) {
        for mut span in hline.spans {
            if selected && focused {
                span.style.bg = Some(Color::Yellow);
            }
            spans.push(span);
        }
    }
    Line::from(spans)
}

fn render_tools(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let items: Vec<ListItem> = app
        .tools
        .iter()
        .map(|tool| ListItem::new(tool.name.as_str()))
        .collect();
    let highlight_style = if app.focus == Focus::Tools {
        Style::default().fg(Color::Black).bg(Color::Yellow)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let list = List::new(items)
        .block(Block::default().title(" Methods ").borders(Borders::ALL))
        .highlight_symbol("> ")
        .highlight_style(highlight_style);
    let mut state = ratatui::widgets::ListState::default()
        .with_selected(Some(app.selected))
        .with_offset(app.methods_scroll);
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
                    let form_focused = app.focus == Focus::Form;
                    let style = if index == form.cursor && form_focused {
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
    let (text, style) = if let Some(status) = &app.status {
        (status.clone(), Style::default().fg(Color::Yellow))
    } else if app.prompt_name.is_some() {
        ("type to edit · enter: confirm · esc: cancel".to_string(), Style::default().fg(Color::DarkGray))
    } else if app.picker_open {
        ("↑/↓: pick · enter: use · esc: cancel".to_string(), Style::default().fg(Color::DarkGray))
    } else if app.focus == Focus::Form {
        ("↑/↓ params · enter submit · esc back · ctrl+a accumulate · ctrl+f fill · ctrl+c quit".to_string(), Style::default().fg(Color::DarkGray))
    } else if app.focus == Focus::Result {
        ("↑/↓ fields · PgUp/PgDn scroll · a accumulate · esc back · ? help · q quit".to_string(), Style::default().fg(Color::DarkGray))
    } else {
        ("↑/↓ navigate · PgUp/PgDn scroll · a accumulate · enter call · ? help · q quit".to_string(), Style::default().fg(Color::DarkGray))
    };
    let footer = Paragraph::new(Line::from(Span::styled(text, style)));
    frame.render_widget(footer, area);
}

fn render_help_modal(frame: &mut Frame, _app: &App) {
    let lines: Vec<Line> = vec![
        Line::from(Span::styled("Shortcut", Style::default().fg(Color::DarkGray))),
        Line::from(vec![Span::styled("↑/↓ or j/k", Style::default().fg(Color::Cyan)), Span::styled("   navigate methods", Style::default().fg(Color::White))]),
        Line::from(vec![Span::styled("Home/End", Style::default().fg(Color::Cyan)), Span::styled("    first / last tool", Style::default().fg(Color::White))]),
        Line::from(vec![Span::styled("Enter or c", Style::default().fg(Color::Cyan)), Span::styled("  open call form", Style::default().fg(Color::White))]),
        Line::from(vec![Span::styled("a", Style::default().fg(Color::Cyan)), Span::styled("           accumulate selected field", Style::default().fg(Color::White))]),
        Line::from(vec![Span::styled("Ctrl+F", Style::default().fg(Color::Cyan)), Span::styled("     fill current param from accumulator", Style::default().fg(Color::White))]),
        Line::from(vec![Span::styled("PgUp/PgDn", Style::default().fg(Color::Cyan)), Span::styled("  scroll Result pane", Style::default().fg(Color::White))]),
        Line::from(vec![Span::styled("?", Style::default().fg(Color::Cyan)), Span::styled("           toggle this help", Style::default().fg(Color::White))]),
        Line::from(vec![Span::styled("Esc", Style::default().fg(Color::Cyan)), Span::styled("        back / close", Style::default().fg(Color::White))]),
        Line::from(vec![Span::styled("q", Style::default().fg(Color::Cyan)), Span::styled("           quit", Style::default().fg(Color::White))]),
    ];
    render_modal(frame, " Help ", 60, lines.len() as u16 + 2, lines);
}

fn render_modals(frame: &mut Frame, app: &App) {
    if app.help_open {
        render_help_modal(frame, app);
    }
    if let Some(name) = &app.prompt_name {
        render_modal(frame, " Accumulate ", 72, 3, vec![Line::from(vec![
            Span::styled("name: ", Style::default().fg(Color::DarkGray)),
            Span::styled(format!("\"{name}_\""), Style::default().fg(Color::Cyan)),
        ])]);
    }
    if app.picker_open {
        let height = (app.accumulators.len() + 3).min(12) as u16;
        let mut body: Vec<Line> = vec![];
        for (index, accumulator) in app.accumulators.iter().enumerate() {
            let marker = if index == app.picker_cursor { "> " } else { "  " };
            let style = if index == app.picker_cursor {
                Style::default().fg(Color::Black).bg(Color::Yellow)
            } else {
                Style::default().fg(Color::White)
            };
            body.push(Line::from(vec![Span::styled(
                format!("{marker}{:<16} {}", accumulator.name, preview_value(&accumulator.value)),
                style,
            )]));
        }
        render_modal(frame, " Accumulators ", 72, height, body);
    }
}

fn render_modal(frame: &mut Frame, title: &str, width_pct: u16, height: u16, body: Vec<Line>) {
    let area = frame.area();
    let width = ((area.width as u32 * width_pct as u32 / 100) as u16).max(20);
    let height = height.min(area.height.saturating_sub(1));
    let x = (area.width.saturating_sub(width)) / 2;
    let y = (area.height.saturating_sub(height)) / 2;
    let rect = ratatui::layout::Rect::new(x, y, width, height);
    let modal = Paragraph::new(body)
        .block(Block::default().title(title).borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)).style(Style::default().bg(Color::Black)))
        .wrap(ratatui::widgets::Wrap { trim: false });
    frame.render_widget(modal, rect);
}

fn preview_value(value: &str) -> String {
    let single_line = value.replace('\n', " ");
    if single_line.chars().count() > 40 {
        let truncated: String = single_line.chars().take(37).collect();
        format!("{truncated}...")
    } else {
        single_line
    }
}

#[cfg(test)]
mod tests {
    trait TerminalExt {
        fn into_terminal(self) -> Terminal<TestBackend>;
    }

    impl TerminalExt for TestBackend {
        fn into_terminal(self) -> Terminal<TestBackend> {
            Terminal::new(self).unwrap()
        }
    }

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
        assert!(screen.contains("enter submit"), "screen:\n{screen}");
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
            for x in 30..100u16 {
                if buffer[(x, y)].symbol() == ">" {
                    assert_eq!(buffer[(x, y)].bg, Color::Yellow);
                    found = true;
                }
            }
        }
        assert!(found, "cursor marker not found");
    }

    #[test]
    fn render_scrolls_result_block() {
        let mut lines = vec!["{".to_string()];
        for i in 0..30 {
            let comma = if i == 29 { "" } else { "," };
            lines.push(format!("  \"k{:02}\": {}{}", i, i, comma));
        }
        lines.push("}".to_string());
        let result_text = lines.join("\n");

        let mut app = App::new(vec![tool("t", None, json!({"type": "object", "properties": {}}))]);
        app.set_result(false, result_text);

        let screen_top = render_to_string(&app, 60, 20);
        assert!(screen_top.contains("k00"), "screen:\n{screen_top}");

        app.result_scroll = 10;
        let screen_scrolled = render_to_string(&app, 60, 20);
        assert!(!screen_scrolled.contains("k00"), "k00 should be scrolled off:\n{screen_scrolled}");
        assert!(screen_scrolled.contains("k10") || screen_scrolled.contains("k11"), "screen:\n{screen_scrolled}");
    }

    #[test]
    fn render_scroll_clamps_to_content() {
        let mut app = App::new(vec![tool("t", None, json!({"type": "object", "properties": {}}))]);
        app.set_result(false, "short".to_string());
        app.result_scroll = 100;
        // must not panic, and content should be clamped to the last line
        let screen = render_to_string(&app, 60, 20);
        assert!(screen.contains("short"), "screen:\n{screen}");
    }

    #[test]
    fn render_shows_status_line_in_footer() {
        let mut app = App::new(vec![]);
        app.status = Some("no result to accumulate".to_string());
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("no result to accumulate"), "screen:\n{screen}");
    }

    #[test]
    fn render_shows_prompt_modal_with_typed_name() {
        let mut app = App::new(vec![]);
        app.prompt_name = Some("my-acc".to_string());
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("Accumulate"), "screen:\n{screen}");
        assert!(screen.contains("my-acc"), "screen:\n{screen}");
    }

    #[test]
    fn render_shows_picker_modal_with_accumulators() {
        let mut app = App::new(vec![]);
        app.accumulators = vec![
            crate::tui::Accumulator { name: "first".to_string(), value: "v1".to_string() },
            crate::tui::Accumulator { name: "second".to_string(), value: "v2".to_string() },
        ];
        app.picker_open = true;
        app.picker_cursor = 1;
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("Accumulators"), "screen:\n{screen}");
        assert!(screen.contains("first"), "screen:\n{screen}");
        assert!(screen.contains("second"), "screen:\n{screen}");
        let second_row = screen.lines().find(|l| l.contains("second")).expect("second row");
        assert!(second_row.contains(">"), "cursor must be on second row: {second_row}");
    }

    #[test]
    fn picker_modal_non_selected_rows_are_readable() {
        let mut app = App::new(vec![]);
        app.accumulators = vec![
            crate::tui::Accumulator { name: "first".to_string(), value: "v1".to_string() },
            crate::tui::Accumulator { name: "second".to_string(), value: "v2".to_string() },
        ];
        app.picker_open = true;
        app.picker_cursor = 0;
        let mut terminal = TestBackend::new(100, 30).into_terminal();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let mut found = false;
        for y in 0..30u16 {
            for x in 0..100u16 {
                if buffer[(x, y)].symbol() == "s" && ["s"].contains(&buffer[(x, y)].symbol()) {
                    let mut row = String::new();
                    for x2 in 0..100u16 { row.push_str(buffer[(x2, y)].symbol()); }
                    if row.contains("second") {
                        found = true;
                        let sx = row.find("second").unwrap() as u16;
                        let cell = &buffer[(sx, y)];
                        assert_eq!(cell.fg, Color::White, "non-selected row must use readable fg: {:?}", cell);
                    }
                }
            }
        }
        assert!(found, "second accumulator row not rendered");
    }

    #[test]
    fn render_shows_preview_truncated_for_long_values() {
        let mut app = App::new(vec![]);
        let long = "x".repeat(80);
        app.accumulators = vec![crate::tui::Accumulator { name: "big".to_string(), value: long }];
        app.picker_open = true;
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("big"), "screen:\n{screen}");
        assert!(screen.contains("..."), "screen:\n{screen}");
        assert!(!screen.contains(&"x".repeat(40)), "long value must be truncated");
    }

    #[test]
    fn render_result_tree_marks_selected_node() {
        let mut app = App::new(vec![]);
        app.set_result(false, r#"{"a":1,"b":{"c":2}}"#.to_string());
        let c_idx = app.result_fields().iter().position(|n| n.key_display == "\"c\"").unwrap();
        app.field_selected = c_idx;
        let screen = render_to_string(&app, 100, 30);
        let selected_row = screen.lines().find(|l| l.contains(">") && l.contains("\"c\": 2")).expect("selected node row");
        assert!(selected_row.contains(">"), "selected row must be highlighted: {selected_row}");
        assert!(selected_row.contains("\"c\""), "selected row shows the node: {selected_row}");
    }

    #[test]
    fn render_result_nested_indent_and_keys() {
        let mut app = App::new(vec![]);
        app.set_result(false, r#"{"name":"bob","coords":{"lat":1.0}}"#.to_string());
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("\"name\""), "screen:\n{screen}");
        let lat_row = screen.lines().find(|l| l.contains("\"lat\"")).expect("lat row");
        assert!(!lat_row.contains("> "), "non-selected row has no marker: {lat_row}");
    }

    #[test]
    fn tools_list_not_highlighted_when_not_tools_focus() {
        let mut app = App::new(vec![tool("get_weather", None, json!({"type": "object"}))]);
        app.enter_call_form();
        let mut terminal = TestBackend::new(100, 30).into_terminal();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let mut found = false;
        for y in 0..30u16 {
            for x in 0..30u16 {
                if buffer[(x, y)].symbol() == ">" {
                    assert_ne!(buffer[(x, y)].bg, Color::Yellow, "tool list must not be highlighted in form focus");
                    found = true;
                }
            }
        }
        assert!(found, "tool list marker not found");
    }

    #[test]
    fn form_cursor_not_highlighted_when_focus_left_form() {
        let mut app = App::new(vec![tool(
            "get_weather",
            None,
            json!({"type": "object", "properties": { "city": {"type": "string"} }, "required": ["city"]}),
        )]);
        app.enter_call_form();
        app.set_result(false, "{\"city\":\"Paris\"}".to_string());
        assert_eq!(app.focus, Focus::Result);
        let mut terminal = TestBackend::new(100, 30).into_terminal();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        for y in 0..30u16 {
            for x in 30..100u16 {
                if buffer[(x, y)].symbol() == ">" && buffer[(x, y)].bg == Color::Yellow {
                    panic!("form cursor must not be highlighted in result focus");
                }
            }
        }
    }

    #[test]
    fn result_node_not_highlighted_when_focus_left_result() {
        let mut app = App::new(vec![]);
        app.set_result(false, "{\"name\":\"bob\"}".to_string());
        app.focus = Focus::Tools;
        let mut terminal = TestBackend::new(100, 30).into_terminal();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        for y in 0..30u16 {
            for x in 0..100u16 {
                if buffer[(x, y)].symbol() == ">" && buffer[(x, y)].bg == Color::Yellow {
                    panic!("result node must not be highlighted in tools focus");
                }
            }
        }
    }

    #[test]
    fn result_title_shows_utc_timestamp() {
        let mut app = App::new(vec![]);
        let ts = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(12 * 3600 + 34 * 60 + 56);
        app.set_result_at(false, "ok".to_string(), ts);
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("Result · 12:34:56"), "screen:\n{screen}");
    }

    #[test]
    fn render_header_shows_server_info_and_tool_count() {
        let mut app = App::new(vec![tool("t", None, json!({"type": "object"}))]);
        app.server_info = Some(crate::mcp::ServerInfo {
            protocol_version: "2025-06-18".to_string(),
            server_name: "movahedi-ca-privacy".to_string(),
            server_version: "1.0.0".to_string(),
        });
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("movahedi-ca-privacy"), "screen:\n{screen}");
        assert!(screen.contains("v1.0.0"), "screen:\n{screen}");
        assert!(screen.contains("1 tool(s)"), "screen:\n{screen}");
        assert!(!screen.contains("0 tool(s)"), "screen:\n{screen}");
    }

    #[test]
    fn render_shows_help_modal() {
        let mut app = App::new(vec![]);
        app.help_open = true;
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("Help"), "screen:\n{screen}");
        assert!(screen.contains("navigate methods"), "screen:\n{screen}");
        assert!(screen.contains("accumulate selected field"), "screen:\n{screen}");
        assert!(screen.contains("fill current param"), "screen:\n{screen}");
    }

    #[test]
    fn render_shows_error_result_with_error_title() {
        let mut app = App::new(vec![]);
        let mut ts = std::time::SystemTime::UNIX_EPOCH;
        ts += std::time::Duration::from_secs(7 * 3600 + 3 * 60 + 42);
        app.set_result_at(true, "boom".to_string(), ts);
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("Result (error)"), "screen:\n{screen}");
        assert!(screen.contains("07:03:42"), "screen:\n{screen}");
        assert!(screen.contains("boom"), "screen:\n{screen}");
    }

    #[test]
    fn render_with_no_tools_shows_empty_message() {
        let app = App::new(vec![]);
        let screen = render_to_string(&app, 100, 30);
        assert!(screen.contains("No tools available"), "screen:\n{screen}");
        assert!(screen.contains("0 tool(s)"), "screen:\n{screen}");
    }
}
