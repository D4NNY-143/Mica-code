use std::collections::{HashMap, HashSet};
use std::time::Duration;

use async_trait::async_trait;
use http::{HeaderName, HeaderValue};
use mica_domain::chat::{
    McpServerInstructions, ToolCall, ToolCatalog, ToolDefinition, ToolOutput,
};
use mica_domain::config::{CredentialStore, McpAuth, McpServerConfig};
use rmcp::RoleClient;
use rmcp::model::{
    CallToolRequestParams, CallToolResult, PaginatedRequestParams, ReadResourceRequestParams,
};
use rmcp::service::RunningService;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::ServiceExt;
use serde_json::{Value, json};

use crate::engine::{ToolError, ToolExecutor};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_TOOL_PAGES: usize = 100;
const MAX_OUTPUT_BYTES: usize = 100_000;
const MAX_RESOURCE_JSON_BYTES: usize = 6 * 1024 * 1024;
const MAX_RESOURCE_ARGUMENT_BYTES: usize = 8_192;
const RESOURCE_TOOLS: &[&str] = &[
    "list_mcp_resources",
    "list_mcp_resource_templates",
    "read_mcp_resource",
];

type McpClient = RunningService<RoleClient, ()>;

#[derive(Clone)]
pub struct McpRegistry {
    servers: Vec<McpServerConfig>,
    credentials: CredentialStore,
}

impl McpRegistry {
    pub fn new(servers: Vec<McpServerConfig>, credentials: CredentialStore) -> Self {
        Self {
            servers,
            credentials,
        }
    }

