use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

use crate::chat::ChatRequest;

const DEFAULT_HISTORY_PER_MODEL: usize = 24;

#[derive(Debug, Clone)]
struct CacheEntry {
    prompt: String,
    tokens: u64,
}

#[derive(Debug, Clone)]
pub struct CacheTracker {
    history_per_model: usize,
    models: HashMap<String, VecDeque<CacheEntry>>,
}

impl Default for CacheTracker {
    fn default() -> Self {
        Self {
            history_per_model: DEFAULT_HISTORY_PER_MODEL,
            models: HashMap::new(),
        }
    }
}

impl CacheTracker {
    pub fn with_history_per_model(history_per_model: usize) -> Self {
        Self {
            history_per_model: history_per_model.max(1),
            models: HashMap::new(),
        }
    }

    pub fn estimate_and_remember(&mut self, model: &str, prompt: &str, prompt_tokens: u64) -> u64 {
        let cached = self.estimate(model, prompt, prompt_tokens);
        self.remember(model, prompt, prompt_tokens);
        cached
    }

    pub fn estimate(&self, model: &str, prompt: &str, prompt_tokens: u64) -> u64 {
        if prompt.is_empty() || prompt_tokens == 0 {
            return 0;
        }
        let Some(entries) = self.models.get(model) else {
            return 0;
        };
        let mut best: Option<(&CacheEntry, usize)> = None;
        for entry in entries {
            let common = common_prefix_length(prompt.as_bytes(), entry.prompt.as_bytes());
            if common > 0 && best.is_none_or(|(_, best_common)| common > best_common) {
                best = Some((entry, common));
            }
        }
        let Some((entry, common)) = best else {
            return 0;
        };
        let estimated = if prompt.starts_with(&entry.prompt) {
            entry.tokens
        } else if entry.prompt.is_empty() {
            0
        } else {
            ((common as u128 * entry.tokens as u128) / entry.prompt.len() as u128) as u64
        };
        estimated.min(prompt_tokens.saturating_sub(1))
    }

    pub fn remember(&mut self, model: &str, prompt: &str, prompt_tokens: u64) {
        if prompt.is_empty() || prompt_tokens == 0 {
            return;
        }
        let entries = self.models.entry(model.to_string()).or_default();
        if let Some(existing) = entries.iter_mut().find(|entry| entry.prompt == prompt) {
            existing.tokens = prompt_tokens;
            return;
        }
        entries.push_back(CacheEntry {
            prompt: prompt.to_string(),
            tokens: prompt_tokens,
        });
        while entries.len() > self.history_per_model {
            entries.pop_front();
        }
    }

    pub fn reset_model(&mut self, model: &str) {
        self.models.remove(model);
    }

    pub fn clear(&mut self) {
        self.models.clear();
    }

    pub fn retain_loaded_models<'a>(&mut self, loaded: impl IntoIterator<Item = &'a str>) {
        let loaded: Vec<String> = loaded.into_iter().map(str::to_string).collect();
        self.models.retain(|model, _| loaded.contains(model));
    }

    pub fn tracked_models(&self) -> usize {
        self.models.len()
    }
}

pub fn canonical_prompt(request: &ChatRequest) -> String {
    let mut parts = Vec::new();
    if !request.reasoning_effort.is_auto() {
        parts.push(format!("EFFORT:{}", request.reasoning_effort.as_str()));
    }
    if !request.tools.is_empty() {
        let tools = request
            .tools
            .iter()
            .map(|tool| {
                serde_json::json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.parameters,
                    }
                })
            })
            .collect::<Vec<_>>();
        parts.push(format!("TOOLS:{}", serde_json::to_string(&tools).unwrap_or_default()));
    }
    for message in &request.messages {
        let mut value = format!("MSG:{}:{}", message.role.as_str(), message.content);
        if !message.tool_calls.is_empty() {
            value.push_str("\nCALLS:");
            value.push_str(&serde_json::to_string(&message.tool_calls).unwrap_or_default());
        }
        if let Some(call_id) = &message.tool_call_id {
            value.push_str("\nCALLID:");
            value.push_str(call_id);
        }
        if let Some(name) = &message.name {
            value.push_str("\nNAME:");
            value.push_str(name);
        }
        if !message.attachments.is_empty() {
            let fingerprints = message
                .attachments
                .iter()
                .map(|attachment| {
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    attachment.mime_type.hash(&mut hasher);
                    attachment.name.hash(&mut hasher);
                    attachment.data.hash(&mut hasher);
                    serde_json::json!({
                        "mime_type": attachment.mime_type,
                        "name": attachment.name,
                        "bytes": attachment.data.len(),
                        "hash": hasher.finish(),
                    })
                })
                .collect::<Vec<_>>();
            value.push_str("\nATTACHMENTS:");
            value.push_str(&serde_json::to_string(&fingerprints).unwrap_or_default());
        }
        parts.push(value);
    }
    parts.join("\n")
}

fn common_prefix_length(left: &[u8], right: &[u8]) -> usize {
    left.iter()
        .zip(right)
        .take_while(|(a, b)| a == b)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::Message;

    #[test]
    fn estimates_prefix_and_extended_prompt_like_the_reference_proxy() {
        let mut tracker = CacheTracker::default();
        assert_eq!(tracker.estimate_and_remember("m", "system\nuser\nhello", 100), 0);
        assert_eq!(tracker.estimate("m", "system\nuser\nhello", 100), 99);
        assert_eq!(tracker.estimate("m", "system\nuser\nhello\nworld", 120), 100);
        assert_eq!(tracker.estimate("m", "system\nuser\nhallo", 100), 76);
    }

    #[test]
    fn history_is_isolated_by_model_and_reset() {
        let mut tracker = CacheTracker::default();
        tracker.remember("a", "same prompt", 50);
        assert_eq!(tracker.estimate("b", "same prompt", 50), 0);
        assert_eq!(tracker.estimate("a", "same prompt", 50), 49);
        tracker.reset_model("a");
        assert_eq!(tracker.estimate("a", "same prompt", 50), 0);
    }

    #[test]
    fn history_is_bounded() {
        let mut tracker = CacheTracker::with_history_per_model(2);
        tracker.remember("m", "one", 10);
        tracker.remember("m", "two", 20);
        tracker.remember("m", "three", 30);
        assert_eq!(tracker.estimate("m", "one", 10), 0);
        assert_eq!(tracker.estimate("m", "three", 30), 29);
    }

    #[test]
    fn canonical_prompt_contains_tools_messages_and_tool_correlation() {
        let mut request = ChatRequest::new("m", vec![Message::user("hello")]);
        request.tools.push(crate::chat::ToolDefinition {
            name: "web_search".into(),
            description: "Search".into(),
            parameters: serde_json::json!({"type": "object"}),
        });
        let prompt = canonical_prompt(&request);
        assert!(prompt.starts_with("TOOLS:"));
        assert!(prompt.contains("MSG:user:hello"));
        assert!(prompt.contains("web_search"));
        request.reasoning_effort = crate::chat::ReasoningEffort::Max;
        assert!(canonical_prompt(&request).starts_with("EFFORT:max\nTOOLS:"));
    }
}
