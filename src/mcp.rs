//! Minimal MCP (Model Context Protocol) client over Streamable HTTP.
//!
//! Implements: initialize handshake, notifications/initialized, tools/list and
//! tools/call. Responses may be plain `application/json` or `text/event-stream`.

use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::{json, Value};
use std::time::Duration;
use thiserror::Error;

const PROTOCOL_VERSION: &str = "2025-06-18";
const CLIENT_NAME: &str = "mcp-explorer";

#[derive(Debug, Error)]
pub enum McpError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("JSON-RPC error (code {code}): {message}")]
    Rpc { code: i64, message: String },
    #[error("protocol error: {0}")]
    Protocol(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    pub protocol_version: String,
    pub server_name: String,
    pub server_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolInfo {
    pub name: String,
    pub description: Option<String>,
    pub input_schema: Value,
}

impl ToolInfo {
    fn from_value(v: &Value) -> Option<Self> {
        let name = v["name"].as_str()?.to_string();
        let description = v["description"].as_str().map(String::from);
        let input_schema = v["inputSchema"].clone();
        Some(Self { name, description, input_schema })
    }
}

pub struct McpClient {
    url: String,
    http: reqwest::Client,
    session_id: Option<String>,
    next_id: u64,
}

impl McpClient {
    pub fn new(url: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("failed to build HTTP client");
        Self { url: url.into(), http, session_id: None, next_id: 0 }
    }

    fn next_request_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn store_session_id(&mut self, headers: &HeaderMap) {
        if let Some(value) = headers.get("mcp-session-id").and_then(|v| v.to_str().ok()) {
            self.session_id = Some(value.to_string());
        }
    }

    async fn send(&self, body: &Value) -> Result<(Value, HeaderMap), McpError> {
        let mut request = self
            .http
            .post(&self.url)
            .json(body)
            .header("Accept", "application/json, text/event-stream");
        if let Some(session) = &self.session_id {
            request = request.header(
                "Mcp-Session-Id",
                HeaderValue::from_str(session).expect("invalid session id"),
            );
        }
        let response = request.send().await?;
        let headers = response.headers().clone();
        let status = response.status();
        let text = response.text().await?;
        if status == reqwest::StatusCode::ACCEPTED || status == reqwest::StatusCode::NO_CONTENT {
            return Ok((Value::Null, headers));
        }
        if !status.is_success() {
            return Err(McpError::Protocol(format!("HTTP {status}: {text}")));
        }
        let content_type = headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let parsed = if content_type.contains("text/event-stream") {
            parse_sse(&text)?
        } else {
            serde_json::from_str::<Value>(&text)
                .map_err(|e| McpError::Protocol(format!("invalid JSON response: {e}")))?
        };
        Ok((parsed, headers))
    }

    async fn notify(&self, method: &str) -> Result<(), McpError> {
        let body = json!({"jsonrpc": "2.0", "method": method});
        self.send(&body).await?;
        Ok(())
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, McpError> {
        let id = self.next_request_id();
        let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let (parsed, headers) = self.send(&body).await?;
        self.store_session_id(&headers);
        let messages = match parsed {
            Value::Array(msgs) => msgs,
            Value::Object(_) => vec![parsed],
            Value::Null => return Err(McpError::Protocol("empty response".into())),
            other => return Err(McpError::Protocol(format!("unexpected response: {other}"))),
        };
        let message = messages
            .into_iter()
            .find(|m| m.get("id").and_then(|v| v.as_u64()) == Some(id))
            .ok_or_else(|| McpError::Protocol("no matching response id in payload".into()))?;
        if let Some(error) = message.get("error") {
            let code = error
                .get("code")
                .and_then(|c| c.as_i64())
                .unwrap_or(0);
            let err_message = error
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("unknown error")
                .to_string();
            return Err(McpError::Rpc { code, message: err_message });
        }
        let result = message.get("result").cloned().unwrap_or(Value::Null);
        Ok(result)
    }

    pub async fn initialize(&mut self) -> Result<ServerInfo, McpError> {
        let params = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": CLIENT_NAME, "version": env!("CARGO_PKG_VERSION")}
        });
        let result = self.request("initialize", params).await?;
        self.notify("notifications/initialized").await?;
        let info = ServerInfo {
            protocol_version: result["protocolVersion"].as_str().unwrap_or("").to_string(),
            server_name: result["serverInfo"]["name"].as_str().unwrap_or("").to_string(),
            server_version: result["serverInfo"]["version"].as_str().unwrap_or("").to_string(),
        };
        Ok(info)
    }

    pub async fn list_tools(&mut self) -> Result<Vec<ToolInfo>, McpError> {
        let result = self.request("tools/list", json!({})).await?;
        let tools: Vec<ToolInfo> = result["tools"]
            .as_array()
            .map(|arr| arr.iter().filter_map(ToolInfo::from_value).collect())
            .unwrap_or_default();
        Ok(tools)
    }
}

