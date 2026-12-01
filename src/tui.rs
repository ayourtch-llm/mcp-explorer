//! Pure TUI state: navigation, param extraction, argument building.
//! No terminal/IO here; rendering lives in `render.rs`.

use crate::mcp::ToolInfo;
use serde_json::Value;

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
pub struct App {
    pub tools: Vec<ToolInfo>,
    pub selected: usize,
    pub form: Option<CallForm>,
    pub result: Option<CallOutcome>,
}

impl App {
    pub fn new(tools: Vec<ToolInfo>) -> Self {
        Self { tools, selected: 0, form: None, result: None }
    }

    pub fn selected_tool(&self) -> Option<&ToolInfo> {
        self.tools.get(self.selected)
    }

    pub fn select_next(&mut self) {
        if !self.tools.is_empty() {
            self.selected = (self.selected + 1) % self.tools.len();
        }
    }

    pub fn select_prev(&mut self) {
        if !self.tools.is_empty() {
            self.selected = (self.selected + self.tools.len() - 1) % self.tools.len();
        }
    }

    pub fn enter_call_form(&mut self) {
        if let Some(tool) = self.selected_tool() {
            let params = self.params_for(tool);
            let values = vec![String::new(); params.len()];
            self.form = Some(CallForm { params, values, cursor: 0 });
        }
    }

    #[cfg(test)]
    pub fn enter_call_form_with_params(&mut self, params: Vec<ParamField>) {
        let values = vec![String::new(); params.len()];
        self.form = Some(CallForm { params, values, cursor: 0 });
    }

    pub fn exit_call_form(&mut self) {
        self.form = None;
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
