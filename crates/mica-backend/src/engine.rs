use std::collections::BTreeMap;
use std::fmt;
use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use futures::{Stream, StreamExt};
use mica_domain::chat::{
    ChatRequest, Message, MessageOrigin, Role, ToolCall, ToolCatalog, ToolDefinition, ToolOutput,
};
use mica_domain::usage::Usage;

use crate::providers::{ModelProvider, ProviderError};

pub type EngineStream = Pin<
    Box<dyn Stream<Item = Result<EngineEvent, EngineError>> + Send + 'static>,
>;

#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    StepStarted {
        step: usize,
        request: ChatRequest,
    },
    ReasoningDelta(String),
    TextDelta(String),
    ToolStarted(ToolCall),
    ToolFinished {
        call: ToolCall,
        output: String,
        is_error: bool,
    },
    StepFinished {
        message: Message,
        usage: Usage,
    },
    Usage(Usage),
    Finished {
        messages: Vec<Message>,
        usage: Usage,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Provider(#[from] ProviderError),
    #[error(transparent)]
    Tool(#[from] ToolError),
    #[error("tool step limit of {0} reached without a final answer")]
    StepLimit(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolError(pub String);

impl ToolError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ToolError {}

#[async_trait]
pub trait ToolExecutor: Send + Sync {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError>;

    async fn list_tool_catalog(&self) -> Result<ToolCatalog, ToolError> {
        Ok(ToolCatalog {
            tools: self.list_tools().await?,
            instructions: Vec::new(),
        })
    }

    async fn begin_step(&self, _step: usize) -> Result<(), ToolError> {
        Ok(())
    }

    async fn context_messages(&self) -> Vec<Message> {
        Vec::new()
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError>;

    fn owns_tool(&self, _name: &str) -> bool {
        false
    }
}

#[derive(Debug, Default)]
pub struct NoopTools;

#[async_trait]
impl ToolExecutor for NoopTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(Vec::new())
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        Err(ToolError::new(format!(
            "tool '{}' is not available",
            call.name
        )))
    }
}

#[derive(Clone)]
pub struct ChatEngine {
    provider: Arc<dyn ModelProvider>,
    tools: Arc<dyn ToolExecutor>,
    max_steps: usize,
}

impl ChatEngine {
    pub fn new(provider: Arc<dyn ModelProvider>, tools: Arc<dyn ToolExecutor>) -> Self {
        Self {
            provider,
            tools,
            max_steps: 8,
        }
    }

    pub fn with_max_steps(mut self, max_steps: usize) -> Self {
        self.max_steps = max_steps.max(1);
        self
    }

    pub async fn run(&self, mut request: ChatRequest) -> Result<EngineStream, EngineError> {
        let mut server_instructions = Vec::new();
        if request.tools.is_empty() {
            let catalog = self.tools.list_tool_catalog().await?;
            request.tools = catalog.tools;
            server_instructions = catalog.instructions;
        }
        let provider = Arc::clone(&self.provider);
        let tools = Arc::clone(&self.tools);
        let max_steps = self.max_steps;
        let code_mode = request.code_mode;
        Ok(Box::pin(async_stream::stream! {
            let mut messages = request.messages.clone();
            let mut total_usage = Usage::default();

            for step in 0..max_steps {
                if let Err(error) = tools.begin_step(step).await {
                    yield Err(EngineError::Tool(error));
                    return;
                }
                let mut step_request = request.clone();
                let mut step_messages = mica_domain::runtime_prompt::with_runtime_context_for_mode(
                    &messages,
                    &request.tools,
                    &server_instructions,
                    code_mode,
                );
                let context_messages = tools.context_messages().await;
                let insert_at = step_messages
                    .iter()
                    .position(|message| message.role != Role::System || message.origin != MessageOrigin::Human)
                    .unwrap_or(step_messages.len());
                step_messages.splice(insert_at..insert_at, context_messages);
                step_request.messages = step_messages;
                yield Ok(EngineEvent::StepStarted {
                    step,
                    request: step_request.clone(),
                });
                let mut attempt = 0;
                let mut use_fallback = false;
                let (reasoning, text, calls, step_usage) = loop {
                    let result = if use_fallback {
                        provider.stream_chat_fallback(step_request.clone()).await
                    } else {
                        provider.stream_chat(step_request.clone()).await
                    };
                    let mut stream = match result {
                        Ok(stream) => stream,
                        Err(error) => {
                            yield Err(EngineError::Provider(error));
                            return;
                        }
                    };
                    let mut reasoning = String::new();
                    let mut text = String::new();
                    let mut calls: BTreeMap<usize, ToolCallBuilder> = BTreeMap::new();
                    let mut step_usage = Usage::default();
                    let mut retry = false;

                    while let Some(event) = stream.next().await {
                        match event {
                            Ok(mica_domain::chat::ProviderEvent::ReasoningDelta(delta)) => {
                                reasoning.push_str(&delta);
                                yield Ok(EngineEvent::ReasoningDelta(delta));
                            }
                            Ok(mica_domain::chat::ProviderEvent::TextDelta(delta)) => {
                                text.push_str(&delta);
                                yield Ok(EngineEvent::TextDelta(delta));
                            }
                            Ok(mica_domain::chat::ProviderEvent::ToolCallDelta {
                                index,
                                id,
                                name,
                                arguments_delta,
                            }) => {
                                let call = calls.entry(index).or_default();
                                if call.id.is_empty() {
                                    if let Some(id) = id.filter(|id| !id.is_empty()) {
                                        call.id = id;
                                    }
                                }
                                if call.name.is_empty() {
                                    if let Some(name) = name.filter(|name| !name.is_empty()) {
                                        call.name = name;
                                    }
                                }
                                call.arguments.push_str(&arguments_delta);
                            }
                            Ok(mica_domain::chat::ProviderEvent::Usage(usage)) => {
                                step_usage = usage;
                            }
                            Ok(mica_domain::chat::ProviderEvent::Finished { .. }) => {}
                            Err(error) => {
                                if attempt == 0
                                    && reasoning.is_empty()
                                    && text.is_empty()
                                    && calls.is_empty()
                                    && step_usage.normalized_total() == 0
                                    && is_retryable_protocol_error(&error)
                                {
                                    retry = true;
                                } else {
                                    yield Err(EngineError::Provider(error));
                                    return;
                                }
                                break;
                            }
                        }
                    }
                    if retry {
                        attempt += 1;
                        use_fallback = true;
                        continue;
                    }
                    break (reasoning, text, calls, step_usage);
                };

                let tool_calls: Vec<ToolCall> = calls
                    .into_iter()
                    .map(|(index, call)| ToolCall {
                        id: if call.id.is_empty() {
                            format!("call_{step}_{index}")
                        } else {
                            call.id
                        },
                        name: call.name,
                        arguments: if call.arguments.trim().is_empty() {
                            "{}".into()
                        } else {
                            call.arguments
                        },
                    })
                    .collect();
                let assistant = Message::assistant(text)
                    .with_reasoning(reasoning)
                    .with_tool_calls(tool_calls.clone());
                messages.push(assistant.clone());
                total_usage.merge(step_usage);
                yield Ok(EngineEvent::Usage(total_usage));
                yield Ok(EngineEvent::StepFinished {
                    message: assistant,
                    usage: step_usage,
                });

                if tool_calls.is_empty() {
                    yield Ok(EngineEvent::Finished {
                        messages,
                        usage: total_usage,
                    });
                    return;
                }

                for call in tool_calls {
                    yield Ok(EngineEvent::ToolStarted(call.clone()));
                    let result = tools.call_tool(&call).await;
                    let (output, attachments, is_error, conclude_turn) = match result {
                        Ok(output) => (
                            output.content,
                            output.attachments,
                            false,
                            output.conclude_turn,
                        ),
                        Err(error) => (format!("Tool error: {error}"), Vec::new(), true, false),
                    };
                    messages.push(
                        Message::tool(call.id.clone(), call.name.clone(), output.clone())
                            .with_attachments(attachments),
                    );
                    yield Ok(EngineEvent::ToolFinished {
                        call,
                        output,
                        is_error,
                    });
                    if conclude_turn {
                        yield Ok(EngineEvent::Finished {
                            messages,
                            usage: total_usage,
                        });
                        return;
                    }
                }
            }

            yield Err(EngineError::StepLimit(max_steps));
        }))
    }
}

fn is_retryable_protocol_error(error: &ProviderError) -> bool {
    let message = error.to_string();
    message.contains("peg-native format") || message.contains("Engine protocol predict stream")
}

#[derive(Default)]
struct ToolCallBuilder {
    id: String,
    name: String,
    arguments: String,
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use futures::stream;
    use mica_domain::chat::{ModelInfo, ProviderEvent};
    use mica_domain::config::ProviderKind;
    use serde_json::json;

    use super::*;
    use crate::providers::ProviderStream;

    struct FakeProvider {
        steps: Mutex<VecDeque<Vec<Result<ProviderEvent, ProviderError>>>>,
        requests: Mutex<Vec<ChatRequest>>,
    }

    #[async_trait]
    impl ModelProvider for FakeProvider {
        fn kind(&self) -> ProviderKind {
            ProviderKind::LmStudio
        }

        async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
            Ok(Vec::new())
        }

        async fn stream_chat(&self, request: ChatRequest) -> Result<ProviderStream, ProviderError> {
            self.requests.lock().unwrap().push(request);
            let events = self.steps.lock().unwrap().pop_front().unwrap();
            Ok(Box::pin(stream::iter(events)))
        }
    }

    #[derive(Default)]
    struct FallbackProvider {
        calls: Mutex<Vec<&'static str>>,
        requests: Mutex<Vec<ChatRequest>>,
    }

    #[async_trait]
    impl ModelProvider for FallbackProvider {
        fn kind(&self) -> ProviderKind {
            ProviderKind::LmStudio
        }

        async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
            Ok(Vec::new())
        }

        async fn stream_chat(&self, request: ChatRequest) -> Result<ProviderStream, ProviderError> {
            self.calls.lock().unwrap().push("stream");
            self.requests.lock().unwrap().push(request);
            let events: Vec<Result<ProviderEvent, ProviderError>> = vec![Err(ProviderError::new(
                "provider stream error: The model produced output that does not match the expected peg-native format",
            ))];
            Ok(Box::pin(stream::iter(events)))
        }

        async fn stream_chat_fallback(
            &self,
            request: ChatRequest,
        ) -> Result<ProviderStream, ProviderError> {
            self.calls.lock().unwrap().push("fallback");
            self.requests.lock().unwrap().push(request);
            let events: Vec<Result<ProviderEvent, ProviderError>> = vec![
                Ok(ProviderEvent::TextDelta("Fallback erfolgreich".into())),
                Ok(usage(1)),
            ];
            Ok(Box::pin(stream::iter(events)))
        }
    }

    #[derive(Default)]
    struct FakeTools {
        calls: Mutex<Vec<ToolCall>>,
    }

    #[async_trait]
    impl ToolExecutor for FakeTools {
        async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
            Ok(vec![ToolDefinition {
                name: "weather".into(),
                description: "Weather lookup".into(),
                parameters: json!({"type": "object"}),
            }])
        }

        async fn list_tool_catalog(&self) -> Result<ToolCatalog, ToolError> {
            Ok(ToolCatalog {
                tools: self.list_tools().await?,
                instructions: vec![mica_domain::chat::McpServerInstructions {
                    server: "weather".into(),
                    instructions: "Use metric units".into(),
                }],
            })
        }

        async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
            self.calls.lock().unwrap().push(call.clone());
            Ok(ToolOutput::text("sunny")
                .with_attachment(mica_domain::chat::MessageAttachment::new(
                    "image/png",
                    "aGVsbG8=",
                    Some("weather.png".into()),
                ))
                .with_programmatic_content(serde_json::json!({"blob": "raw-resource-only"})))
        }
    }

    #[derive(Default)]
    struct HookTools {
        begins: Mutex<Vec<usize>>,
        conclude: bool,
    }

    #[async_trait]
    impl ToolExecutor for HookTools {
        async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
            Ok(vec![ToolDefinition {
                name: "weather".into(),
                description: "Weather lookup".into(),
                parameters: json!({"type": "object"}),
            }])
        }

        async fn begin_step(&self, step: usize) -> Result<(), ToolError> {
            self.begins.lock().unwrap().push(step);
            Ok(())
        }

        async fn context_messages(&self) -> Vec<Message> {
            vec![Message::system("[MICA-TEST-HOOK]")]
        }

        async fn call_tool(&self, _call: &ToolCall) -> Result<ToolOutput, ToolError> {
            let output = ToolOutput::text("tool result");
            Ok(if self.conclude {
                output.conclude_turn()
            } else {
                output
            })
        }
    }

    fn usage(output: u64) -> ProviderEvent {
        ProviderEvent::Usage(Usage {
            prompt_tokens: 10,
            completion_tokens: output,
            total_tokens: 10 + output,
            ..Usage::default()
        })
    }

    #[tokio::test]
    async fn code_mode_prompt_reaches_provider_without_entering_finished_messages() {
        let provider = Arc::new(FakeProvider {
            steps: Mutex::new(VecDeque::from(vec![vec![
                Ok(ProviderEvent::TextDelta("done".into())),
                Ok(usage(1)),
            ]])),
            requests: Mutex::new(Vec::new()),
        });
        let engine = ChatEngine::new(provider.clone(), Arc::new(FakeTools::default()));
        let mut request = ChatRequest::new("model", vec![Message::user("Build and test")]);
        request.code_mode = true;
        let mut stream = engine.run(request).await.unwrap();
        let mut finished_messages = None;
        while let Some(event) = stream.next().await {
            if let EngineEvent::Finished { messages, .. } = event.unwrap() {
                finished_messages = Some(messages);
            }
        }

        let requests = provider.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let prompt = requests[0]
            .messages
            .iter()
            .find(|message| {
                message.content.starts_with(
                    mica_domain::runtime_prompt::CODE_MODE_PROMPT_MARKER,
                )
            })
            .expect("code mode prompt in provider request");
        assert!(prompt.content.contains("run_code"));
        assert!(prompt.content.contains("Code-Tests"));
        drop(requests);

        let messages = finished_messages.expect("finished messages");
        assert!(!messages.iter().any(|message| {
            message.content.starts_with(
                mica_domain::runtime_prompt::CODE_MODE_PROMPT_MARKER,
            )
        }));
    }

    #[tokio::test]
    async fn executes_tool_calls_and_continues_with_their_results() {
        let provider = Arc::new(FakeProvider {
            steps: Mutex::new(VecDeque::from(vec![
                vec![
                    Ok(ProviderEvent::ToolCallDelta {
                        index: 0,
                        id: Some("call_1".into()),
                        name: Some("weather".into()),
                        arguments_delta: "{\"city\":".into(),
                    }),
                    Ok(ProviderEvent::ToolCallDelta {
                        index: 0,
                        id: None,
                        name: None,
                        arguments_delta: "\"Paris\"}".into(),
                    }),
                    Ok(usage(2)),
                ],
                vec![
                    Ok(ProviderEvent::TextDelta("It is ".into())),
                    Ok(ProviderEvent::TextDelta("sunny.".into())),
                    Ok(usage(3)),
                ],
            ])),
            requests: Mutex::new(Vec::new()),
        });
        let tools = Arc::new(FakeTools::default());
        let engine = ChatEngine::new(provider.clone(), tools.clone());
        let request = ChatRequest::new("model", vec![Message::user("Weather?")]);
        let mut stream = engine.run(request).await.unwrap();
        let mut events = Vec::new();
        while let Some(event) = stream.next().await {
            events.push(event.unwrap());
        }

        assert_eq!(tools.calls.lock().unwrap().len(), 1);
        assert_eq!(
            tools.calls.lock().unwrap()[0].arguments,
            "{\"city\":\"Paris\"}"
        );
        let Some(EngineEvent::Finished { messages, usage }) = events.last() else {
            panic!("missing finished event: {events:?}");
        };
        assert_eq!(usage.completion_tokens, 5);
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[1].tool_calls.len(), 1);
        assert_eq!(messages[2].role, mica_domain::chat::Role::Tool);
        assert_eq!(messages[2].content, "sunny");
        assert_eq!(messages[2].attachments.len(), 1);
        assert_eq!(messages[2].attachments[0].data, "aGVsbG8=");
        assert!(messages.iter().all(|message| {
            !message.content.contains("raw-resource-only")
                && !serde_json::to_string(message)
                    .unwrap_or_default()
                    .contains("raw-resource-only")
        }));
        assert_eq!(messages[3].content, "It is sunny.");
        let requests = provider.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].tools.len(), 1);
        assert_eq!(requests[0].messages.len(), 3);
        assert_eq!(requests[1].messages.len(), 5);
        assert!(requests.iter().all(|request| {
            request.messages.iter().any(|message| {
                mica_domain::runtime_prompt::is_mcp_prompt(message)
                    && message.content.contains("Use metric units")
            })
        }));
        assert!(messages.iter().all(|message| {
            !mica_domain::runtime_prompt::is_mcp_prompt(message)
                && !mica_domain::skills::is_skill_prompt(message)
                && !message
                    .content
                    .starts_with(mica_domain::runtime_prompt::RUNTIME_PROMPT_MARKER)
        }));
        let started = events
            .iter()
            .filter_map(|event| match event {
                EngineEvent::StepStarted { request, .. } => Some(request),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(started.len(), 2);
        assert_eq!(started[0].tools.len(), 1);
        assert_eq!(started[0].messages.len(), 3);
        assert_eq!(started[1].messages.len(), 5);
    }

    #[tokio::test]
    async fn step_hooks_run_before_each_request_without_leaking_into_history() {
        let provider = Arc::new(FakeProvider {
            steps: Mutex::new(VecDeque::from(vec![
                vec![
                    Ok(ProviderEvent::ToolCallDelta {
                        index: 0,
                        id: Some("call_1".into()),
                        name: Some("weather".into()),
                        arguments_delta: "{}".into(),
                    }),
                    Ok(usage(1)),
                ],
                vec![Ok(ProviderEvent::TextDelta("done".into())), Ok(usage(1))],
            ])),
            requests: Mutex::new(Vec::new()),
        });
        let tools = Arc::new(HookTools::default());
        let engine = ChatEngine::new(provider.clone(), tools.clone());
        let mut stream = engine
            .run(ChatRequest::new("model", vec![Message::user("Hi")]))
            .await
            .unwrap();
        let mut events = Vec::new();
        while let Some(event) = stream.next().await {
            events.push(event.unwrap());
        }
        assert_eq!(&*tools.begins.lock().unwrap(), &[0, 1]);
        let requests = provider.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests.iter().all(|request| {
            request.messages.iter().any(|message| message.content == "[MICA-TEST-HOOK]")
        }));
        drop(requests);
        let Some(EngineEvent::Finished { messages, .. }) = events.last() else {
            panic!("missing finished event");
        };
        assert!(!messages.iter().any(|message| message.content == "[MICA-TEST-HOOK]"));
    }

    #[tokio::test]
    async fn context_hook_keeps_automatic_origin_as_the_last_conversation_message() {
        let provider = Arc::new(FakeProvider {
            steps: Mutex::new(VecDeque::from(vec![vec![
                Ok(ProviderEvent::TextDelta("done".into())),
                Ok(usage(1)),
            ]])),
            requests: Mutex::new(Vec::new()),
        });
        let tools = Arc::new(HookTools::default());
        let engine = ChatEngine::new(provider.clone(), tools);
        let scheduled = Message::system("Geplanter Auftrag").with_origin(MessageOrigin::Scheduled);
        let mut stream = engine
            .run(ChatRequest::new("model", vec![scheduled]))
            .await
            .unwrap();
        while let Some(event) = stream.next().await {
            event.unwrap();
        }
        let requests = provider.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].messages.last().map(|message| message.content.as_str()),
            Some("Geplanter Auftrag")
        );
        assert!(requests[0].messages[..requests[0].messages.len() - 1]
            .iter()
            .any(|message| message.content == "[MICA-TEST-HOOK]"));
    }

    #[tokio::test]
    async fn conclude_turn_finishes_after_the_tool_result_without_another_request() {
        let provider = Arc::new(FakeProvider {
            steps: Mutex::new(VecDeque::from(vec![
                vec![
                    Ok(ProviderEvent::ToolCallDelta {
                        index: 0,
                        id: Some("call_1".into()),
                        name: Some("weather".into()),
                        arguments_delta: "{}".into(),
                    }),
                    Ok(usage(1)),
                ],
                vec![Ok(ProviderEvent::TextDelta("unexpected".into()))],
            ])),
            requests: Mutex::new(Vec::new()),
        });
        let tools = Arc::new(HookTools {
            begins: Mutex::new(Vec::new()),
            conclude: true,
        });
        let engine = ChatEngine::new(provider.clone(), tools.clone());
        let mut stream = engine
            .run(ChatRequest::new("model", vec![Message::user("Hi")]))
            .await
            .unwrap();
        let mut events = Vec::new();
        while let Some(event) = stream.next().await {
            events.push(event.unwrap());
        }
        assert_eq!(provider.requests.lock().unwrap().len(), 1);
        assert_eq!(&*tools.begins.lock().unwrap(), &[0]);
        let Some(EngineEvent::Finished { messages, .. }) = events.last() else {
            panic!("missing finished event");
        };
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[2].role, Role::Tool);
        assert_eq!(messages[2].content, "tool result");
    }

    #[tokio::test]
    async fn retries_an_empty_protocol_failure_once() {
        let provider = Arc::new(FakeProvider {
            steps: Mutex::new(VecDeque::from(vec![
                vec![Err(ProviderError::new(
                    "provider stream error: The model produced output that does not match the expected peg-native format",
                ))],
                vec![
                    Ok(ProviderEvent::TextDelta("Recovered".into())),
                    Ok(usage(1)),
                ],
            ])),
            requests: Mutex::new(Vec::new()),
        });
        let engine = ChatEngine::new(provider.clone(), Arc::new(NoopTools));
        let mut stream = engine
            .run(ChatRequest::new("model", vec![Message::user("Hi")]))
            .await
            .unwrap();
        let mut events = Vec::new();
        while let Some(event) = stream.next().await {
            events.push(event);
        }

        assert_eq!(provider.requests.lock().unwrap().len(), 2);
        assert!(events.iter().all(|event| event.is_ok()));
        let Some(Ok(EngineEvent::Finished { messages, .. })) = events.last() else {
            panic!("missing finished event: {events:?}");
        };
        assert_eq!(messages[1].content, "Recovered");
    }

    #[tokio::test]
    async fn does_not_retry_after_visible_output() {
        let provider = Arc::new(FakeProvider {
            steps: Mutex::new(VecDeque::from(vec![
                vec![
                    Ok(ProviderEvent::TextDelta("partial".into())),
                    Err(ProviderError::new(
                        "provider stream error: The model produced output that does not match the expected peg-native format",
                    )),
                ],
                vec![Ok(ProviderEvent::TextDelta("unexpected".into()))],
            ])),
            requests: Mutex::new(Vec::new()),
        });
        let engine = ChatEngine::new(provider.clone(), Arc::new(NoopTools));
        let mut stream = engine
            .run(ChatRequest::new("model", vec![Message::user("Hi")]))
            .await
            .unwrap();
        let mut events = Vec::new();
        while let Some(event) = stream.next().await {
            events.push(event);
        }

        assert_eq!(provider.requests.lock().unwrap().len(), 1);
        assert!(events.iter().any(|event| event.is_err()));
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, Ok(EngineEvent::Finished { .. })))
        );
    }

    #[tokio::test]
    async fn does_not_retry_after_reasoning_output() {
        let provider = Arc::new(FakeProvider {
            steps: Mutex::new(VecDeque::from(vec![
                vec![
                    Ok(ProviderEvent::ReasoningDelta("visible thinking".into())),
                    Err(ProviderError::new(
                        "provider stream error: The model produced output that does not match the expected peg-native format",
                    )),
                ],
                vec![Ok(ProviderEvent::TextDelta("unexpected".into()))],
            ])),
            requests: Mutex::new(Vec::new()),
        });
        let engine = ChatEngine::new(provider.clone(), Arc::new(NoopTools));
        let mut stream = engine
            .run(ChatRequest::new("model", vec![Message::user("Hi")]))
            .await
            .unwrap();
        let mut events = Vec::new();
        while let Some(event) = stream.next().await {
            events.push(event);
        }

        assert_eq!(provider.requests.lock().unwrap().len(), 1);
        assert!(events.iter().any(|event| event.is_err()));
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, Ok(EngineEvent::Finished { .. })))
        );
    }

    #[tokio::test]
    async fn uses_exactly_one_fallback_and_keeps_runtime_prompt_out_of_session() {
        let provider = Arc::new(FallbackProvider::default());
        let engine = ChatEngine::new(provider.clone(), Arc::new(NoopTools));
        let mut stream = engine
            .run(ChatRequest::new("model", vec![Message::user("Hi")]))
            .await
            .unwrap();
        let mut events = Vec::new();
        while let Some(event) = stream.next().await {
            events.push(event.unwrap());
        }

        assert_eq!(
            provider.calls.lock().unwrap().as_slice(),
            ["stream", "fallback"]
        );
        let requests = provider.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        for request in requests.iter() {
            assert_eq!(request.messages.len(), 2);
            assert!(request.messages[0]
                .content
                .starts_with(mica_domain::runtime_prompt::RUNTIME_PROMPT_MARKER));
        }
        drop(requests);

        let Some(EngineEvent::Finished { messages, .. }) = events.last() else {
            panic!("missing finished event: {events:?}");
        };
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, mica_domain::chat::Role::User);
        assert_eq!(messages[1].content, "Fallback erfolgreich");
        assert!(messages.iter().all(|message| {
            !message
                .content
                .starts_with(mica_domain::runtime_prompt::RUNTIME_PROMPT_MARKER)
        }));
    }

    #[tokio::test]
    async fn returns_reasoning_separately_and_persists_it_on_the_message() {
        let provider = Arc::new(FakeProvider {
            steps: Mutex::new(VecDeque::from(vec![vec![
                Ok(ProviderEvent::ReasoningDelta("Think".into())),
                Ok(ProviderEvent::TextDelta("Hello".into())),
                Ok(usage(1)),
            ]])),
            requests: Mutex::new(Vec::new()),
        });
        let engine = ChatEngine::new(provider, Arc::new(NoopTools));
        let mut stream = engine
            .run(ChatRequest::new("model", vec![Message::user("Hi")]))
            .await
            .unwrap();
        let mut finished = None;
        let mut streamed_reasoning = String::new();
        while let Some(event) = stream.next().await {
            match event.unwrap() {
                EngineEvent::ReasoningDelta(delta) => streamed_reasoning.push_str(&delta),
                EngineEvent::Finished { messages, .. } => finished = Some(messages),
                _ => {}
            }
        }
        let messages = finished.unwrap();
        assert_eq!(streamed_reasoning, "Think");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1].content, "Hello");
        assert_eq!(messages[1].reasoning.as_deref(), Some("Think"));
    }
}
