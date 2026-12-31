use std::time::Duration;

use async_trait::async_trait;
use eventsource_stream::Eventsource;
use futures::StreamExt;
use mica_domain::chat::{ChatRequest, Message, ModelInfo, ProviderEvent, ToolDefinition};
use mica_domain::config::{ProviderKind, ProviderSettings};
use mica_domain::usage::{Pricing, Usage};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue};
use serde_json::{Map, Value, json};

use super::{ModelProvider, ProviderError, ProviderStream};

pub(crate) const MODEL_LIST_TIMEOUT: Duration = Duration::from_secs(20);
pub(crate) const RESPONSE_HEADER_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) async fn get_model_listing(
    client: &reqwest::Client,
    url: &str,
    timeout: Duration,
) -> Result<Value, ProviderError> {
    let url = url.to_string();
    let listing = tokio::time::timeout(timeout, async move {
        let response = client.get(url).send().await?;
        let response = OpenAiProvider::checked(response).await?;
        response.json::<Value>().await.map_err(ProviderError::from)
    })
    .await
    .map_err(|_| ProviderError::new("model list request timed out"))??;
    Ok(listing)
}

pub(crate) async fn send_stream_request(
    request: reqwest::RequestBuilder,
    timeout: Duration,
) -> Result<reqwest::Response, ProviderError> {
    let response = tokio::time::timeout(timeout, request.send())
        .await
        .map_err(|_| ProviderError::new("provider response header request timed out"))??;
    Ok(response)
}

pub struct OpenAiProvider {
    kind: ProviderKind,
    pub(crate) base_url: String,
    pub(crate) client: reqwest::Client,
}

impl OpenAiProvider {
    pub fn new(
        kind: ProviderKind,
        settings: &ProviderSettings,
        api_key: Option<String>,
    ) -> Result<Self, ProviderError> {
        let base_url = settings.base_url.trim().trim_end_matches('/').to_string();
        let parsed = url::Url::parse(&base_url)
            .map_err(|error| ProviderError::new(format!("invalid provider URL: {error}")))?;
        if parsed.scheme() != "http" && parsed.scheme() != "https" {
            return Err(ProviderError::new("only HTTP(S) provider URLs are supported"));
        }

        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        if let Some(api_key) = api_key.filter(|key| !key.trim().is_empty()) {
            let value = HeaderValue::from_str(&format!("Bearer {}", api_key.trim()))
                .map_err(|_| ProviderError::new("API key contains invalid header characters"))?;
            headers.insert(AUTHORIZATION, value);
        }
        match kind {
            ProviderKind::ClinePass => {
                headers.insert("x-response-format", HeaderValue::from_static("openai"));
            }
            ProviderKind::OpenRouter => {
                headers.insert("x-title", HeaderValue::from_static("Mica-code"));
            }
            ProviderKind::LmStudio | ProviderKind::Mistral => {}
        }
        let client = reqwest::Client::builder()
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(15))
            .user_agent(concat!("Mica-code/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            kind,
            base_url,
            client,
        })
    }

    pub(crate) async fn checked(response: reqwest::Response) -> Result<reqwest::Response, ProviderError> {
        if response.status().is_success() {
            return Ok(response);
        }
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let excerpt = provider_error_excerpt(&body);
        Err(ProviderError::new(format!(
            "provider answered HTTP {status}: {excerpt}"
        )))
    }
}

pub(crate) fn provider_error_excerpt(body: &str) -> String {
    let parsed = serde_json::from_str::<Value>(body).ok();
    let message = parsed.as_ref().and_then(|value| error_message(value, 0));
    let normalized = message
        .as_deref()
        .unwrap_or(body)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if normalized.is_empty() {
        return "empty response body".into();
    }
    const MAX_CHARS: usize = 360;
    if normalized.chars().count() > MAX_CHARS {
        let truncated = normalized.chars().take(MAX_CHARS - 1).collect::<String>();
        format!("{truncated}…")
    } else {
        normalized
    }
}

