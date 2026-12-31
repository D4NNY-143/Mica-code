use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use mica_domain::cache::{CacheTracker, canonical_prompt};
use mica_domain::chat::{ChatRequest, ModelInfo, ProviderEvent};
use mica_domain::config::{ProviderKind, ProviderSettings};
use mica_domain::usage::Usage;
use serde_json::Value;

use super::openai::{
    MODEL_LIST_TIMEOUT, OpenAiProvider, get_model_listing, parse_usage, provider_error_excerpt,
    send_stream_request, stream_openai_response,
};

// Cold model loads can delay the first SSE header by several minutes.
const LM_STUDIO_RESPONSE_HEADER_TIMEOUT: Duration = Duration::from_secs(300);
use super::{ModelProvider, ProviderError, ProviderStream};

pub struct LmStudioProvider {
    inner: OpenAiProvider,
    native_base_url: String,
    cache: Arc<Mutex<CacheTracker>>,
    instances: Mutex<HashMap<String, String>>,
}

impl LmStudioProvider {
    pub fn new(settings: &ProviderSettings, api_key: Option<String>) -> Result<Self, ProviderError> {
        let inner = OpenAiProvider::new(ProviderKind::LmStudio, settings, api_key)?;
        let native_base_url = inner
            .base_url
            .strip_suffix("/v1")
            .unwrap_or(&inner.base_url)
            .trim_end_matches('/')
            .to_string();
        Ok(Self {
            inner,
            native_base_url,
            cache: Arc::new(Mutex::new(CacheTracker::default())),
            instances: Mutex::new(HashMap::new()),
        })
    }

    fn synchronize_cache(&self, models: &[ModelInfo]) {
        let mut instances = self.instances.lock().unwrap_or_else(|error| error.into_inner());
        let mut cache = self.cache.lock().unwrap_or_else(|error| error.into_inner());
        let loaded: Vec<&str> = models
            .iter()
            .filter(|model| model.loaded)
            .map(|model| model.id.as_str())
            .collect();
        cache.retain_loaded_models(loaded.iter().copied());
        instances.retain(|model, _| loaded.contains(&model.as_str()));
        for model in models.iter().filter(|model| model.loaded) {
            let Some(instance_id) = model.instance_id.as_deref() else {
                continue;
            };
            if instances.get(&model.id).is_some_and(|previous| previous != instance_id) {
                cache.reset_model(&model.id);
            }
            instances.insert(model.id.clone(), instance_id.to_string());
        }
    }
}

#[async_trait]
impl ModelProvider for LmStudioProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::LmStudio
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let listing = get_model_listing(
            &self.inner.client,
            &format!("{}/api/v1/models", self.native_base_url),
            MODEL_LIST_TIMEOUT,
        )
        .await?;
        let models = parse_lm_studio_models(&listing)?;
        self.synchronize_cache(&models);
        Ok(models)
    }

    async fn stream_chat(&self, request: ChatRequest) -> Result<ProviderStream, ProviderError> {
        let prompt = canonical_prompt(&request);
        let model = request.model.clone();
        let response = send_stream_request(
            self.inner
                .client
                .post(format!("{}/chat/completions", self.inner.base_url))
                .json(&super::openai::openai_request_body(
                    &request,
                    ProviderKind::LmStudio,
                )),
            LM_STUDIO_RESPONSE_HEADER_TIMEOUT,
        )
        .await?;
        let response = OpenAiProvider::checked(response).await?;
        let stream = stream_openai_response(response);
        let cache = Arc::clone(&self.cache);
        Ok(Box::pin(async_stream::stream! {
            let mut stream = stream;
            let mut recorded = false;
            while let Some(event) = stream.next().await {
                match event {
                    Ok(ProviderEvent::Usage(mut usage)) if !recorded && usage.prompt_tokens > 0 => {
                        record_usage(&cache, &model, &prompt, &mut usage);
                        recorded = true;
                        yield Ok(ProviderEvent::Usage(usage));
                    }
                    other => yield other,
                }
            }
        }))
    }

    async fn stream_chat_fallback(
        &self,
        request: ChatRequest,
    ) -> Result<ProviderStream, ProviderError> {
        let prompt = canonical_prompt(&request);
        let model = request.model.clone();
        let response = send_stream_request(
            self.inner
                .client
                .post(format!("{}/chat/completions", self.inner.base_url))
                .json(&nonstream_request_body(&request)),
            LM_STUDIO_RESPONSE_HEADER_TIMEOUT,
        )
        .await?;
        let response = OpenAiProvider::checked(response).await?;
        let value = response.json::<Value>().await?;
        let events = nonstream_events(&value)?;
        let cache = Arc::clone(&self.cache);
        Ok(Box::pin(async_stream::stream! {
            let mut recorded = false;
            for event in events {
                match event {
                    ProviderEvent::Usage(mut usage) if !recorded && usage.prompt_tokens > 0 => {
                        record_usage(&cache, &model, &prompt, &mut usage);
                        recorded = true;
                        yield Ok(ProviderEvent::Usage(usage));
                    }
                    other => yield Ok(other),
                }
            }
        }))
    }

    fn reset_cache(&self) {
        self.cache
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clear();
        self.instances
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clear();
    }
}

