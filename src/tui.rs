//! Pure TUI state: navigation, param extraction, argument building.
//! No terminal/IO here; rendering lives in `render.rs`.

use crate::mcp::ToolInfo;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultField {
    pub key: String,
    pub value: String,
    pub display: String,
}

fn inline_value(value: &Value) -> String {
    match value {
        Value::String(s) => format!("\"{}\"", s.escape_default()),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(inline_value).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map.iter().map(|(k, v)| format!("\"{}\": {}", k, inline_value(v))).collect();
            format!("{{{}}}", parts.join(", "))
        }
        other => other.to_string(),
    }
}

pub fn fields_for_result(text: &str) -> Vec<ResultField> {
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        match value {
            Value::Object(map) => {
                return map
                    .iter()
                    .map(|(key, val)| ResultField {
                        key: key.clone(),
                        value: field_value(val),
                        display: format!("\"{}\": {}", key, inline_value(val)),
                    })
                    .collect();
            }
            Value::Array(items) => {
                return items
                    .iter()
                    .enumerate()
                    .map(|(index, val)| ResultField {
                        key: format!("[{index}]"),
                        value: field_value(val),
                        display: format!("[{index}]: {}", inline_value(val)),
                    })
                    .collect();
            }
            other => {
                let value = field_value(&other);
                return vec![ResultField { key: String::new(), value: value.clone(), display: value }];
            }
        }
    }
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| ResultField { key: String::new(), value: line.to_string(), display: line.to_string() })
        .collect()
}