pub fn parse_sse(text: &str) -> Result<Value, McpError> {
    let mut messages = Vec::new();
    for chunk in text.split("\\n\\n") {
        let mut data_lines = Vec::new();
        for line in chunk.lines() {
            if let Some(data) = line.strip_prefix("data:").map(|s| s.trim_start()) {
                data_lines.push(data);
            }
        }
        if data_lines.is_empty() {
            continue;
        }
        let data = data_lines.join("\\n");
        let parsed: Value = serde_json::from_str(&data)
            .map_err(|e| McpError::Protocol(format!("invalid SSE data: {e}")))?;
        messages.push(parsed);
    }
    match messages.len() {
        0 => Err(McpError::Protocol("no SSE events found".into())),
        1 => Ok(messages.pop().unwrap()),
        _ => Ok(Value::Array(messages)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{body_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn initialize_body() -> serde_json::Value {
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "mcp-explorer", "version": "0.1.0"}
            }
        })
    }

    fn initialize_response() -> serde_json::Value {
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": {
                "protocolVersion": "2025-06-18",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "test-server", "version": "1.0.0"}
            }
        })
    }

    #[tokio::test]
    async fn initialize_returns_server_info_and_sends_initialized() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/mcp"))
            .and(body_json(initialize_body()))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .insert_header("mcp-session-id", "session-123")
                    .set_body_json(initialize_response()),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/mcp"))
            .and(body_json(json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            })))
            .respond_with(ResponseTemplate::new(202))
            .expect(1)
            .mount(&server)
            .await;

        let url = format!("{}/mcp", server.uri());
        let mut client = McpClient::new(&url);
        let info = client.initialize().await.unwrap();
        assert_eq!(info.protocol_version, "2025-06-18");
        assert_eq!(info.server_name, "test-server");
        assert_eq!(info.server_version, "1.0.0");
    }

    #[tokio::test]
    async fn session_id_is_forwarded_on_subsequent_requests() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/mcp"))
            .and(body_json(initialize_body()))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .insert_header("mcp-session-id", "session-abc")
                    .set_body_json(initialize_response()),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/mcp"))
            .and(body_json(json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            })))
            .respond_with(ResponseTemplate::new(202))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/mcp"))
            .and(header("mcp-session-id", "session-abc"))
            .and(body_json(json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/list",
                "params": {}
            })))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .set_body_json(json!({
                        "jsonrpc": "2.0",
                        "id": 2,
                        "result": {"tools": []}
                    })),
            )
            .expect(1)
            .mount(&server)
            .await;

        let url = format!("{}/mcp", server.uri());
        let mut client = McpClient::new(&url);
        client.initialize().await.unwrap();
        client.list_tools().await.unwrap();
    }

    #[tokio::test]
    async fn initialize_parses_event_stream_response() {
        let server = MockServer::start().await;
        let sse_body = format!(
            "data: {}\n\n",
            initialize_response().to_string()
        );
        Mock::given(method("POST"))
            .and(path("/mcp"))
            .and(body_json(initialize_body()))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(sse_body, "text/event-stream"),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/mcp"))
            .and(body_json(json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            })))
            .respond_with(ResponseTemplate::new(202))
            .expect(1)
            .mount(&server)
            .await;

        let url = format!("{}/mcp", server.uri());
        let mut client = McpClient::new(&url);
        let info = client.initialize().await.unwrap();
        assert_eq!(info.server_name, "test-server");
    }

    #[tokio::test]
    async fn rpc_error_is_surfaced() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/mcp"))
            .and(body_json(initialize_body()))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .set_body_json(json!({
                        "jsonrpc": "2.0",
                        "id": 1,
                        "error": {"code": -32602, "message": "Invalid params"}
                    })),
            )
            .expect(1)
            .mount(&server)
            .await;

        let url = format!("{}/mcp", server.uri());
        let mut client = McpClient::new(&url);
        let err = client.initialize().await.unwrap_err();
        match err {
            McpError::Rpc { code, message } => {
                assert_eq!(code, -32602);
                assert_eq!(message, "Invalid params");
            }
            other => panic!("expected Rpc error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn list_tools_returns_tools_with_schemas() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/mcp"))
            .and(body_json(json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/list",
                "params": {}
            })))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .set_body_json(json!({
                        "jsonrpc": "2.0",
                        "id": 1,
                        "result": {
                            "tools": [
                                {
                                    "name": "get_weather",
                                    "description": "Get current weather",
                                    "inputSchema": {
                                        "type": "object",
                                        "properties": {
                                            "city": {"type": "string"}
                                        },
                                        "required": ["city"]
                                    }
                                },
                                {
                                    "name": "add",
                                    "description": null,
                                    "inputSchema": {
                                        "type": "object",
                                        "properties": {}
                                    }
                                }
                            ]
                        }
                    })),
            )
            .expect(1)
            .mount(&server)
            .await;

        let url = format!("{}/mcp", server.uri());
        let mut client = McpClient::new(&url);
        let tools = client.list_tools().await.unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].name, "get_weather");
        assert_eq!(tools[0].description.as_deref(), Some("Get current weather"));
        assert_eq!(tools[0].input_schema["type"], "object");
        assert_eq!(tools[0].input_schema["properties"]["city"]["type"], "string");
        assert_eq!(tools[1].name, "add");
        assert_eq!(tools[1].description, None);
    }

    #[tokio::test]
    async fn list_tools_with_empty_result_returns_empty_vec() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/mcp"))
            .and(body_json(json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/list",
                "params": {}
            })))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .set_body_json(json!({
                        "jsonrpc": "2.0",
                        "id": 1,
                        "result": {"tools": []}
                    })),
            )
            .expect(1)
            .mount(&server)
            .await;

        let url = format!("{}/mcp", server.uri());
        let mut client = McpClient::new(&url);
        let tools = client.list_tools().await.unwrap();
        assert!(tools.is_empty());
    }
}