    fn credential(&self, env: &str) -> Result<String, ToolError> {
        self.credentials
            .get(env)
            .map_err(|error| ToolError::new(error.to_string()))?
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| {
                ToolError::new(format!(
                    "MCP credential {env} is missing from the Mica-code credential store or environment"
                ))
            })
    }

    async fn connect(&self, server: &McpServerConfig) -> Result<McpClient, ToolError> {
        validate_server(server)?;
        let url = url::Url::parse(&server.url)
            .map_err(|error| ToolError::new(format!("invalid MCP URL: {error}")))?;
        if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
            return Err(ToolError::new(
                "MCP URLs must use HTTP(S) and must not contain embedded credentials",
            ));
        }

        let config = StreamableHttpClientTransportConfig::with_uri(server.url.as_str());
        let config = match &server.auth {
            McpAuth::None => config,
            McpAuth::Bearer { env } => {
                let token = self.credential(env)?;
                config.auth_header(token)
            }
            McpAuth::Header { name, env } => {
                let token = self.credential(env)?;
                let name = HeaderName::from_bytes(name.as_bytes()).map_err(|error| {
                    ToolError::new(format!("invalid MCP header name '{name}': {error}"))
                })?;
                let value = HeaderValue::from_str(token.trim()).map_err(|error| {
                    ToolError::new(format!("invalid MCP credential for header '{name}': {error}"))
                })?;
                let mut headers = HashMap::new();
                headers.insert(name, value);
                config.custom_headers(headers)
            }
        };
        let transport = StreamableHttpClientTransport::from_config(config);
        match tokio::time::timeout(CONNECT_TIMEOUT, ().serve(transport)).await {
            Ok(Ok(client)) => Ok(client),
            Ok(Err(error)) => Err(ToolError::new(format!(
                "MCP initialization failed: {error}"
            ))),
            Err(_) => Err(ToolError::new(format!(
                "MCP initialization timed out after {} seconds",
                CONNECT_TIMEOUT.as_secs()
            ))),
        }
    }

    async fn list_server_catalog(
        &self,
        server: &McpServerConfig,
    ) -> Result<(Vec<ToolDefinition>, Option<String>), ToolError> {
        let mut client = self.connect(server).await?;
        let instructions = client
            .peer()
            .peer_info()
            .and_then(|info| info.instructions.clone())
            .filter(|value| !value.trim().is_empty());
        let result = async {
            let mut definitions = Vec::new();
            let mut cursor = None;
            let mut seen_cursors = HashSet::new();
            for _ in 0..MAX_TOOL_PAGES {
                let params = PaginatedRequestParams::default().with_cursor(cursor.clone());
                let page = match tokio::time::timeout(
                    REQUEST_TIMEOUT,
                    client.peer().list_tools(Some(params)),
                )
                .await
                {
                    Ok(Ok(page)) => page,
                    Ok(Err(error)) => {
                        return Err(ToolError::new(format!("tools/list failed: {error}")));
                    }
                    Err(_) => {
                        return Err(ToolError::new("tools/list timed out"));
                    }
                };
                definitions.extend(page.tools.iter().map(|tool| {
                    tool_definition(server, tool)
                }));
                let Some(next) = page.next_cursor else {
                    return Ok((definitions, instructions));
                };
                if !seen_cursors.insert(next.clone()) {
                    return Err(ToolError::new(
                        "tools/list returned a repeated pagination cursor",
                    ));
                }
                cursor = Some(next);
            }
            Err(ToolError::new(format!(
                "tools/list exceeded {MAX_TOOL_PAGES} pages"
            )))
        }
        .await;
        close_client(&mut client).await;
        result
    }

    async fn catalog(&self) -> Result<ToolCatalog, ToolError> {
        let mut catalog = ToolCatalog::default();
        catalog.tools.extend(resource_definitions());
        for server in self.servers.iter().filter(|server| server.enabled) {
            match self.list_server_catalog(server).await {
                Ok((mut tools, instructions)) => {
                    catalog.tools.append(&mut tools);
                    if let Some(instructions) = instructions {
                        catalog.instructions.push(McpServerInstructions {
                            server: server.name.clone(),
                            instructions,
                        });
                    }
                }
                Err(error) => {
                    eprintln!("MCP connector '{}' catalog unavailable: {error}", server.name);
                    catalog.instructions.push(McpServerInstructions {
                        server: server.name.clone(),
                        instructions: "Dieser MCP-Connector ist derzeit nicht verfügbar. Seine Tools wurden für diesen Katalog ausgelassen; lokale Werkzeuge und andere Connectoren bleiben verfügbar.".into(),
                    });
                }
            }
        }
        Ok(catalog)
    }

    async fn call_server_tool(
        &self,
        server: &McpServerConfig,
        tool_name: &str,
        arguments: &str,
    ) -> Result<String, ToolError> {
        let arguments = parse_arguments(arguments)?;
        let mut client = self.connect(server).await?;
        let result = async {
            let params = CallToolRequestParams::new(tool_name.to_string())
                .with_arguments(arguments);
            let response = match tokio::time::timeout(
                REQUEST_TIMEOUT,
                client.peer().call_tool(params),
            )
            .await
            {
                Ok(Ok(response)) => response,
                Ok(Err(error)) => {
                    return Err(ToolError::new(format!("tools/call failed: {error}")));
                }
                Err(_) => return Err(ToolError::new("tools/call timed out")),
            };
            tool_result_text(response)
        }
        .await;
        close_client(&mut client).await;
        result
    }

    fn enabled_server(&self, requested: &str) -> Result<&McpServerConfig, ToolError> {
        let mut matches = self.servers.iter().filter(|server| {
            server.enabled && (server.id == requested || server.name == requested)
        });
        let server = matches.next().ok_or_else(|| {
            ToolError::new(format!("MCP server '{requested}' is not enabled"))
        })?;
        if matches.next().is_some() {
            return Err(ToolError::new(format!(
                "MCP server name '{requested}' is ambiguous; use its id"
            )));
        }
        Ok(server)
    }

    async fn call_resource_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let arguments = parse_arguments(&call.arguments)?;
        let server_name = required_resource_argument(&arguments, "server")?;
        let server = self.enabled_server(&server_name)?;
        let result = match call.name.as_str() {
            "list_mcp_resources" => {
                let cursor = optional_resource_argument(&arguments, "cursor")?;
                self.list_resource_page(server, cursor, false).await
            }
            "list_mcp_resource_templates" => {
                let cursor = optional_resource_argument(&arguments, "cursor")?;
                self.list_resource_page(server, cursor, true).await
            }
            "read_mcp_resource" => {
                let uri = required_resource_argument(&arguments, "uri")?;
                validate_resource_uri(&uri)?;
                self.read_resource_page(server, uri).await
            }
            _ => {
                return Err(ToolError::new(format!(
                    "unknown MCP resource tool '{}'",
                    call.name
                )));
            }
        };
        result.map_err(|error| ToolError::new(format!("{}: {error}", server.name)))
    }

    async fn list_resource_page(
        &self,
        server: &McpServerConfig,
        cursor: Option<String>,
        templates: bool,
    ) -> Result<ToolOutput, ToolError> {
        let mut client = self.connect(server).await?;
        let result = async {
            let params = PaginatedRequestParams::default().with_cursor(cursor);
            let value = if templates {
                let page = match tokio::time::timeout(
                    REQUEST_TIMEOUT,
                    client.peer().list_resource_templates(Some(params)),
                )
                .await
                {
                    Ok(Ok(page)) => page,
                    Ok(Err(error)) => {
                        return Err(ToolError::new(format!(
                            "resources/templates/list failed: {error}"
                        )));
                    }
                    Err(_) => {
                        return Err(ToolError::new("resources/templates/list timed out"));
                    }
                };
                serde_json::to_value(page)
            } else {
                let page = match tokio::time::timeout(
                    REQUEST_TIMEOUT,
                    client.peer().list_resources(Some(params)),
                )
                .await
                {
                    Ok(Ok(page)) => page,
                    Ok(Err(error)) => {
                        return Err(ToolError::new(format!("resources/list failed: {error}")));
                    }
                    Err(_) => return Err(ToolError::new("resources/list timed out")),
                };
                serde_json::to_value(page)
            }
            .map_err(|error| {
                ToolError::new(format!("could not serialize MCP resource listing: {error}"))
            })?;
            resource_tool_output(server, value)
        }
        .await;
        close_client(&mut client).await;
        result
    }

    async fn read_resource_page(
        &self,
        server: &McpServerConfig,
        uri: String,
    ) -> Result<ToolOutput, ToolError> {
        let mut client = self.connect(server).await?;
        let result = async {
            let page = match tokio::time::timeout(
                REQUEST_TIMEOUT,
                client
                    .peer()
                    .read_resource(ReadResourceRequestParams::new(uri)),
            )
            .await
            {
                Ok(Ok(page)) => page,
                Ok(Err(error)) => {
                    return Err(ToolError::new(format!("resources/read failed: {error}")));
                }
                Err(_) => return Err(ToolError::new("resources/read timed out")),
            };
            let value = serde_json::to_value(page).map_err(|error| {
                ToolError::new(format!("could not serialize MCP resource: {error}"))
            })?;
            resource_tool_output(server, value)
        }
        .await;
        close_client(&mut client).await;
        result
    }
}