fn field_value(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Tools,
    Form,
    Result,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamField {
    pub name: String,
    pub required: bool,
    pub type_hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ArgumentError(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallForm {
    pub params: Vec<ParamField>,
    pub values: Vec<String>,
    pub cursor: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallOutcome {
    pub is_error: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accumulator {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub tools: Vec<ToolInfo>,
    pub selected: usize,
    pub form: Option<CallForm>,
    pub result: Option<CallOutcome>,
    pub focus: Focus,
    pub field_selected: usize,
    pub result_scroll: usize,
    pub accumulators: Vec<Accumulator>,
    pub prompt_name: Option<String>,
    pub picker_open: bool,
    pub picker_cursor: usize,
    pub status: Option<String>,
}

impl App {
    pub fn new(tools: Vec<ToolInfo>) -> Self {
        Self {
            tools,
            selected: 0,
            form: None,
            result: None,
            focus: Focus::Tools,
            field_selected: 0,
            result_scroll: 0,
            accumulators: Vec::new(),
            prompt_name: None,
            picker_open: false,
            picker_cursor: 0,
            status: None,
        }
    }

    pub fn selected_tool(&self) -> Option<&ToolInfo> {
        self.tools.get(self.selected)
    }

    pub fn select_next(&mut self) {
        if !self.tools.is_empty() {
            self.selected = (self.selected + 1) % self.tools.len();
            self.clear_result();
        }
    }

    pub fn select_prev(&mut self) {
        if !self.tools.is_empty() {
            self.selected = (self.selected + self.tools.len() - 1) % self.tools.len();
            self.clear_result();
        }
    }

    pub fn clear_result(&mut self) {
        self.result = None;
        self.focus = Focus::Tools;
        self.field_selected = 0;
        self.result_scroll = 0;
        self.status = None;
    }

    pub fn scroll_result(&mut self, delta: isize) {
        let new = self.result_scroll as isize + delta;
        self.result_scroll = new.max(0) as usize;
    }

    pub fn open_accumulate_prompt(&mut self) {
        if self.result.is_none() {
            self.status = Some("no result to accumulate".to_string());
            return;
        }
        self.picker_open = false;
        self.prompt_name = Some(String::new());
        self.status = None;
    }

    pub fn result_fields(&self) -> Vec<ResultField> {
        match &self.result {
            Some(outcome) => fields_for_result(&outcome.text),
            None => Vec::new(),
        }
    }

    pub fn selected_field_value(&self) -> Option<String> {
        let fields = self.result_fields();
        if fields.is_empty() {
            return None;
        }
        let index = self.field_selected.min(fields.len() - 1);
        fields.get(index).map(|field| field.value.clone())
    }

    pub fn selected_field_display(&self) -> Option<String> {
        let fields = self.result_fields();
        if fields.is_empty() {
            return None;
        }
        let index = self.field_selected.min(fields.len() - 1);
        fields.get(index).map(|field| field.display.clone())
    }

    pub fn move_field(&mut self, delta: isize) {
        let len = self.result_fields().len();
        if len == 0 {
            return;
        }
        let selected = self.field_selected.min(len - 1);
        let new_selected = (selected as isize + delta).rem_euclid(len as isize) as usize;
        self.field_selected = new_selected;
        const VISIBLE_ROWS: usize = 9;
        if new_selected < self.result_scroll {
            self.result_scroll = new_selected;
        } else if new_selected >= self.result_scroll + VISIBLE_ROWS {
            self.result_scroll = new_selected - VISIBLE_ROWS + 1;
        }
    }

    pub fn prompt_push_char(&mut self, ch: char) {
        if let Some(text) = &mut self.prompt_name {
            text.push(ch);
        }
    }

    pub fn prompt_backspace(&mut self) {
        if let Some(text) = &mut self.prompt_name {
            text.pop();
        }
    }

    pub fn prompt_cancel(&mut self) {
        self.prompt_name = None;
    }

    pub fn prompt_confirm(&mut self) {
        let Some(name) = self.prompt_name.clone() else {
            return;
        };
        let name = name.trim().to_string();
        if name.is_empty() {
            self.status = Some("accumulator name cannot be empty".to_string());
            return;
        }
        let value = self.selected_field_value().unwrap_or_default();
        if let Some(existing) = self.accumulators.iter_mut().find(|acc| acc.name == name) {
            existing.value = value;
        } else {
            self.accumulators.push(Accumulator { name: name.clone(), value });
        }
        self.prompt_name = None;
        self.status = Some(format!("accumulated as '{name}'"));
    }

    pub fn open_picker(&mut self) {
        if self.accumulators.is_empty() {
            self.status = Some("no accumulators to fill from".to_string());
            return;
        }
        self.prompt_name = None;
        self.picker_open = true;
        self.picker_cursor = 0;
        self.status = None;
    }

    pub fn close_picker(&mut self) {
        self.picker_open = false;
    }

    pub fn picker_move(&mut self, delta: isize) {
        if self.picker_open && !self.accumulators.is_empty() {
            let len = self.accumulators.len() as isize;
            self.picker_cursor = (self.picker_cursor as isize + delta).rem_euclid(len) as usize;
        }
    }

    pub fn picker_current_index(&self) -> Option<usize> {
        if self.picker_open && !self.accumulators.is_empty() {
            Some(self.picker_cursor.min(self.accumulators.len() - 1))
        } else {
            None
        }
    }

    pub fn fill_current_param_from_picker(&mut self) -> bool {
        let Some(index) = self.picker_current_index() else {
            return false;
        };
        let Some(form) = self.form.as_mut() else {
            return false;
        };
        let acc_value = self.accumulators[index].value.clone();
        let acc_name = self.accumulators[index].name.clone();
        if let Some(slot) = form.values.get_mut(form.cursor) {
            *slot = acc_value;
        }
        self.picker_open = false;
        self.status = Some(format!("filled with '{acc_name}'"));
        true
    }

    pub fn enter_call_form(&mut self) {
        if let Some(tool) = self.selected_tool() {
            let params = self.params_for(tool);
            let values = vec![String::new(); params.len()];
            self.form = Some(CallForm { params, values, cursor: 0 });
            self.focus = Focus::Form;
        }
    }

    #[cfg(test)]
    pub fn enter_call_form_with_params(&mut self, params: Vec<ParamField>) {
        let values = vec![String::new(); params.len()];
        self.form = Some(CallForm { params, values, cursor: 0 });
        self.focus = Focus::Form;
    }

    pub fn exit_call_form(&mut self) {
        self.form = None;
        self.focus = Focus::Tools;
    }

    pub fn move_param(&mut self, delta: isize) {
        if let Some(form) = &mut self.form {
            if form.params.is_empty() {
                return;
            }
            form.cursor = (form.cursor as isize + delta).rem_euclid(form.params.len() as isize) as usize;
        }
    }

    pub fn push_char(&mut self, ch: char) {
        if let Some(form) = &mut self.form {
            if let Some(value) = form.values.get_mut(form.cursor) {
                value.push(ch);
            }
        }
    }

    pub fn backspace(&mut self) {
        if let Some(form) = &mut self.form {
            if let Some(value) = form.values.get_mut(form.cursor) {
                value.pop();
            }
        }
    }

    pub fn build_arguments(&self) -> Result<Value, ArgumentError> {
        let Some(form) = &self.form else {
            return Err(ArgumentError("no call form active".to_string()));
        };
        let mut args = serde_json::Map::new();
        for (index, param) in form.params.iter().enumerate() {
            let raw = form.values.get(index).map(|s| s.trim().to_string()).unwrap_or_default();
            if raw.is_empty() {
                if param.required {
                    return Err(ArgumentError(format!("missing required parameter: {}", param.name)));
                }
                continue;
            }
            let value = parse_value(param, &raw)?;
            args.insert(param.name.clone(), value);
        }
        Ok(Value::Object(args))
    }

    pub fn set_result(&mut self, is_error: bool, text: String) {
        self.result = Some(CallOutcome { is_error, text });
        self.focus = Focus::Result;
        self.field_selected = 0;
        self.result_scroll = 0;
    }

    pub fn params_for(&self, tool: &ToolInfo) -> Vec<ParamField> {
        let schema = &tool.input_schema;
        let Some(properties) = schema.get("properties").and_then(|p| p.as_object()) else {
            return Vec::new();
        };
        let required: Vec<&str> = schema
            .get("required")
            .and_then(|r| r.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        properties
            .iter()
            .map(|(name, spec)| ParamField {
                name: name.clone(),
                required: required.contains(&name.as_str()),
                type_hint: spec.get("type").and_then(|t| t.as_str()).unwrap_or("string").to_string(),
            })
            .collect()
    }
}

fn parse_value(param: &ParamField, raw: &str) -> Result<Value, ArgumentError> {
    match param.type_hint.as_str() {
        "integer" | "int" => raw.parse::<i64>().map(|n| Value::from(n)).map_err(|_| {
            ArgumentError(format!("{}: expected integer, got '{}'", param.name, raw))
        }),
        "number" => raw.parse::<f64>().map(|n| Value::from(n)).map_err(|_| {
            ArgumentError(format!("{}: expected number, got '{}'", param.name, raw))
        }),
        "boolean" | "bool" => match raw.to_ascii_lowercase().as_str() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err(ArgumentError(format!("{}: expected boolean, got '{}'", param.name, raw))),
        },
        "object" | "array" => serde_json::from_str::<Value>(raw).map_err(|_| {
            ArgumentError(format!("{}: expected JSON, got '{}'", param.name, raw))
        }),
        _ => Ok(Value::String(raw.to_string())),
    }
}

#[cfg(test)]
mod accumulator_tests {
    use super::*;
    use serde_json::json;

    fn app() -> App {
        let mut app = App::new(vec![ToolInfo {
            name: "t".to_string(),
            description: None,
            input_schema: json!({
                "type": "object",
                "properties": {
                    "a": {"type": "string"},
                    "b": {"type": "string"}
                }
            }),
        }]);
        app.set_result(false, "the-result".to_string());
        app
    }

    fn open() -> App {
        let mut app = app();
        app.enter_call_form();
        app
    }

    #[test]
    fn accumulate_prompt_requires_result() {
        let mut app = App::new(vec![]);
        app.open_accumulate_prompt();
        assert!(app.prompt_name.is_none());
        assert_eq!(app.status.as_deref(), Some("no result to accumulate"));
    }

    #[test]
    fn accumulate_flow_stores_named_value() {
        let mut app = app();
        app.open_accumulate_prompt();
        for c in "my-slot".chars() { app.prompt_push_char(c); }
        app.prompt_confirm();
        assert_eq!(app.accumulators.len(), 1);
        assert_eq!(app.accumulators[0].name, "my-slot");
        assert_eq!(app.accumulators[0].value, "the-result");
        assert_eq!(app.prompt_name, None);
        assert_eq!(app.status.as_deref(), Some("accumulated as 'my-slot'"));
    }

    #[test]
    fn accumulate_overwrites_same_named_slot_in_place() {
        let mut app = app();
        app.open_accumulate_prompt();
        for c in "slot".chars() { app.prompt_push_char(c); }
        app.prompt_confirm();
        app.set_result(false, "new-result".to_string());
        app.open_accumulate_prompt();
        for c in "slot".chars() { app.prompt_push_char(c); }
        app.prompt_confirm();
        assert_eq!(app.accumulators.len(), 1);
        assert_eq!(app.accumulators[0].value, "new-result");
    }

    #[test]
    fn accumulate_empty_name_is_rejected_and_stays_open() {
        let mut app = app();
        app.open_accumulate_prompt();
        app.prompt_confirm();
        assert_eq!(app.status.as_deref(), Some("accumulator name cannot be empty"));
        assert_eq!(app.prompt_name, Some(String::new()));
        assert!(app.accumulators.is_empty());
    }

    #[test]
    fn accumulate_with_backspace() {
        let mut app = app();
        app.open_accumulate_prompt();
        for c in "abx".chars() { app.prompt_push_char(c); }
        app.prompt_backspace();
        for c in "x".chars() { app.prompt_push_char(c); }
        app.prompt_confirm();
        assert_eq!(app.accumulators[0].name, "abx");
    }

    #[test]
    fn accumulate_prompt_cancel_discards() {
        let mut app = app();
        app.open_accumulate_prompt();
        for c in "x".chars() { app.prompt_push_char(c); }
        app.prompt_cancel();
        assert_eq!(app.prompt_name, None);
        assert!(app.accumulators.is_empty());
    }

    #[test]
    fn picker_requires_accumulators() {
        let mut app = open();
        app.open_picker();
        assert_eq!(app.status.as_deref(), Some("no accumulators to fill from"));
        assert!(!app.picker_open);
    }

    #[test]
    fn fill_from_picker_uses_current_param() {
        let mut app = open();
        app.open_accumulate_prompt();
        for c in "slot".chars() { app.prompt_push_char(c); }
        app.prompt_confirm();

        app.move_param(1);
        app.open_picker();
        assert!(app.picker_open);
        assert!(app.fill_current_param_from_picker());
        let form = app.form.as_ref().unwrap();
        assert_eq!(form.values[1], "the-result");
        assert_eq!(app.status.as_deref(), Some("filled with 'slot'"));
        assert!(!app.picker_open);
    }

    #[test]
    fn picker_moves_with_wrap_and_clamps() {
        let mut app = open();
        for name in ["a", "b"] {
            app.open_accumulate_prompt();
            for c in name.chars() { app.prompt_push_char(c); }
            app.prompt_confirm();
        }
        app.open_picker();
        assert_eq!(app.picker_current_index(), Some(0));
        app.picker_move(1);
        assert_eq!(app.picker_current_index(), Some(1));
        app.picker_move(1);
        assert_eq!(app.picker_current_index(), Some(0));
        app.picker_move(-1);
        assert_eq!(app.picker_current_index(), Some(1));
    }

    #[test]
    fn picker_move_does_nothing_without_open_picker() {
        let mut app = open();
        app.picker_move(1);
        assert_eq!(app.picker_cursor, 0);
    }

    #[test]
    fn fill_does_nothing_without_form() {
        let mut app = app(); // no form
        app.open_accumulate_prompt();
        for c in "slot".chars() { app.prompt_push_char(c); }
        app.prompt_confirm();
        app.open_picker();
        assert!(!app.fill_current_param_from_picker());
        assert!(app.picker_open);
    }

    #[test]
    fn picker_closes_on_esc() {
        let mut app = open();
        app.open_accumulate_prompt();
        for c in "slot".chars() { app.prompt_push_char(c); }
        app.prompt_confirm();
        app.open_picker();
        app.close_picker();
        assert!(!app.picker_open);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool(name: &str, schema: serde_json::Value) -> ToolInfo {
        ToolInfo { name: name.to_string(), description: None, input_schema: schema }
    }

    fn app_with(tools: Vec<ToolInfo>) -> App {
        App::new(tools)
    }

    #[test]
    fn new_app_selects_first_tool() {
        let app = app_with(vec![
            tool("a", json!({"type": "object"})),
            tool("b", json!({"type": "object"})),
        ]);
        assert_eq!(app.selected, 0);
        assert_eq!(app.selected_tool().unwrap().name, "a");
    }

    #[test]
    fn empty_app_has_no_selected_tool() {
        let app = app_with(vec![]);
        assert!(app.selected_tool().is_none());
    }

    #[test]
    fn select_next_moves_selection_and_wraps_around() {
        let mut app = app_with(vec![
            tool("a", json!({"type": "object"})),
            tool("b", json!({"type": "object"})),
        ]);
        app.select_next();
        assert_eq!(app.selected, 1);
        app.select_next();
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn scroll_result_moves_and_clamps_at_zero() {
        let mut app = app_with(vec![]);
        app.scroll_result(-5);
        assert_eq!(app.result_scroll, 0);
        app.scroll_result(3);
        assert_eq!(app.result_scroll, 3);
        app.scroll_result(1);
        assert_eq!(app.result_scroll, 4);
    }

    #[test]
    fn set_result_focuses_result_and_resets_field() {
        let mut app = app_with(vec![]);
        app.set_result(false, "{\"a\":1,\"b\":2}".to_string());
        assert_eq!(app.focus, Focus::Result);
        assert_eq!(app.field_selected, 0);
        assert_eq!(app.result_scroll, 0);
    }

    #[test]
    fn move_field_wraps_and_tracks_selection() {
        let mut app = app_with(vec![]);
        app.set_result(false, "{\"a\":1,\"b\":2,\"c\":3}".to_string());
        app.move_field(1);
        assert_eq!(app.field_selected, 1);
        app.move_field(1);
        assert_eq!(app.field_selected, 2);
        app.move_field(1);
        assert_eq!(app.field_selected, 0);
        app.move_field(-1);
        assert_eq!(app.field_selected, 2);
    }

    #[test]
    fn move_field_keeps_selection_visible_by_scrolling() {
        let mut app = app_with(vec![]);
        let mut fields = String::new();
        for i in 0..20 {
            fields.push_str(&format!("\"k{:02}\":{},", i, i));
        }
        fields.pop();
        app.set_result(false, format!("{{{}}}", fields));
        for _i in 0..12 {
            app.move_field(1);
        }
        assert_eq!(app.field_selected, 12);
        assert!(app.result_scroll > 0, "expected scroll to follow selection");
        assert!(app.result_scroll <= app.field_selected);
    }

    #[test]
    fn accumulate_copies_selected_field_value_not_whole_reply() {
        let mut app = app_with(vec![]);
        app.set_result(false, "{\"city\":\"Paris\",\"temp\":22}".to_string());
        app.move_field(1);
        app.open_accumulate_prompt();
        for c in "temp".chars() { app.prompt_push_char(c); }
        app.prompt_confirm();
        let accumulator = app.accumulators.iter().find(|a| a.name == "temp").unwrap();
        assert_eq!(accumulator.value, "22");
    }

    #[test]
    fn accumulate_copies_whole_scalar_result() {
        let mut app = app_with(vec![]);
        app.set_result(false, "just-text".to_string());
        app.open_accumulate_prompt();
        for c in "raw".chars() { app.prompt_push_char(c); }
        app.prompt_confirm();
        assert_eq!(app.accumulators[0].value, "just-text");
    }

    #[test]
    fn move_field_with_empty_fields_does_nothing() {
        let mut app = app_with(vec![]);
        app.move_field(1);
        assert_eq!(app.field_selected, 0);
    }

    #[test]
    fn selecting_tool_resets_result_and_scroll() {
        let mut app = app_with(vec![
            tool("a", json!({"type": "object"})),
            tool("b", json!({"type": "object"})),
        ]);
        app.set_result(false, "done".to_string());
        app.scroll_result(10);
        app.select_next();
        assert!(app.result.is_none());
        assert_eq!(app.result_scroll, 0);
        app.select_prev();
        assert!(app.result.is_none());
        assert_eq!(app.result_scroll, 0);
    }

    #[test]
    fn select_prev_wraps_to_last_with_three_tools() {
        let mut app = app_with(vec![
            tool("a", json!({"type": "object"})),
            tool("b", json!({"type": "object"})),
            tool("c", json!({"type": "object"})),
        ]);
        app.select_prev();
        assert_eq!(app.selected, 2);
        app.select_prev();
        assert_eq!(app.selected, 1);
        app.select_prev();
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn move_param_wraps_with_three_params() {
        let mut app = app_with(vec![]);
        app.enter_call_form_with_params(vec![
            ParamField { name: "a".to_string(), required: false, type_hint: "string".to_string() },
            ParamField { name: "b".to_string(), required: false, type_hint: "string".to_string() },
            ParamField { name: "c".to_string(), required: false, type_hint: "string".to_string() },
        ]);
        app.move_param(2);
        assert_eq!(app.form.as_ref().unwrap().cursor, 2);
        app.move_param(1);
        assert_eq!(app.form.as_ref().unwrap().cursor, 0);
        app.move_param(-1);
        assert_eq!(app.form.as_ref().unwrap().cursor, 2);
    }

    #[test]
    fn select_prev_moves_selection_and_wraps_around() {
        let mut app = app_with(vec![
            tool("a", json!({"type": "object"})),
            tool("b", json!({"type": "object"})),
        ]);
        app.select_prev();
        assert_eq!(app.selected, 1);
        app.select_prev();
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn params_for_extracts_names_types_and_required() {
        let app = app_with(vec![]);
        let t = tool(
            "get_weather",
            json!({
                "type": "object",
                "properties": {
                    "city": {"type": "string", "description": "city name"},
                    "days": {"type": "number"},
                    "units": {"type": "boolean"}
                },
                "required": ["city"]
            }),
        );
        let params = app.params_for(&t);
        assert_eq!(params.len(), 3);
        let city = params.iter().find(|p| p.name == "city").unwrap();
        assert!(city.required);
        assert_eq!(city.type_hint, "string");
        let days = params.iter().find(|p| p.name == "days").unwrap();
        assert!(!days.required);
        assert_eq!(days.type_hint, "number");
        let units = params.iter().find(|p| p.name == "units").unwrap();
        assert_eq!(units.type_hint, "boolean");
    }

    #[test]
    fn params_for_returns_empty_for_non_object_schema() {
        let app = app_with(vec![]);
        let t = tool("weird", json!({"type": "string"}));
        assert!(app.params_for(&t).is_empty());
    }

    #[test]
    fn params_for_defaults_type_hint_to_string() {
        let app = app_with(vec![]);
        let t = tool("t", json!({
            "type": "object",
            "properties": { "anything": {} }
        }));
        let params = app.params_for(&t);
        assert_eq!(params[0].type_hint, "string");
    }
}

#[cfg(test)]
mod argument_tests {
    use super::*;
    use serde_json::json;

    fn tool_id(name: &str) -> ToolInfo {
        ToolInfo { name: name.to_string(), description: None, input_schema: json!({}) }
    }

    fn app() -> App {
        let t = tool_id("get_weather");
        App::new(vec![t])
    }

    #[test]
    fn required_param_missing_aborts_with_error() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "city".to_string(), required: true, type_hint: "string".to_string() },
        ]);
        let err = app.build_arguments().unwrap_err();
        assert!(err.to_string().contains("city"), "error: {err}");
    }

    #[test]
    fn string_value_passes_through() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "city".to_string(), required: true, type_hint: "string".to_string() },
        ]);
        app.push_char('P');
        app.push_char('a');
        app.push_char('r');
        app.push_char('i');
        app.push_char('s');
        let args = app.build_arguments().unwrap();
        assert_eq!(args, json!({"city": "Paris"}));
    }

    #[test]
    fn integer_value_parsed() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "days".to_string(), required: false, type_hint: "integer".to_string() },
        ]);
        for c in "5".chars() { app.push_char(c); }
        let args = app.build_arguments().unwrap();
        assert_eq!(args, json!({"days": 5}));
    }

    #[test]
    fn number_value_parsed() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "temp".to_string(), required: false, type_hint: "number".to_string() },
        ]);
        for c in "21.5".chars() { app.push_char(c); }
        let args = app.build_arguments().unwrap();
        assert_eq!(args, json!({"temp": 21.5}));
    }

    #[test]
    fn boolean_value_parsed_true() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "flag".to_string(), required: false, type_hint: "boolean".to_string() },
        ]);
        for c in "true".chars() { app.push_char(c); }
        let args = app.build_arguments().unwrap();
        assert_eq!(args, json!({"flag": true}));
    }

    #[test]
    fn boolean_value_parsed_false() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "flag".to_string(), required: false, type_hint: "boolean".to_string() },
        ]);
        for c in "false".chars() { app.push_char(c); }
        let args = app.build_arguments().unwrap();
        assert_eq!(args, json!({"flag": false}));
    }

    #[test]
    fn boolean_value_invalid_is_error() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "flag".to_string(), required: false, type_hint: "boolean".to_string() },
        ]);
        for c in "maybe".chars() { app.push_char(c); }
        let err = app.build_arguments().unwrap_err();
        assert!(err.to_string().contains("boolean"), "error: {err}");
    }

    #[test]
    fn number_value_invalid_is_error() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "temp".to_string(), required: false, type_hint: "number".to_string() },
        ]);
        for c in "abc".chars() { app.push_char(c); }
        let err = app.build_arguments().unwrap_err();
        assert!(err.to_string().contains("number"), "error: {err}");
    }

    #[test]
    fn object_value_parsed_as_json() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "payload".to_string(), required: false, type_hint: "object".to_string() },
        ]);
        for c in "{\"a\": 1}".chars() { app.push_char(c); }
        let args = app.build_arguments().unwrap();
        assert_eq!(args, json!({"payload": {"a": 1}}));
    }

    #[test]
    fn object_value_invalid_json_is_error() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "payload".to_string(), required: false, type_hint: "object".to_string() },
        ]);
        for c in "{not json}".chars() { app.push_char(c); }
        let err = app.build_arguments().unwrap_err();
        assert!(err.to_string().contains("JSON"), "error: {err}");
    }

    #[test]
    fn empty_optional_param_is_dropped() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "city".to_string(), required: false, type_hint: "string".to_string() },
            ParamField { name: "days".to_string(), required: false, type_hint: "integer".to_string() },
        ]);
        // only fill second param
        app.move_param(1);
        for c in "7".chars() { app.push_char(c); }
        let args = app.build_arguments().unwrap();
        assert_eq!(args, json!({"days": 7}));
    }

    #[test]
    fn backspace_removes_last_char() {
        let mut app = app();
        app.enter_call_form_with_params(vec![
            ParamField { name: "city".to_string(), required: true, type_hint: "string".to_string() },
        ]);
        for c in "hello".chars() { app.push_char(c); }
        app.backspace();
        app.backspace();
        let args = app.build_arguments().unwrap();
        assert_eq!(args, json!({"city": "hel"}));
    }
}
