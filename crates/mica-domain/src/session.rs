use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::chat::{Message, ReasoningEffort};
use crate::config::ProviderKind;
use crate::context::{ContextSnapshot, MAX_CONTEXT_HISTORY};
use crate::usage::{Pricing, Usage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerMetric {
    pub message_index: usize,
    pub output_tokens: u64,
    pub duration_ms: u64,
}

impl AnswerMetric {
    pub fn tokens_per_second(self) -> f64 {
        if self.duration_ms == 0 {
            0.0
        } else {
            self.output_tokens as f64 * 1_000.0 / self.duration_ms as f64
        }
    }
}

fn legacy_cost_is_complete() -> bool {
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
    Pending,
    InProgress,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoItem {
    pub content: String,
    pub status: TodoStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentedFile {
    pub path: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalStatus {
    Active,
    Paused,
    Complete,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub id: Uuid,
    pub objective: String,
    pub max_goal_rounds: u32,
    pub revision: u64,
    pub status: GoalStatus,
    pub rounds: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Goal {
    pub fn record_round(&mut self) {
        self.rounds = self.rounds.saturating_add(1);
        self.updated_at = Utc::now();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: Uuid,
    pub title: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub provider: ProviderKind,
    pub model: String,
    #[serde(default, skip_serializing_if = "ReasoningEffort::is_auto")]
    pub reasoning_effort: ReasoningEffort,
    pub messages: Vec<Message>,
    #[serde(default)]
    pub usage: Usage,
    #[serde(default)]
    pub context_usage: Usage,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context_history: Vec<ContextSnapshot>,
    #[serde(default)]
    pub estimated_cost_usd: f64,
    #[serde(default = "legacy_cost_is_complete")]
    pub cost_is_complete: bool,
    #[serde(default)]
    pub answer_metrics: Vec<AnswerMetric>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub todos: Vec<TodoItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presentations: Vec<PresentedFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<Goal>,
    #[serde(default)]
    pub plan_mode: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_root: Option<PathBuf>,
    #[serde(default)]
    pub code_mode: bool,
}

impl Session {
    pub fn new(provider: ProviderKind, model: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            title: "Neuer Chat".into(),
            created_at: now,
            updated_at: now,
            provider,
            model: model.into(),
            reasoning_effort: ReasoningEffort::Auto,
            messages: Vec::new(),
            usage: Usage::default(),
            context_usage: Usage::default(),
            context_history: Vec::new(),
            estimated_cost_usd: 0.0,
            cost_is_complete: true,
            answer_metrics: Vec::new(),
            todos: Vec::new(),
            presentations: Vec::new(),
            goal: None,
            plan_mode: false,
            project_root: None,
            code_mode: false,
        }
    }

    pub fn touch(&mut self) {
        self.updated_at = Utc::now();
    }

    pub fn record_context_history(&mut self, snapshots: Vec<ContextSnapshot>) {
        self.context_history.extend(snapshots);
        let excess = self
            .context_history
            .len()
            .saturating_sub(MAX_CONTEXT_HISTORY);
        if excess > 0 {
            drop(self.context_history.drain(..excess));
        }
    }

    pub fn record_cost(
        &mut self,
        provider: ProviderKind,
        pricing: Option<Pricing>,
        usage: Usage,
    ) {
        if usage.normalized_total() == 0 {
            return;
        }
        let pricing = if provider == ProviderKind::LmStudio {
            Some(Pricing::default())
        } else {
            pricing
        };
        if let Some(pricing) = pricing {
            self.estimated_cost_usd += pricing.estimate_cost(usage);
        } else {
            self.cost_is_complete = false;
        }
    }

    pub fn ensure_title_from_first_message(&mut self) {
        if self.title != "Neuer Chat" {
            return;
        }
        if let Some(message) = self.messages.iter().find(|message| message.role == crate::chat::Role::User) {
            let title = message.content.split_whitespace().take(8).collect::<Vec<_>>().join(" ");
            if !title.is_empty() {
                self.title = title.chars().take(64).collect();
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct SessionStore {
    root: PathBuf,
}

impl SessionStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn create(&self, provider: ProviderKind, model: impl Into<String>) -> Result<Session, SessionError> {
        let session = Session::new(provider, model);
        self.save(&session)?;
        Ok(session)
    }

    pub fn save(&self, session: &Session) -> Result<(), SessionError> {
        fs::create_dir_all(&self.root)?;
        let bytes = serde_json::to_vec_pretty(session)?;
        fs::write(self.path(session.id), bytes)?;
        Ok(())
    }

    pub fn load(&self, id: Uuid) -> Result<Session, SessionError> {
        let bytes = fs::read(self.path(id))?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn list(&self) -> Result<Vec<Session>, SessionError> {
        if !self.root.exists() {
            return Ok(Vec::new());
        }
        let mut sessions = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let bytes = fs::read(&path)?;
            let session: Session = serde_json::from_slice(&bytes).map_err(|error| {
                SessionError::Invalid(format!("{}: {error}", path.display()))
            })?;
            sessions.push(session);
        }
        sessions.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
        Ok(sessions)
    }

    pub fn delete(&self, id: Uuid) -> Result<(), SessionError> {
        match fs::remove_file(self.path(id)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    fn path(&self, id: Uuid) -> PathBuf {
        self.root.join(format!("{id}.json"))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("invalid session: {0}")]
    Invalid(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_round_trip_and_are_sorted_by_update() {
        let root = std::env::temp_dir().join(format!("mica-session-test-{}", Uuid::new_v4()));
        let store = SessionStore::new(root.clone());
        let mut first = store.create(ProviderKind::LmStudio, "local-model").unwrap();
        first.reasoning_effort = ReasoningEffort::High;
        first.messages.push(Message::user(" Hallo   Welt aus Mica "));
        first.ensure_title_from_first_message();
        first.answer_metrics.push(AnswerMetric {
            message_index: 1,
            output_tokens: 100,
            duration_ms: 2_000,
        });
        first.context_usage = Usage {
            prompt_tokens: 80,
            completion_tokens: 20,
            total_tokens: 100,
            ..Usage::default()
        };
        first.touch();
        store.save(&first).unwrap();
        let second = store.create(ProviderKind::Mistral, "mistral-large-latest").unwrap();
        let loaded = store.load(first.id).unwrap();
        assert_eq!(loaded.title, "Hallo Welt aus Mica");
        assert_eq!(loaded.reasoning_effort, ReasoningEffort::High);
        assert_eq!(loaded.answer_metrics.len(), 1);
        assert_eq!(loaded.answer_metrics[0].tokens_per_second(), 50.0);
        assert_eq!(loaded.context_usage.context_tokens(), 100);
        let sessions = store.list().unwrap();
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].id, second.id);
        store.delete(second.id).unwrap();
        assert_eq!(store.list().unwrap().len(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cost_uses_the_price_at_completion_and_marks_unpriced_usage() {
        let usage = Usage {
            prompt_tokens: 1_000_000,
            completion_tokens: 1_000_000,
            total_tokens: 2_000_000,
            ..Usage::default()
        };
        let mut session = Session::new(ProviderKind::OpenRouter, "first-model");
        session.record_cost(
            ProviderKind::OpenRouter,
            Some(Pricing {
                input_per_million: 1.0,
                output_per_million: 2.0,
                ..Pricing::default()
            }),
            usage,
        );
        session.record_cost(
            ProviderKind::OpenRouter,
            Some(Pricing {
                input_per_million: 10.0,
                output_per_million: 20.0,
                ..Pricing::default()
            }),
            usage,
        );
        assert!((session.estimated_cost_usd - 33.0).abs() < 1e-12);
        assert!(session.cost_is_complete);

        session.record_cost(ProviderKind::Mistral, None, usage);
        assert!(!session.cost_is_complete);
        assert!((session.estimated_cost_usd - 33.0).abs() < 1e-12);

        let restored: Session =
            serde_json::from_str(&serde_json::to_string(&session).unwrap()).unwrap();
        assert!(!restored.cost_is_complete);
        assert!((restored.estimated_cost_usd - 33.0).abs() < 1e-12);

        let mut legacy = serde_json::to_value(Session::new(ProviderKind::OpenRouter, "legacy"))
            .unwrap();
        let object = legacy.as_object_mut().unwrap();
        object.remove("estimated_cost_usd");
        object.remove("cost_is_complete");
        let legacy: Session = serde_json::from_value(legacy).unwrap();
        assert_eq!(legacy.estimated_cost_usd, 0.0);
        assert!(!legacy.cost_is_complete);

        let mut local = Session::new(ProviderKind::LmStudio, "local-model");
        local.record_cost(ProviderKind::LmStudio, None, usage);
        assert_eq!(local.estimated_cost_usd, 0.0);
        assert!(local.cost_is_complete);
    }

    #[test]
    fn context_history_is_capped_and_backward_compatible() {
        let mut session = Session::new(ProviderKind::LmStudio, "local-model");
        let snapshots = (0..MAX_CONTEXT_HISTORY + 6)
            .map(|step| ContextSnapshot::from_messages(step, &[Message::user("Hello")]))
            .collect();
        session.record_context_history(snapshots);
        assert_eq!(session.context_history.len(), MAX_CONTEXT_HISTORY);
        assert_eq!(session.context_history.first().unwrap().step, 6);
        assert_eq!(
            session.context_history.last().unwrap().step,
            MAX_CONTEXT_HISTORY + 5
        );

        let mut value = serde_json::to_value(&session).unwrap();
        assert!(value.get("context_history").is_some());
        value.as_object_mut().unwrap().remove("context_history");
        let legacy: Session = serde_json::from_value(value).unwrap();
        assert!(legacy.context_history.is_empty());
    }

    #[test]
    fn todos_and_presentations_round_trip_and_default_for_legacy_sessions() {
        let mut session = Session::new(ProviderKind::LmStudio, "local-model");
        session.todos.push(TodoItem {
            content: "Verify".into(),
            status: TodoStatus::InProgress,
        });
        session.presentations.push(PresentedFile {
            path: "/workspace/result.txt".into(),
            name: "result.txt".into(),
            description: Some("Result".into()),
        });
        let value = serde_json::to_value(&session).unwrap();
        assert_eq!(value["todos"][0]["status"], "in_progress");
        let restored: Session = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(restored.todos, session.todos);
        assert_eq!(restored.presentations, session.presentations);

        let mut legacy = value;
        let object = legacy.as_object_mut().unwrap();
        object.remove("todos");
        object.remove("presentations");
        let legacy: Session = serde_json::from_value(legacy).unwrap();
        assert!(legacy.todos.is_empty());
        assert!(legacy.presentations.is_empty());
    }

    #[test]
    fn project_root_and_code_mode_are_backward_compatible() {
        let mut session = Session::new(ProviderKind::LmStudio, "local-model");
        session.project_root = Some(PathBuf::from("/tmp/mica-project"));
        session.code_mode = true;
        let value = serde_json::to_value(&session).unwrap();
        let restored: Session = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(restored.project_root, session.project_root);
        assert!(restored.code_mode);

        let mut legacy = value;
        let object = legacy.as_object_mut().unwrap();
        object.remove("project_root");
        object.remove("code_mode");
        let legacy: Session = serde_json::from_value(legacy).unwrap();
        assert_eq!(legacy.project_root, None);
        assert!(!legacy.code_mode);
    }

    #[test]
    fn answer_metric_handles_zero_duration() {
        let metric = AnswerMetric {
            message_index: 0,
            output_tokens: 100,
            duration_ms: 0,
        };
        assert_eq!(metric.tokens_per_second(), 0.0);
    }
}