fn nonstream_request_body(request: &ChatRequest) -> Value {
    let mut body = super::openai::openai_request_body(request, ProviderKind::LmStudio);
    if let Some(object) = body.as_object_mut() {
        object.insert("stream".into(), Value::Bool(false));
        object.remove("stream_options");
    }
    body
}

fn nonstream_events(value: &Value) -> Result<Vec<ProviderEvent>, ProviderError> {
    if value.get("error").is_some() {
        return Err(ProviderError::new(format!(
            "provider response error: {}",
            provider_error_excerpt(&value.to_string())
        )));
    }
    let choices = value
        .get("choices")
        .and_then(Value::as_array)
        .filter(|choices| !choices.is_empty())
        .ok_or_else(|| {
            ProviderError::new(format!(
                "provider response has no choices: {}",
                provider_error_excerpt(&value.to_string())
            ))
        })?;
    let mut events = Vec::new();
    for choice in choices {
        if let Some(message) = choice.get("message") {
            super::openai::push_content_and_reasoning(message, &mut events);
            if let Some(tool_calls) = message.get("tool_calls").and_then(Value::as_array) {
                for (call_index, call) in tool_calls.iter().enumerate() {
                    let Some(function) = call.get("function") else {
                        continue;
                    };
                    let arguments = match function.get("arguments") {
                        Some(Value::String(arguments)) => arguments.clone(),
                        Some(arguments) => arguments.to_string(),
                        None => String::new(),
                    };
                    events.push(ProviderEvent::ToolCallDelta {
                        index: call
                            .get("index")
                            .and_then(Value::as_u64)
                            .unwrap_or(call_index as u64) as usize,
                        id: call
                            .get("id")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        name: function
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        arguments_delta: arguments,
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
    if let Some(usage) = value.get("usage") {
        events.push(ProviderEvent::Usage(parse_usage(usage)));
    }
    if events.is_empty() {
        return Err(ProviderError::new(
            "provider response contained no usable events",
        ));
    }
    Ok(events)
}

fn record_usage(cache: &Mutex<CacheTracker>, model: &str, prompt: &str, usage: &mut Usage) {
    let mut cache = cache.lock().unwrap_or_else(|error| error.into_inner());
    if usage.cached_tokens == 0 {
        usage.cached_tokens =
            cache.estimate_and_remember(model, prompt, usage.prompt_tokens);
    } else {
        cache.remember(model, prompt, usage.prompt_tokens);
    }
}

fn parse_lm_studio_models(listing: &Value) -> Result<Vec<ModelInfo>, ProviderError> {
    let entries = listing
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| ProviderError::new("LM Studio model listing has no models array"))?;
    let mut models = Vec::new();
    for entry in entries {
        if entry.get("type").and_then(Value::as_str).is_some_and(|kind| kind != "llm") {
            continue;
        }
        let Some(id) = entry.get("key").or_else(|| entry.get("id")).and_then(Value::as_str) else {
            continue;
        };
        let name = entry
            .get("display_name")
            .and_then(Value::as_str)
            .unwrap_or(id);
        let mut model = ModelInfo::new(id, name);
        model.context_window = entry
            .get("max_context_length")
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok());
        let instances = entry
            .get("loaded_instances")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        model.loaded = !instances.is_empty();
        if let Some(instance) = instances.first() {
            model.instance_id = instance
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string);
            model.loaded_context_length = instance
                .pointer("/config/context_length")
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok());
        }
        models.push(model);
    }
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_downloadable_and_loaded_models() {
        let listing = json!({"models": [
            {
                "type": "llm",
                "key": "google/gemma-4-26b-a4b",
                "display_name": "Gemma 4 26B A4B",
                "max_context_length": 262144,
                "loaded_instances": [{
                    "id": "instance-1",
                    "config": {"context_length": 4096, "offload_kv_cache_to_gpu": true}
                }]
            },
            {
                "type": "llm",
                "key": "other/model",
                "display_name": "Other",
                "max_context_length": 32768,
                "loaded_instances": []
            },
            {
                "type": "embedding",
                "key": "embedding/model",
                "loaded_instances": []
            }
        ]});
        let models = parse_lm_studio_models(&listing).unwrap();
        assert_eq!(models.len(), 2);
        assert!(models[0].loaded);
        assert_eq!(models[0].loaded_context_length, Some(4096));
        assert_eq!(models[0].context_window, Some(262144));
        assert_eq!(models[0].instance_id.as_deref(), Some("instance-1"));
        assert!(!models[1].loaded);
    }

    #[test]
    fn nonstream_body_disables_streaming_and_preserves_tools() {
        let mut request = ChatRequest::new(
            "model",
            vec![mica_domain::chat::Message::user("hello")],
        );
        request.tools.push(mica_domain::chat::ToolDefinition {
            name: "search".into(),
            description: "Search".into(),
            parameters: json!({"type": "object"}),
        });
        let body = nonstream_request_body(&request);
        assert_eq!(body["stream"], false);
        assert!(body.get("stream_options").is_none());
        assert_eq!(body["tools"][0]["function"]["name"], "search");
    }

    #[test]
    fn parses_nonstream_reasoning_content_tools_finish_and_usage() {
        let events = nonstream_events(&json!({
            "choices": [{
                "message": {
                    "content": "Hello",
                    "reasoning_content": "think through",
                    "tool_calls": [{
                        "id": "call_1",
                        "function": {
                            "name": "web_search",
                            "arguments": {"query": "news"}
                        }
                    }]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": {
                "prompt_tokens": 20,
                "completion_tokens": 5,
                "total_tokens": 25,
                "completion_tokens_details": {"reasoning_tokens": 3}
            }
        }))
        .unwrap();
        assert_eq!(events.len(), 5);
        assert!(matches!(&events[0], ProviderEvent::ReasoningDelta(text) if text == "think through"));
        assert!(matches!(&events[1], ProviderEvent::TextDelta(text) if text == "Hello"));
        assert!(matches!(
            &events[2],
            ProviderEvent::ToolCallDelta {
                id: Some(id),
                name: Some(name),
                arguments_delta,
                ..
            } if id == "call_1" && name == "web_search" && arguments_delta == "{\"query\":\"news\"}"
        ));
        assert!(matches!(
            &events[3],
            ProviderEvent::Finished { finish_reason: Some(reason) } if reason == "tool_calls"
        ));
        match &events[4] {
            ProviderEvent::Usage(usage) => {
                assert_eq!(usage.prompt_tokens, 20);
                assert_eq!(usage.completion_tokens, 5);
                assert_eq!(usage.reasoning_tokens, 3);
            }
            other => panic!("missing usage: {other:?}"),
        }
    }

    #[test]
    fn nonstream_errors_use_the_human_readable_message() {
        let error = nonstream_events(&json!({
            "error": {"message": "bad response"}
        }))
        .unwrap_err();
        assert_eq!(error.to_string(), "provider response error: bad response");
    }
}