fn resource_definitions() -> Vec<ToolDefinition> {
    let list_parameters = || {
        json!({
            "type": "object",
            "properties": {
                "server": {
                    "type": "string",
                    "minLength": 1,
                    "maxLength": MAX_RESOURCE_ARGUMENT_BYTES,
                    "description": "Configured MCP server id or exact name."
                },
                "cursor": {
                    "type": "string",
                    "minLength": 1,
                    "maxLength": MAX_RESOURCE_ARGUMENT_BYTES,
                    "description": "Continuation cursor returned by this server."
                }
            },
            "required": ["server"],
            "additionalProperties": false
        })
    };
    vec![
        ToolDefinition {
            name: "list_mcp_resources".into(),
            description: "List resources available from an enabled MCP server.".into(),
            parameters: list_parameters(),
        },
        ToolDefinition {
            name: "list_mcp_resource_templates".into(),
            description: "List parameterized resource URI templates from an enabled MCP server.".into(),
            parameters: list_parameters(),
        },
        ToolDefinition {
            name: "read_mcp_resource".into(),
            description: "Read an MCP resource by absolute URI from an enabled server. Binary blobs are redacted from model-visible output but remain available to programmatic callers.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "server": {
                        "type": "string",
                        "minLength": 1,
                        "maxLength": MAX_RESOURCE_ARGUMENT_BYTES,
                        "description": "Configured MCP server id or exact name."
                    },
                    "uri": {
                        "type": "string",
                        "minLength": 1,
                        "maxLength": MAX_RESOURCE_ARGUMENT_BYTES,
                        "description": "Absolute resource URI to read."
                    }
                },
                "required": ["server", "uri"],
                "additionalProperties": false
            }),
        },
    ]
}