fn error_message(value: &Value, depth: usize) -> Option<String> {
    if depth >= 4 {
        return None;
    }
    let message = value
        .pointer("/error/message")
        .and_then(Value::as_str)
        .or_else(|| value.get("message").and_then(Value::as_str))
        .or_else(|| value.get("error").and_then(Value::as_str))?;
    if message.trim().is_empty() {
        return None;
    }
    if let Some(start) = message.find('{')
        && let Ok(nested) = serde_json::from_str::<Value>(&message[start..])
        && let Some(nested_message) = error_message(&nested, depth + 1)
    {
        return Some(nested_message);
    }
    Some(message.to_string())
}

#[async_trait]
impl ModelProvider for OpenAiProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let listing = get_model_listing(
            &self.client,
            &format!("{}/models", self.base_url),
            MODEL_LIST_TIMEOUT,
        )
        .await?;
        parse_model_listing(&listing)
    }

    async fn stream_chat(&self, request: ChatRequest) -> Result<ProviderStream, ProviderError> {
        let body = openai_request_body(&request, self.kind);
        let response = send_stream_request(
            self.client
                .post(format!("{}/chat/completions", self.base_url))
                .json(&body),
            RESPONSE_HEADER_TIMEOUT,
        )
        .await?;
        let response = Self::checked(response).await?;
        Ok(stream_openai_response(response))
    }
}

pub(crate) fn stream_openai_response(response: reqwest::Response) -> ProviderStream {
    Box::pin(async_stream::stream! {
        let mut events = response.bytes_stream().eventsource();
        while let Some(event) = events.next().await {
            match event {
                Err(error) => {
                    yield Err(ProviderError::new(format!("SSE stream failed: {error}")));
                    break;
                }
                Ok(event) => {
                    let data = event.data.trim();
                    if data == "[DONE]" {
                        break;
                    }
                    if data.is_empty() {
                        continue;
                    }
                    match parse_sse_data(data) {
                        Ok(provider_events) => {
                            for provider_event in provider_events {
                                yield Ok(provider_event);
                            }
                        }
                        Err(error) => {
                            yield Err(error);
                            break;
                        }
                    }
                }
            }
        }
    })
}

pub(crate) fn openai_request_body(
    request: &ChatRequest,
    provider: ProviderKind,
) -> Value {
    let messages = request.messages.iter().map(openai_message).collect::<Vec<_>>();
    let tools = request.tools.iter().map(openai_tool).collect::<Vec<_>>();
    let mut body = Map::new();
    body.insert("model".into(), json!(request.model));
    body.insert("messages".into(), json!(messages));
    body.insert("stream".into(), json!(true));
    body.insert("stream_options".into(), json!({"include_usage": true}));
    if !tools.is_empty() {
        body.insert("tools".into(), json!(tools));
    }
    if let Some(temperature) = request.temperature {
        body.insert("temperature".into(), json!(temperature));
    }
    if let Some(max_tokens) = request.max_tokens {
        body.insert("max_tokens".into(), json!(max_tokens));
    }
    if !request.reasoning_effort.is_auto() {
        if provider == ProviderKind::OpenRouter {
            body.insert(
                "reasoning".into(),
                json!({"effort": request.reasoning_effort.as_str()}),
            );
        } else {
            body.insert(
                "reasoning_effort".into(),
                json!(request.reasoning_effort.as_str()),
            );
        }
    }
    Value::Object(body)
}

