use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::usage::{Pricing, Usage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageAttachment {
    pub mime_type: String,
    /// Base64-encoded bytes without a data-URL prefix.
    pub data: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl MessageAttachment {
    pub fn new(
        mime_type: impl Into<String>,
        data: impl Into<String>,
        name: Option<String>,
    ) -> Self {
        Self {
            mime_type: mime_type.into(),
            data: data.into(),
            name,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolOutput {
    pub content: String,
    pub attachments: Vec<MessageAttachment>,
    /// Raw result returned only to nested programmatic callers, never to model history.
    pub programmatic_content: Option<Value>,
    /// Finish the current turn after this tool result has been added to history.
    pub conclude_turn: bool,
}

impl ToolOutput {
    pub fn text(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            attachments: Vec::new(),
            programmatic_content: None,
            conclude_turn: false,
        }
    }

    pub fn with_attachment(mut self, attachment: MessageAttachment) -> Self {
        self.attachments.push(attachment);
        self
    }

    pub fn with_programmatic_content(mut self, content: Value) -> Self {
        self.programmatic_content = Some(content);
        self
    }

    pub fn conclude_turn(mut self) -> Self {
        self.conclude_turn = true;
        self
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageOrigin {
    #[default]
    Human,
    GoalContinuation,
    Scheduled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<MessageAttachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub origin: MessageOrigin,
}

impl Message {
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            reasoning: None,
            tool_calls: Vec::new(),
            tool_call_id: None,
            name: None,
            attachments: Vec::new(),
            created_at: Some(Utc::now()),
            origin: MessageOrigin::Human,
        }
    }

    pub fn system(content: impl Into<String>) -> Self {
        Self::new(Role::System, content)
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self::new(Role::User, content)
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self::new(Role::Assistant, content)
    }

    pub fn tool(call_id: impl Into<String>, name: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: Role::Tool,
            content: content.into(),
            reasoning: None,
            tool_calls: Vec::new(),
            tool_call_id: Some(call_id.into()),
            name: Some(name.into()),
            attachments: Vec::new(),
            created_at: Some(Utc::now()),
            origin: MessageOrigin::Human,
        }
    }

    pub fn with_origin(mut self, origin: MessageOrigin) -> Self {
        self.origin = origin;
        self
    }

    pub fn with_reasoning(mut self, reasoning: String) -> Self {
        if !reasoning.trim().is_empty() {
            self.reasoning = Some(reasoning);
        }
        self
    }

    pub fn with_tool_calls(mut self, tool_calls: Vec<ToolCall>) -> Self {
        self.tool_calls = tool_calls;
        self
    }

    pub fn with_attachments(mut self, attachments: Vec<MessageAttachment>) -> Self {
        self.attachments = attachments;
        self
    }
}

impl PartialEq for Message {
    fn eq(&self, other: &Self) -> bool {
        self.role == other.role
            && self.content == other.content
            && self.reasoning == other.reasoning
            && self.tool_calls == other.tool_calls
            && self.tool_call_id == other.tool_call_id
            && self.name == other.name
            && self.attachments == other.attachments
            && self.origin == other.origin
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerInstructions {
    pub server: String,
    pub instructions: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolCatalog {
    pub tools: Vec<ToolDefinition>,
    pub instructions: Vec<McpServerInstructions>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningEffort {
    #[default]
    Auto,
    None,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl ReasoningEffort {
    pub const SLIDER_STEPS: u8 = 7;

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::None => "none",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::None => "Aus",
            Self::Minimal => "Minimal",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::XHigh => "XHigh",
            Self::Max => "Max",
        }
    }

    pub fn is_auto(&self) -> bool {
        *self == Self::Auto
    }

    pub fn slider_value(self) -> f32 {
        match self {
            Self::Auto => 0.0,
            Self::None => 1.0,
            Self::Minimal => 2.0,
            Self::Low => 3.0,
            Self::Medium => 4.0,
            Self::High => 5.0,
            Self::XHigh => 6.0,
            Self::Max => 7.0,
        }
    }

    pub fn from_slider(value: f32) -> Self {
        match value.round().clamp(0.0, Self::SLIDER_STEPS as f32) as u8 {
            0 => Self::Auto,
            1 => Self::None,
            2 => Self::Minimal,
            3 => Self::Low,
            4 => Self::Medium,
            5 => Self::High,
            6 => Self::XHigh,
            _ => Self::Max,
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ToolDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "ReasoningEffort::is_auto")]
    pub reasoning_effort: ReasoningEffort,
    #[serde(default, skip_serializing_if = "is_false")]
    pub code_mode: bool,
}

impl ChatRequest {
    pub fn new(model: impl Into<String>, messages: Vec<Message>) -> Self {
        Self {
            model: model.into(),
            messages,
            tools: Vec::new(),
            temperature: None,
            max_tokens: None,
            reasoning_effort: ReasoningEffort::Auto,
            code_mode: false,
        }
    }

    pub fn with_tools(mut self, tools: Vec<ToolDefinition>) -> Self {
        self.tools = tools;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub context_window: Option<u32>,
    #[serde(default)]
    pub max_output_tokens: Option<u32>,
    #[serde(default)]
    pub pricing: Option<Pricing>,
    #[serde(default)]
    pub loaded: bool,
    #[serde(default)]
    pub loaded_context_length: Option<u32>,
    #[serde(default)]
    pub instance_id: Option<String>,
}

impl ModelInfo {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        let id = id.into();
        Self {
            name: name.into(),
            id,
            context_window: None,
            max_output_tokens: None,
            pricing: None,
            loaded: false,
            loaded_context_length: None,
            instance_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ProviderEvent {
    ReasoningDelta(String),
    TextDelta(String),
    ToolCallDelta {
        index: usize,
        id: Option<String>,
        name: Option<String>,
        arguments_delta: String,
    },
    Usage(Usage),
    Finished {
        finish_reason: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reasoning_is_optional_and_round_trips() {
        let legacy: Message = serde_json::from_value(json!({
            "role": "assistant",
            "content": "Alt"
        }))
        .unwrap();
        assert_eq!(legacy.reasoning, None);

        let message = Message::assistant("Antwort").with_reasoning("Denken".into());
        let serialized = serde_json::to_value(&message).unwrap();
        assert_eq!(serialized["reasoning"], "Denken");
        let decoded: Message = serde_json::from_value(serialized).unwrap();
        assert_eq!(decoded.reasoning.as_deref(), Some("Denken"));
        assert!(decoded.attachments.is_empty());
    }

    #[test]
    fn reasoning_effort_is_backward_compatible_and_maps_to_slider_steps() {
        for effort in [
            ReasoningEffort::Auto,
            ReasoningEffort::None,
            ReasoningEffort::Minimal,
            ReasoningEffort::Low,
            ReasoningEffort::Medium,
            ReasoningEffort::High,
            ReasoningEffort::XHigh,
            ReasoningEffort::Max,
        ] {
            assert_eq!(ReasoningEffort::from_slider(effort.slider_value()), effort);
        }
        assert_eq!(ReasoningEffort::from_slider(-4.0), ReasoningEffort::Auto);
        assert_eq!(ReasoningEffort::from_slider(99.0), ReasoningEffort::Max);

        let mut request = ChatRequest::new("model", Vec::new());
        assert!(serde_json::to_value(&request)
            .unwrap()
            .get("reasoning_effort")
            .is_none());
        request.reasoning_effort = ReasoningEffort::Max;
        assert_eq!(
            serde_json::to_value(&request).unwrap()["reasoning_effort"],
            "max"
        );
        let legacy: ChatRequest =
            serde_json::from_value(json!({"model": "model", "messages": []})).unwrap();
        assert_eq!(legacy.reasoning_effort, ReasoningEffort::Auto);
    }

    #[test]
    fn code_mode_is_optional_and_not_serialized_when_disabled() {
        let mut request = ChatRequest::new("model", Vec::new());
        assert!(!request.code_mode);
        assert!(serde_json::to_value(&request)
            .unwrap()
            .get("code_mode")
            .is_none());
        request.code_mode = true;
        assert_eq!(serde_json::to_value(&request).unwrap()["code_mode"], true);

        let legacy: ChatRequest =
            serde_json::from_value(json!({"model": "model", "messages": []})).unwrap();
        assert!(!legacy.code_mode);
    }

    #[test]
    fn attachments_round_trip_without_changing_legacy_messages() {
        let message = Message::tool("call-1", "pdf_render", "page")
            .with_attachments(vec![MessageAttachment::new(
                "image/png",
                "aGVsbG8=",
                Some("page-1.png".into()),
            )]);
        let serialized = serde_json::to_value(&message).unwrap();
        assert_eq!(serialized["attachments"][0]["data"], "aGVsbG8=");
        let decoded: Message = serde_json::from_value(serialized).unwrap();
        assert_eq!(decoded.attachments.len(), 1);
        assert_eq!(decoded.attachments[0].mime_type, "image/png");
        assert_eq!(decoded.tool_call_id.as_deref(), Some("call-1"));
    }
}
