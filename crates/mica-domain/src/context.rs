use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::chat::{ChatRequest, Message, Role, ToolDefinition};
use crate::runtime_prompt::is_mcp_prompt;
use crate::skills::is_skill_prompt;
use crate::usage::{Usage, estimate_tokens};

pub const MAX_CONTEXT_HISTORY: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextCategoryKind {
    ToolCatalog,
    Agents,
    Skills,
    McpInstructions,
    System,
}

impl ContextCategoryKind {
    pub const ALL: [Self; 5] = [
        Self::ToolCatalog,
        Self::Agents,
        Self::Skills,
        Self::McpInstructions,
        Self::System,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ToolCatalog => "Tool-Katalog",
            Self::Agents => "AGENTS.md",
            Self::Skills => "Skills",
            Self::McpInstructions => "MCP-Anweisungen",
            Self::System => "System",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextCategory {
    pub kind: ContextCategoryKind,
    pub tokens: u64,
    pub estimated: bool,
    pub loaded: bool,
}

impl ContextCategory {
    fn empty(kind: ContextCategoryKind) -> Self {
        Self {
            kind,
            tokens: 0,
            estimated: true,
            loaded: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextSnapshot {
    pub step: usize,
    pub recorded_at: DateTime<Utc>,
    #[serde(default)]
    pub categories: Vec<ContextCategory>,
    #[serde(default)]
    pub message_count: usize,
    #[serde(default)]
    pub message_tokens: u64,
    #[serde(default)]
    pub local_total_tokens: u64,
    #[serde(default)]
    pub usage: Option<Usage>,
}

impl ContextSnapshot {
    pub fn from_request(step: usize, request: &ChatRequest) -> Self {
        Self::build(step, &request.messages, &request.tools)
    }

    pub fn from_messages(step: usize, messages: &[Message]) -> Self {
        Self::build(step, messages, &[])
    }

    fn build(step: usize, messages: &[Message], tools: &[ToolDefinition]) -> Self {
        let mut snapshot = Self {
            step,
            recorded_at: Utc::now(),
            categories: ContextCategoryKind::ALL
                .into_iter()
                .map(ContextCategory::empty)
                .collect(),
            message_count: 0,
            message_tokens: 0,
            local_total_tokens: 0,
            usage: None,
        };
        if let Some(category) = snapshot.category_mut(ContextCategoryKind::ToolCatalog) {
            category.loaded = !tools.is_empty();
            if category.loaded {
                let tool_source = serde_json::to_string(tools).unwrap_or_default();
                category.tokens = estimate_tokens(&tool_source);
            }
        }
        snapshot.refresh_messages(messages);
        snapshot
    }

    pub fn refresh_messages(&mut self, messages: &[Message]) {
        for kind in [
            ContextCategoryKind::System,
            ContextCategoryKind::Skills,
            ContextCategoryKind::McpInstructions,
            ContextCategoryKind::Agents,
        ] {
            if let Some(category) = self.category_mut(kind) {
                *category = ContextCategory::empty(kind);
            }
        }
        for message in messages
            .iter()
            .filter(|message| message.role == Role::System)
        {
            let kind = if is_skill_prompt(message) {
                ContextCategoryKind::Skills
            } else if is_mcp_prompt(message) {
                ContextCategoryKind::McpInstructions
            } else {
                ContextCategoryKind::System
            };
            if let Some(category) = self.category_mut(kind) {
                category.tokens = category
                    .tokens
                    .saturating_add(estimate_tokens(&message.content));
                category.loaded = true;
                category.estimated = true;
            }
        }

        self.refresh_conversation_messages(messages);
    }

    pub fn refresh_conversation_messages(&mut self, messages: &[Message]) {
        self.message_count = messages
            .iter()
            .filter(|message| message.role != Role::System)
            .count();
        self.message_tokens = messages
            .iter()
            .filter(|message| message.role != Role::System)
            .fold(0u64, |total, message| {
                total.saturating_add(estimate_message(message))
            });
        self.recompute_local_total();
    }

    pub fn set_usage(&mut self, usage: Usage) {
        if usage.normalized_total() > 0 {
            self.usage = Some(usage);
        }
    }

    pub fn category(&self, kind: ContextCategoryKind) -> Option<&ContextCategory> {
        self.categories
            .iter()
            .find(|category| category.kind == kind)
    }

    pub fn category_mut(&mut self, kind: ContextCategoryKind) -> Option<&mut ContextCategory> {
        self.categories
            .iter_mut()
            .find(|category| category.kind == kind)
    }

    pub fn setup_tokens(&self) -> u64 {
        self.categories.iter().fold(0u64, |total, category| {
            total.saturating_add(category.tokens)
        })
    }

    pub fn total_tokens(&self) -> u64 {
        self.usage
            .map(|usage| usage.context_tokens())
            .unwrap_or(self.local_total_tokens)
    }

    pub fn total_estimated(&self) -> bool {
        self.usage.is_none()
    }

    pub fn cache_hit_rate(&self) -> Option<f64> {
        self.usage.and_then(|usage| usage.cache_hit_rate())
    }

    fn recompute_local_total(&mut self) {
        self.local_total_tokens = self.setup_tokens().saturating_add(self.message_tokens);
    }
}

fn estimate_message(message: &Message) -> u64 {
    let mut tokens = estimate_tokens(&message.content);
    if let Some(reasoning) = &message.reasoning {
        tokens = tokens.saturating_add(estimate_tokens(reasoning));
    }
    if let Some(name) = &message.name {
        tokens = tokens.saturating_add(estimate_tokens(name));
    }
    for call in &message.tool_calls {
        tokens = tokens
            .saturating_add(estimate_tokens(&call.name))
            .saturating_add(estimate_tokens(&call.arguments));
    }
    tokens
}

pub fn format_tokens_compact(tokens: u64) -> String {
    format_tokens(tokens, false)
}

pub fn format_tokens_detail(tokens: u64) -> String {
    format_tokens(tokens, true)
}

fn format_tokens(tokens: u64, detail: bool) -> String {
    if tokens >= 1_000_000 {
        let value = tokens as f64 / 1_000_000.0;
        return format!("{}M", trimmed_decimal(value, 2));
    }
    if tokens >= 1_000 {
        let value = tokens as f64 / 1_000.0;
        if value < 10.0 {
            if detail {
                return format!("{value:.1}k");
            }
            return format!("{}k", trimmed_decimal(value, 1));
        }
        return format!("{value:.0}k");
    }
    tokens.to_string()
}

fn trimmed_decimal(value: f64, precision: usize) -> String {
    format!("{value:.precision$}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

pub fn format_usd(value: f64) -> String {
    let value = value.max(0.0);
    let precision = if value > 0.0 && value < 0.01 { 4 } else { 2 };
    format!("${:.*}", precision, value).replace('.', ",")
}

pub fn format_percent(fraction: f64) -> String {
    if !fraction.is_finite() || fraction <= 0.0 {
        return "0%".into();
    }
    if fraction < 0.001 {
        return "<0.1%".into();
    }
    format!("{:.0}%", fraction * 100.0)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn request() -> ChatRequest {
        ChatRequest::new(
            "model",
            vec![Message::system("System prompt"), Message::user("Hello")],
        )
        .with_tools(vec![ToolDefinition {
            name: "weather".into(),
            description: "Weather lookup".into(),
            parameters: json!({"type": "object"}),
        }])
    }

    #[test]
    fn snapshot_separates_local_estimates_from_provider_usage() {
        let mut snapshot = ContextSnapshot::from_request(0, &request());
        let tool = snapshot
            .category(ContextCategoryKind::ToolCatalog)
            .unwrap();
        assert!(tool.loaded && tool.estimated && tool.tokens > 0);
        assert!(snapshot.category(ContextCategoryKind::System).unwrap().loaded);
        assert!(!snapshot.category(ContextCategoryKind::Agents).unwrap().loaded);
        assert!(!snapshot.category(ContextCategoryKind::Skills).unwrap().loaded);
        assert!(
            !snapshot
                .category(ContextCategoryKind::McpInstructions)
                .unwrap()
                .loaded
        );
        assert_eq!(snapshot.message_count, 1);
        assert!(snapshot.message_tokens > 0);
        assert!(snapshot.total_estimated());
        assert_eq!(
            snapshot.local_total_tokens,
            snapshot.setup_tokens() + snapshot.message_tokens
        );

        let local_total = snapshot.local_total_tokens;
        snapshot.set_usage(Usage {
            prompt_tokens: 100,
            completion_tokens: 20,
            total_tokens: 120,
            cached_tokens: 25,
            ..Usage::default()
        });
        assert_eq!(snapshot.total_tokens(), 120);
        assert!(!snapshot.total_estimated());
        assert_eq!(snapshot.cache_hit_rate(), Some(0.25));
        assert_eq!(snapshot.local_total_tokens, local_total);
    }

    #[test]
    fn refreshing_messages_preserves_the_tool_catalog() {
        let mut snapshot = ContextSnapshot::from_request(0, &request());
        let tool_tokens = snapshot
            .category(ContextCategoryKind::ToolCatalog)
            .unwrap()
            .tokens;
        snapshot.refresh_messages(&[
            Message::system("System prompt"),
            Message::user("Hello"),
            Message::assistant("Hi"),
        ]);
        assert_eq!(snapshot.message_count, 2);
        assert_eq!(
            snapshot
                .category(ContextCategoryKind::ToolCatalog)
                .unwrap()
                .tokens,
            tool_tokens
        );
    }

    #[test]
    fn empty_request_has_no_phantom_tool_tokens() {
        let snapshot = ContextSnapshot::from_messages(0, &[]);
        let tool = snapshot
            .category(ContextCategoryKind::ToolCatalog)
            .unwrap();
        assert!(!tool.loaded);
        assert_eq!(tool.tokens, 0);
        assert_eq!(snapshot.setup_tokens(), 0);
        assert_eq!(snapshot.total_tokens(), 0);
    }

    #[test]
    fn harness_messages_are_counted_in_their_own_categories() {
        let messages = vec![
            Message::system(format!(
                "{}\ncore",
                crate::runtime_prompt::RUNTIME_PROMPT_MARKER
            )),
            Message::system(format!(
                "{}\nmcp",
                crate::runtime_prompt::MCP_INSTRUCTIONS_MARKER
            )),
            crate::skills::skill_system_message(&crate::skills::BUILTIN_SKILLS[1]),
            Message::user("Hello"),
        ];
        let expected_tokens = messages
            .iter()
            .filter(|message| message.role == Role::System)
            .fold(0u64, |total, message| {
                total.saturating_add(estimate_tokens(&message.content))
            });
        let mut snapshot = ContextSnapshot::from_messages(0, &messages);
        assert!(snapshot.category(ContextCategoryKind::System).unwrap().loaded);
        assert!(snapshot.category(ContextCategoryKind::Skills).unwrap().loaded);
        assert!(
            snapshot
                .category(ContextCategoryKind::McpInstructions)
                .unwrap()
                .loaded
        );
        assert!(!snapshot.category(ContextCategoryKind::Agents).unwrap().loaded);
        assert_eq!(snapshot.setup_tokens(), expected_tokens);

        snapshot.refresh_messages(&[Message::user("New request")]);
        assert!(!snapshot.category(ContextCategoryKind::System).unwrap().loaded);
        assert!(!snapshot.category(ContextCategoryKind::Skills).unwrap().loaded);
        assert!(
            !snapshot
                .category(ContextCategoryKind::McpInstructions)
                .unwrap()
                .loaded
        );
        assert_eq!(snapshot.setup_tokens(), 0);
    }

    #[test]
    fn conversation_refresh_preserves_harness_setup_categories() {
        let messages = vec![
            Message::system(format!(
                "{}\ncore",
                crate::runtime_prompt::RUNTIME_PROMPT_MARKER
            )),
            Message::system(format!(
                "{}\nmcp",
                crate::runtime_prompt::MCP_INSTRUCTIONS_MARKER
            )),
            crate::skills::skill_system_message(&crate::skills::BUILTIN_SKILLS[1]),
            Message::user("Hello"),
        ];
        let mut snapshot = ContextSnapshot::from_messages(0, &messages);
        let setup_tokens = snapshot.setup_tokens();
        snapshot.refresh_conversation_messages(&[
            Message::user("New request"),
            Message::assistant("Answer"),
        ]);
        assert_eq!(snapshot.message_count, 2);
        assert_eq!(snapshot.setup_tokens(), setup_tokens);
        assert!(snapshot.category(ContextCategoryKind::System).unwrap().loaded);
        assert!(snapshot.category(ContextCategoryKind::Skills).unwrap().loaded);
        assert!(
            snapshot
                .category(ContextCategoryKind::McpInstructions)
                .unwrap()
                .loaded
        );
    }

    #[test]
    fn reasoning_tokens_are_included_in_the_local_context_total() {
        let plain = ContextSnapshot::from_messages(0, &[Message::assistant("Answer")]);
        let reasoning = "A substantially longer reasoning trace";
        let with_reasoning = ContextSnapshot::from_messages(
            0,
            &[Message::assistant("Answer").with_reasoning(reasoning.into())],
        );
        assert_eq!(
            with_reasoning.message_tokens,
            plain
                .message_tokens
                .saturating_add(estimate_tokens(reasoning))
        );
    }

    #[test]
    fn compact_formatting_matches_the_reference() {
        assert_eq!(format_tokens_compact(12_000), "12k");
        assert_eq!(format_tokens_detail(6_000), "6.0k");
        assert_eq!(format_tokens_detail(3_300), "3.3k");
        assert_eq!(format_tokens_compact(1_050_000), "1.05M");
        assert_eq!(format_tokens_detail(872), "872");
        assert_eq!(format_usd(0.0), "$0,00");
        assert_eq!(format_usd(0.001_234), "$0,0012");
        assert_eq!(format_percent(0.0005), "<0.1%");
        assert_eq!(format_percent(0.51), "51%");
    }
}