fn openai_message(message: &Message) -> Value {
    let mut value = Map::new();
    value.insert("role".into(), json!(message.role.as_str()));
    let content = if message.attachments.is_empty() {
        json!(message.content)
    } else {
        let mut parts = Vec::new();
        if !message.content.is_empty() {
            parts.push(json!({"type": "text", "text": message.content}));
        }
        for attachment in &message.attachments {
            if attachment.mime_type.starts_with("image/") {
                parts.push(json!({
                    "type": "image_url",
                    "image_url": {
                        "url": format!("data:{};base64,{}", attachment.mime_type, attachment.data)
                    }
                }));
            } else {
                parts.push(json!({
                    "type": "text",
                    "text": format!("[attachment: {}]", attachment.mime_type)
                }));
            }
        }
        Value::Array(parts)
    };
    value.insert("content".into(), content);
    if !message.tool_calls.is_empty() {
        value.insert(
            "tool_calls".into(),
            json!(message.tool_calls.iter().map(|call| json!({
                "id": call.id,
                "type": "function",
                "function": {"name": call.name, "arguments": call.arguments}
            })).collect::<Vec<_>>()),
        );
    }
    if let Some(call_id) = &message.tool_call_id {
        value.insert("tool_call_id".into(), json!(call_id));
    }
    if let Some(name) = &message.name {
        value.insert("name".into(), json!(name));
    }
    Value::Object(value)
}

fn openai_tool(tool: &ToolDefinition) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": tool.name,
            "description": tool.description,
            "parameters": tool.parameters,
        }
    })
}

pub(crate) fn push_content_and_reasoning(
    value: &Value,
    events: &mut Vec<ProviderEvent>,
) {
    let reasoning = ["reasoning", "reasoning_content", "reasoning_details"]
        .iter()
        .find_map(|key| value.get(*key).and_then(reasoning_text));
    if let Some(reasoning) = reasoning.filter(|text| !text.is_empty()) {
        events.push(ProviderEvent::ReasoningDelta(reasoning));
    }
    if let Some(content) = value.get("content") {
        push_content(content, events);
    }
}

fn reasoning_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Array(values) => {
            let text = values
                .iter()
                .filter_map(reasoning_text)
                .collect::<Vec<_>>()
                .join("");
            (!text.is_empty()).then_some(text)
        }
        Value::Object(_) => ["thinking", "text", "reasoning", "content"]
            .iter()
            .find_map(|key| value.get(*key).and_then(reasoning_text)),
        _ => None,
    }
}