fn required_resource_argument(
    arguments: &rmcp::model::JsonObject,
    name: &str,
) -> Result<String, ToolError> {
    let value = arguments
        .get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| ToolError::new(format!("missing string argument '{name}'")))?;
    validate_resource_argument(name, value)?;
    Ok(value.to_string())
}

fn optional_resource_argument(
    arguments: &rmcp::model::JsonObject,
    name: &str,
) -> Result<Option<String>, ToolError> {
    match arguments.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if !value.trim().is_empty() => {
            validate_resource_argument(name, value)?;
            Ok(Some(value.clone()))
        }
        Some(_) => Err(ToolError::new(format!(
            "'{name}' must be a non-empty string when provided"
        ))),
    }
}

fn validate_resource_argument(name: &str, value: &str) -> Result<(), ToolError> {
    if value.len() > MAX_RESOURCE_ARGUMENT_BYTES {
        return Err(ToolError::new(format!(
            "'{name}' exceeds the {MAX_RESOURCE_ARGUMENT_BYTES} byte limit"
        )));
    }
    if value.chars().any(|character| character.is_control()) {
        return Err(ToolError::new(format!(
            "'{name}' must not contain control characters"
        )));
    }
    Ok(())
}

fn validate_resource_uri(uri: &str) -> Result<(), ToolError> {
    validate_resource_argument("uri", uri)?;
    let parsed = url::Url::parse(uri)
        .map_err(|error| ToolError::new(format!("resource URI must be absolute: {error}")))?;
    if parsed.scheme().is_empty() {
        return Err(ToolError::new("resource URI must be absolute"));
    }
    Ok(())
}

fn resource_tool_output(
    server: &McpServerConfig,
    value: Value,
) -> Result<ToolOutput, ToolError> {
    let raw_json = serde_json::to_vec(&value)
        .map_err(|error| ToolError::new(format!("could not serialize MCP resource: {error}")))?;
    if raw_json.len() > MAX_RESOURCE_JSON_BYTES {
        return Err(ToolError::new(format!(
            "MCP resource exceeds the {MAX_RESOURCE_JSON_BYTES} byte limit"
        )));
    }
    let mut visible = value.clone();
    redact_resource_blobs(&mut visible);
    let rendered = serde_json::to_string(&visible)
        .map_err(|error| ToolError::new(format!("could not render MCP resource: {error}")))?;
    Ok(ToolOutput::text(limit_output(format!(
        "MCP server: {}\n{rendered}",
        server.name
    )))
    .with_programmatic_content(value))
}

fn redact_resource_blobs(value: &mut Value) {
    match value {
        Value::Object(object) => {
            for (key, item) in object.iter_mut() {
                if key == "blob"
                    && let Value::String(blob) = item
                {
                    let marker = format!(
                        "[binary resource: {} base64 characters; available to programmatic callers]",
                        blob.len()
                    );
                    *item = Value::String(marker);
                } else {
                    redact_resource_blobs(item);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                redact_resource_blobs(item);
            }
        }
        _ => {}
    }
}

#[async_trait]
impl ToolExecutor for McpRegistry {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(self.catalog().await?.tools)
    }

    async fn list_tool_catalog(&self) -> Result<ToolCatalog, ToolError> {
        self.catalog().await
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        if RESOURCE_TOOLS.contains(&call.name.as_str()) {
            return self.call_resource_tool(call).await;
        }
        let (server_id, tool_name) = split_tool_name(&call.name)?;
        let server = self
            .servers
            .iter()
            .find(|server| server.enabled && server.id == server_id)
            .ok_or_else(|| ToolError::new(format!("MCP server '{server_id}' is not enabled")))?;
        self.call_server_tool(server, tool_name, &call.arguments)
            .await
            .map(ToolOutput::text)
            .map_err(|error| ToolError::new(format!("{}: {error}", server.name)))
    }

    fn owns_tool(&self, name: &str) -> bool {
        RESOURCE_TOOLS.contains(&name)
            || split_tool_name(name).is_ok_and(|(server_id, _)| {
            self.servers
                .iter()
                .any(|server| server.enabled && server.id == server_id)
        })
    }
}

