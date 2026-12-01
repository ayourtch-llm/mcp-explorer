//! Pure TUI state: navigation, param extraction, argument building.
//! No terminal/IO here; rendering lives in `render.rs`.

use crate::mcp::ToolInfo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamField {
    pub name: String,
    pub required: bool,
    pub type_hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub tools: Vec<ToolInfo>,
    pub selected: usize,
}

impl App {
    pub fn new(tools: Vec<ToolInfo>) -> Self {
        Self { tools, selected: 0 }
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