fn push_content(value: &Value, events: &mut Vec<ProviderEvent>) {
    match value {
        Value::String(text) => {
            if !text.is_empty() {
                events.push(ProviderEvent::TextDelta(text.clone()));
            }
        }
        Value::Array(chunks) => {
            for chunk in chunks {
                let kind = chunk
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("text");
                match kind {
                    "thinking" | "think" | "reasoning" => {
                        if let Some(text) = reasoning_text(chunk) {
                            events.push(ProviderEvent::ReasoningDelta(text));
                        }
                    }
                    "text" => {
                        if let Some(text) = chunk.get("text").and_then(Value::as_str) {
                            if !text.is_empty() {
                                events.push(ProviderEvent::TextDelta(text.to_string()));
                            }
                        } else if let Some(content) = chunk.get("content") {
                            push_content(content, events);
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn parse_sse_data(data: &str) -> Result<Vec<ProviderEvent>, ProviderError> {
    let value: Value = serde_json::from_str(data)?;
    if let Some(error) = value.get("error") {
        return Err(ProviderError::new(format!(
            "provider stream error: {}",
            provider_error_excerpt(&error.to_string())
        )));
    }
    let mut events = Vec::new();
    if let Some(choices) = value.get("choices").and_then(Value::as_array) {
        for choice in choices {
            if let Some(delta) = choice.get("delta") {
                push_content_and_reasoning(delta, &mut events);
                if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
                    for call in tool_calls {
                        let function = call.get("function").unwrap_or(&Value::Null);
                        events.push(ProviderEvent::ToolCallDelta {
                            index: call.get("index").and_then(Value::as_u64).unwrap_or(0) as usize,
                            id: call.get("id").and_then(Value::as_str).map(str::to_string),
                            name: function.get("name").and_then(Value::as_str).map(str::to_string),
                            arguments_delta: function
                                .get("arguments")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                        });
                    }
                }
            }
            if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                events.push(ProviderEvent::Finished {
                    finish_reason: Some(reason.to_string()),
                });
            }
        }
    }
    if let Some(usage) = value.get("usage") {
        events.push(ProviderEvent::Usage(parse_usage(usage)));
    }
    Ok(events)
}

pub(crate) fn parse_usage(value: &Value) -> Usage {
    let prompt_tokens = integer(value, &["prompt_tokens", "input_tokens"]);
    let completion_tokens = integer(
        value,
        &["completion_tokens", "output_tokens", "total_output_tokens"],
    );
    let total_tokens = integer(value, &["total_tokens"]);
    let cached_tokens = integer(
        value,
        &["cache_read_input_tokens", "prompt_cache_hit_tokens"],
    )
    .max(nested_integer(
        value,
        &["prompt_tokens_details", "input_tokens_details"],
        &["cached_tokens", "cache_read_tokens"],
    ));
    let cache_write_tokens = integer(value, &["cache_creation_input_tokens"]).max(nested_integer(
        value,
        &["prompt_tokens_details", "input_tokens_details"],
        &["cache_write_tokens", "cache_creation_tokens"],
    ));
    let reasoning_tokens = integer(value, &["reasoning_output_tokens"]).max(nested_integer(
        value,
        &["completion_tokens_details", "output_tokens_details"],
        &["reasoning_tokens"],
    ));
    Usage {
        prompt_tokens,
        completion_tokens,
        total_tokens,
        cached_tokens: cached_tokens.min(prompt_tokens),
        cache_write_tokens,
        reasoning_tokens,
    }
}

fn integer(value: &Value, keys: &[&str]) -> u64 {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(value_as_u64))
        .unwrap_or(0)
}

fn nested_integer(value: &Value, parents: &[&str], keys: &[&str]) -> u64 {
    parents
        .iter()
        .find_map(|parent| value.get(*parent))
        .map(|nested| integer(nested, keys))
        .unwrap_or(0)
}

fn value_as_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn parse_model_listing(listing: &Value) -> Result<Vec<ModelInfo>, ProviderError> {
    let entries = listing
        .get("data")
        .or_else(|| listing.get("models"))
        .and_then(Value::as_array)
        .ok_or_else(|| ProviderError::new("model listing has no data or models array"))?;
    Ok(entries.iter().filter_map(parse_model).collect())
}

fn parse_model(value: &Value) -> Option<ModelInfo> {
    let id = ["id", "key", "name"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))?;
    let name = ["display_name", "displayName", "name", "id"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .unwrap_or(id);
    let mut model = ModelInfo::new(id, name);
    model.context_window = ["context_window", "context_length", "max_input_tokens"]
        .iter()
        .find_map(|key| value.get(*key).and_then(value_as_u64))
        .or_else(|| value.pointer("/limit/context").and_then(value_as_u64))
        .and_then(|value| u32::try_from(value).ok());
    model.max_output_tokens = ["max_output_tokens", "max_tokens", "max_completion_tokens"]
        .iter()
        .find_map(|key| value.get(*key).and_then(value_as_u64))
        .or_else(|| value.pointer("/limit/output").and_then(value_as_u64))
        .or_else(|| {
            value
                .pointer("/top_provider/max_completion_tokens")
                .and_then(value_as_u64)
        })
        .and_then(|value| u32::try_from(value).ok());
    model.pricing = value.get("pricing").and_then(parse_pricing);
    Some(model)
}

fn parse_pricing(value: &Value) -> Option<Pricing> {
    let pricing = Pricing {
        input_per_million: price(value, "prompt")?,
        output_per_million: price(value, "completion").unwrap_or(0.0),
        cache_read_per_million: price(value, "input_cache_read").unwrap_or(0.0),
        cache_write_per_million: price(value, "input_cache_write").unwrap_or(0.0),
    };
    Some(pricing)
}

fn price(value: &Value, key: &str) -> Option<f64> {
    let value = value.get(key)?;
    let per_token = value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))?;
    Some(per_token * 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mica_domain::chat::{ReasoningEffort, Role};

    #[test]
    fn parses_openai_and_responses_usage() {
        let openai = parse_usage(&json!({
            "prompt_tokens": 1000,
            "completion_tokens": 200,
            "total_tokens": 1200,
            "prompt_tokens_details": {"cached_tokens": 750},
            "completion_tokens_details": {"reasoning_tokens": 40}
        }));
        assert_eq!(openai.cached_tokens, 750);
        assert_eq!(openai.reasoning_tokens, 40);
        let responses = parse_usage(&json!({
            "input_tokens": 900,
            "total_output_tokens": 100,
            "input_tokens_details": {"cached_tokens": 800}
        }));
        assert_eq!(responses.prompt_tokens, 900);
        assert_eq!(responses.completion_tokens, 100);
        assert_eq!(responses.cached_tokens, 800);
    }

    #[test]
    fn parses_text_tool_calls_finish_and_usage_from_sse() {
        let events = parse_sse_data(
            &json!({
                "choices": [{
                    "delta": {
                        "content": "Hello",
                        "tool_calls": [{"index": 0, "id": "call_1", "function": {"name": "web_search", "arguments": "{\"query\":"}}]
                    },
                    "finish_reason": "tool_calls"
                }],
                "usage": {"prompt_tokens": 10, "completion_tokens": 2, "total_tokens": 12}
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(events.len(), 4);
        assert!(matches!(&events[0], ProviderEvent::TextDelta(text) if text == "Hello"));
        assert!(matches!(&events[1], ProviderEvent::ToolCallDelta { name: Some(name), .. } if name == "web_search"));
        assert!(matches!(&events[2], ProviderEvent::Finished { .. }));
        assert!(matches!(&events[3], ProviderEvent::Usage(_)));
    }

    #[test]
    fn parses_openrouter_reasoning_and_mistral_think_chunks() {
        let events = parse_sse_data(
            &json!({
                "choices": [{
                    "delta": {
                        "reasoning": "OpenRouter plan",
                        "reasoning_content": "duplicate ignored",
                        "content": [
                            {
                                "type": "thinking",
                                "thinking": [{"type": "text", "text": " Mistral think"}]
                            },
                            {"type": "text", "text": "Answer"}
                        ]
                    }
                }]
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(events.len(), 3);
        assert!(matches!(&events[0], ProviderEvent::ReasoningDelta(text) if text == "OpenRouter plan"));
        assert!(matches!(&events[1], ProviderEvent::ReasoningDelta(text) if text == " Mistral think"));
        assert!(matches!(&events[2], ProviderEvent::TextDelta(text) if text == "Answer"));

        let details = parse_sse_data(
            &json!({
                "choices": [{
                    "delta": {
                        "reasoning_details": [{"type": "reasoning.text", "text": "Details"}],
                        "content": ""
                    }
                }]
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(details.len(), 1);
        assert!(matches!(&details[0], ProviderEvent::ReasoningDelta(text) if text == "Details"));
    }

    #[test]
    fn parses_openrouter_prices_per_million() {
        let listing = json!({"data": [{
            "id": "vendor/model",
            "name": "Model",
            "context_length": 128000,
            "pricing": {
                "prompt": "0.000002",
                "completion": "0.000008",
                "input_cache_read": "0.0000002",
                "input_cache_write": "0.000001"
            }
        }]});
        let models = parse_model_listing(&listing).unwrap();
        let pricing = models[0].pricing.unwrap();
        assert_eq!(pricing.input_per_million, 2.0);
        assert_eq!(pricing.output_per_million, 8.0);
        assert!((pricing.cache_read_per_million - 0.2).abs() < 1e-12);
        assert_eq!(pricing.cache_write_per_million, 1.0);
        assert_eq!(models[0].context_window, Some(128000));
    }

    #[test]
    fn request_body_uses_openai_tool_shape() {
        let mut request = ChatRequest::new("model", vec![Message::user("hello")]);
        request.tools.push(ToolDefinition {
            name: "search".into(),
            description: "Search".into(),
            parameters: json!({"type": "object"}),
        });
        let body = openai_request_body(&request, ProviderKind::Mistral);
        assert_eq!(body["stream"], true);
        assert_eq!(body["stream_options"]["include_usage"], true);
        assert_eq!(body["tools"][0]["type"], "function");
        assert_eq!(body["tools"][0]["function"]["name"], "search");
        assert_eq!(body["messages"][0]["role"], Role::User.as_str());
    }

    #[test]
    fn request_body_maps_reasoning_effort_to_each_provider_api() {
        let mut request = ChatRequest::new("model", vec![Message::user("hello")]);
        let automatic = openai_request_body(&request, ProviderKind::Mistral);
        assert!(automatic.get("reasoning_effort").is_none());
        assert!(automatic.get("reasoning").is_none());

        request.reasoning_effort = ReasoningEffort::Max;
        let mistral = openai_request_body(&request, ProviderKind::Mistral);
        assert_eq!(mistral["reasoning_effort"], "max");
        assert!(mistral.get("reasoning").is_none());

        let lm_studio = openai_request_body(&request, ProviderKind::LmStudio);
        assert_eq!(lm_studio["reasoning_effort"], "max");

        let openrouter = openai_request_body(&request, ProviderKind::OpenRouter);
        assert_eq!(openrouter["reasoning"]["effort"], "max");
        assert!(openrouter.get("reasoning_effort").is_none());
    }

    #[test]
    fn request_body_serializes_tool_images_as_multimodal_content() {
        let message = Message::tool("call-1", "pdf_render", "Rendered page")
            .with_attachments(vec![mica_domain::chat::MessageAttachment::new(
                "image/png",
                "aGVsbG8=",
                Some("page.png".into()),
            )]);
        let body = openai_request_body(
            &ChatRequest::new("model", vec![message]),
            ProviderKind::LmStudio,
        );
        assert_eq!(body["messages"][0]["content"][0]["type"], "text");
        assert_eq!(body["messages"][0]["content"][1]["type"], "image_url");
        assert_eq!(
            body["messages"][0]["content"][1]["image_url"]["url"],
            "data:image/png;base64,aGVsbG8="
        );
        assert_eq!(body["messages"][0]["tool_call_id"], "call-1");
    }

    #[test]
    fn provider_errors_are_compact_and_prefer_json_messages() {
        let body = json!({
            "error": {
                "type": "invalid_request",
                "message": "  Token   required\nSee the documentation  "
            }
        })
        .to_string();
        assert_eq!(
            provider_error_excerpt(&body),
            "Token required See the documentation"
        );
        assert_eq!(provider_error_excerpt(""), "empty response body");
        let truncated = provider_error_excerpt(&"x".repeat(500));
        assert_eq!(truncated.chars().count(), 360);
        assert!(truncated.ends_with('…'));
    }

    #[test]
    fn stream_errors_use_the_nested_human_readable_message() {
        let data = json!({
            "error": {
                "message": "Engine protocol predict stream returned an error: {\"code\":500,\"message\":\"The model produced output that does not match the expected peg-native format\",\"type\":\"server_error\"}"
            }
        })
        .to_string();
        let error = parse_sse_data(&data).unwrap_err().to_string();
        assert_eq!(
            error,
            "provider stream error: The model produced output that does not match the expected peg-native format"
        );
    }

    fn stalled_server() -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            loop {
                match listener.accept() {
                    Ok((_connection, _)) => {
                        std::thread::sleep(Duration::from_millis(300));
                        break;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        if std::time::Instant::now() >= deadline {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (url, handle)
    }

    #[tokio::test]
    async fn model_listing_has_a_total_timeout() {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let (url, server) = stalled_server();
        let result = get_model_listing(&client, &url, Duration::from_millis(50)).await;
        server.join().unwrap();
        let error = match result {
            Ok(_) => panic!("stalled model listing unexpectedly succeeded"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("timed out"));
    }

    #[tokio::test]
    async fn stream_response_headers_have_a_timeout() {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let (url, server) = stalled_server();
        let result = send_stream_request(client.get(url), Duration::from_millis(50)).await;
        server.join().unwrap();
        let error = match result {
            Ok(_) => panic!("stalled response header request unexpectedly succeeded"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("timed out"));
    }
}