fn validate_server(server: &McpServerConfig) -> Result<(), ToolError> {
    if server.id.is_empty()
        || server.id.contains("__")
        || !server.id.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_')
        })
    {
        return Err(ToolError::new(format!(
            "invalid MCP server id '{}'; use ASCII letters, digits, '-' or '_' without '__'",
            server.id
        )));
    }
    Ok(())
}

fn tool_definition(server: &McpServerConfig, tool: &rmcp::model::Tool) -> ToolDefinition {
    let description = match (&tool.title, &tool.description) {
        (Some(title), Some(description)) => format!("{title}: {description}"),
        (Some(title), None) => title.clone(),
        (None, Some(description)) => description.to_string(),
        (None, None) => String::new(),
    };
    ToolDefinition {
        name: format!("{}__{}", server.id, tool.name),
        description: format!("[{}] {description}", server.name),
        parameters: Value::Object(tool.input_schema.as_ref().clone()),
    }
}

fn split_tool_name(name: &str) -> Result<(&str, &str), ToolError> {
    let (server_id, tool_name) = name.split_once("__").ok_or_else(|| {
        ToolError::new(format!("invalid namespaced MCP tool name '{name}'"))
    })?;
    if server_id.is_empty() || tool_name.is_empty() {
        return Err(ToolError::new(format!(
            "invalid namespaced MCP tool name '{name}'"
        )));
    }
    Ok((server_id, tool_name))
}

fn parse_arguments(source: &str) -> Result<rmcp::model::JsonObject, ToolError> {
    let value: Value = serde_json::from_str(source)
        .map_err(|error| ToolError::new(format!("tool arguments are not valid JSON: {error}")))?;
    value.as_object().cloned().ok_or_else(|| {
        ToolError::new("tool arguments must be a JSON object")
    })
}

fn tool_result_text(result: CallToolResult) -> Result<String, ToolError> {
    let is_error = result.is_error.unwrap_or(false);
    let mut parts = Vec::new();
    for block in &result.content {
        if let Some(text) = block.as_text() {
            parts.push(text.text.clone());
        } else if let Some(image) = block.as_image() {
            parts.push(format!("[image content: {}]", image.mime_type));
        } else if let Some(audio) = block.as_audio() {
            parts.push(format!("[audio content: {}]", audio.mime_type));
        } else if let Some(resource) = block.as_resource() {
            let text = resource.get_text();
            parts.push(if text.is_empty() {
                "[embedded resource]".into()
            } else {
                text
            });
        } else if let Some(link) = block.as_resource_link() {
            parts.push(
                serde_json::to_string(link)
                    .unwrap_or_else(|_| "[resource link]".into()),
            );
        } else {
            parts.push("[unsupported MCP content]".into());
        }
    }
    if let Some(structured) = &result.structured_content {
        parts.push(format!(
            "Structured content:\n{}",
            serde_json::to_string_pretty(structured).map_err(|error| {
                ToolError::new(format!("could not serialize structured tool result: {error}"))
            })?
        ));
    }
    if parts.is_empty() {
        parts.push(if is_error {
            "MCP tool returned an unspecified error".into()
        } else {
            "MCP tool returned no content".into()
        });
    }
    let output = limit_output(parts.join("\n"));
    if is_error {
        Err(ToolError::new(output))
    } else {
        Ok(output)
    }
}

fn limit_output(output: String) -> String {
    if output.len() <= MAX_OUTPUT_BYTES {
        return output;
    }
    let mut end = MAX_OUTPUT_BYTES;
    while !output.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n[tool output truncated]", &output[..end])
}

async fn close_client(client: &mut McpClient) {
    match client.close_with_timeout(CLOSE_TIMEOUT).await {
        Ok(Some(_)) => {}
        Ok(None) => tracing::warn!("MCP connection close timed out"),
        Err(error) => tracing::warn!("MCP connection close failed: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use rmcp::model::ContentBlock;
    use serde_json::json;

    use super::*;

    #[test]
    fn tool_names_are_namespaced_without_losing_the_original_name() {
        assert_eq!(
            split_tool_name("exa__web_search__advanced").unwrap(),
            ("exa", "web_search__advanced")
        );
        assert!(split_tool_name("web_search").is_err());
        assert!(split_tool_name("exa__").is_err());
    }

    #[test]
    fn arguments_must_be_a_json_object() {
        assert!(parse_arguments("{\"query\":\"Rust\"}").is_ok());
        assert!(parse_arguments("[1,2]").is_err());
        assert!(parse_arguments("not json").is_err());
    }

    #[test]
    fn tool_result_preserves_text_structured_content_and_errors() {
        let success = CallToolResult::success(vec![ContentBlock::text("answer")]);
        assert_eq!(tool_result_text(success).unwrap(), "answer");

        let structured = CallToolResult::structured(json!({"answer": 42}));
        let output = tool_result_text(structured).unwrap();
        assert!(output.contains("Structured content:"));
        assert!(output.contains("\"answer\": 42"));

        let error = CallToolResult::error(vec![ContentBlock::text("not found")]);
        assert_eq!(tool_result_text(error).unwrap_err().0, "not found");
    }

    #[test]
    fn large_tool_output_is_truncated_on_a_utf8_boundary() {
        let output = limit_output("ä".repeat(MAX_OUTPUT_BYTES));
        assert!(output.len() <= MAX_OUTPUT_BYTES + 32);
        assert!(output.ends_with("[tool output truncated]"));
    }

    fn server(id: &str, name: &str, enabled: bool) -> McpServerConfig {
        McpServerConfig {
            id: id.into(),
            name: name.into(),
            url: "http://127.0.0.1:9/mcp".into(),
            enabled,
            auth: McpAuth::None,
        }
    }

    fn resource_call(name: &str, arguments: Value) -> ToolCall {
        ToolCall {
            id: format!("test-{name}"),
            name: name.into(),
            arguments: arguments.to_string(),
        }
    }

    #[test]
    fn resource_tools_are_static_and_have_bounded_schemas() {
        let definitions = resource_definitions();
        assert_eq!(
            definitions
                .iter()
                .map(|definition| definition.name.as_str())
                .collect::<Vec<_>>(),
            RESOURCE_TOOLS
        );
        assert_eq!(definitions[0].parameters["required"], json!(["server"]));
        assert_eq!(
            definitions[2].parameters["required"],
            json!(["server", "uri"])
        );
        let registry = McpRegistry::new(Vec::new(), CredentialStore::default());
        for name in RESOURCE_TOOLS {
            assert!(registry.owns_tool(name));
        }
    }

    #[test]
    fn resource_blobs_are_redacted_recursively_but_raw_json_is_preserved() {
        let raw = json!({
            "contents": [{"blob": "YWJj", "text": "visible"}],
            "nested": [{"blob": "AA=="}]
        });
        let output = resource_tool_output(&server("exa", "Exa", true), raw.clone()).unwrap();
        assert!(output.content.contains(
            "[binary resource: 4 base64 characters; available to programmatic callers]"
        ));
        assert_eq!(output.content.matches("[binary resource:").count(), 2);
        assert!(!output.content.contains("YWJj"));
        assert!(!output.content.contains("AA=="));
        assert_eq!(output.programmatic_content, Some(raw));
    }

    #[test]
    fn resource_json_and_arguments_are_bounded() {
        let oversized = Value::String("x".repeat(MAX_RESOURCE_JSON_BYTES));
        assert!(resource_tool_output(&server("exa", "Exa", true), oversized)
            .unwrap_err()
            .to_string()
            .contains("byte limit"));

        let arguments = parse_arguments(
            &json!({"server": "exa", "cursor": "next", "uri": "https://example.test/resource"})
                .to_string(),
        )
        .unwrap();
        assert_eq!(required_resource_argument(&arguments, "server").unwrap(), "exa");
        assert_eq!(
            optional_resource_argument(&arguments, "cursor").unwrap(),
            Some("next".into())
        );
        assert_eq!(optional_resource_argument(&arguments, "missing").unwrap(), None);
        assert!(required_resource_argument(&arguments, "missing").is_err());
        assert!(optional_resource_argument(&arguments, "server").is_ok());
        assert!(validate_resource_uri("relative/resource").is_err());
        assert!(validate_resource_uri("https://example.test/resource").is_ok());
        assert!(validate_resource_uri("urn:example:resource").is_ok());
        assert!(validate_resource_uri("https://example.test/\n").is_err());
        let too_long = "x".repeat(MAX_RESOURCE_ARGUMENT_BYTES + 1);
        assert!(validate_resource_argument("cursor", &too_long).is_err());
    }

    #[tokio::test]
    async fn unavailable_server_is_omitted_with_an_explicit_catalog_warning() {
        let mut unavailable = server("broken", "Broken", true);
        unavailable.url = "not a valid URL".into();
        let registry = McpRegistry::new(vec![unavailable], CredentialStore::default());
        let catalog = registry.list_tool_catalog().await.unwrap();
        assert!(RESOURCE_TOOLS.iter().all(|name| {
            catalog.tools.iter().any(|tool| tool.name == *name)
        }));
        assert!(!catalog.tools.iter().any(|tool| tool.name.starts_with("broken__")));
        assert!(catalog.instructions.iter().any(|instruction| {
            instruction.server == "Broken" && instruction.instructions.contains("nicht verfügbar")
        }));
    }

    #[tokio::test]
    async fn disabled_resource_server_is_rejected_before_connecting() {
        let registry = McpRegistry::new(
            vec![server("exa", "Exa", false)],
            CredentialStore::default(),
        );
        let error = registry
            .call_tool(&resource_call(
                "list_mcp_resources",
                json!({"server": "exa"}),
            ))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("not enabled"));
    }

    #[tokio::test]
    async fn ambiguous_resource_server_name_is_rejected_before_connecting() {
        let registry = McpRegistry::new(
            vec![
                server("one", "Shared", true),
                server("two", "Shared", true),
            ],
            CredentialStore::default(),
        );
        let error = registry
            .call_tool(&resource_call(
                "list_mcp_resources",
                json!({"server": "Shared"}),
            ))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("ambiguous"));
    }

    #[tokio::test]
    #[ignore = "requires MICA_MCP_MOCK_URL pointing to the local resource mock"]
    async fn resource_mock_supports_pagination_templates_and_redacted_reads() {
        let mut mock = server("mock", "Mock", true);
        mock.url = std::env::var("MICA_MCP_MOCK_URL")
            .expect("MICA_MCP_MOCK_URL must point to the local resource mock");
        let registry = McpRegistry::new(vec![mock], CredentialStore::default());
        let catalog = registry.list_tool_catalog().await.unwrap();
        for name in RESOURCE_TOOLS {
            assert!(catalog.tools.iter().any(|tool| tool.name == *name));
        }

        let first = registry
            .call_tool(&resource_call(
                "list_mcp_resources",
                json!({"server": "mock"}),
            ))
            .await
            .unwrap();
        assert!(first.content.contains("test://resource/one"));
        assert!(first.content.contains("page-2"));
        let second = registry
            .call_tool(&resource_call(
                "list_mcp_resources",
                json!({"server": "mock", "cursor": "page-2"}),
            ))
            .await
            .unwrap();
        assert!(second.content.contains("test://resource/two"));

        let templates = registry
            .call_tool(&resource_call(
                "list_mcp_resource_templates",
                json!({"server": "mock"}),
            ))
            .await
            .unwrap();
        assert!(templates.content.contains("test://resource/{name}"));

        let read = registry
            .call_tool(&resource_call(
                "read_mcp_resource",
                json!({"server": "mock", "uri": "test://resource/one"}),
            ))
            .await
            .unwrap();
        assert!(read.content.contains("resource text"));
        assert!(read.content.contains(
            "[binary resource: 8 base64 characters; available to programmatic callers]"
        ));
        assert!(!read.content.contains("AAEC/w=="));
        let raw = read.programmatic_content.unwrap();
        assert_eq!(raw["contents"][1]["blob"], "AAEC/w==");
    }
}
