use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use chrono::Utc;
use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use mica_domain::session::{Goal, GoalStatus, PresentedFile, TodoItem, TodoStatus};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::engine::{ToolError, ToolExecutor};
use crate::native::NativeTools;

const MAX_TODOS: usize = 256;
const MAX_TODO_BYTES: usize = 2_048;
const MAX_PRESENT_FILES: usize = 4;
const MAX_PATH_BYTES: usize = 4_096;
const MAX_DESCRIPTION_BYTES: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnAuthority {
    Human,
    AutomaticGoal,
    Scheduled,
}

#[derive(Debug)]
pub struct TurnToolState {
    session_id: Uuid,
    generation: Uuid,
    todos: Option<Vec<TodoItem>>,
    presentations: Vec<PresentedFile>,
    goal: Option<Goal>,
    goal_touched: bool,
    continue_goal: bool,
    authority: TurnAuthority,
}

impl TurnToolState {
    pub fn new(session_id: Uuid, generation: Uuid) -> Self {
        Self {
            session_id,
            generation,
            todos: None,
            presentations: Vec::new(),
            goal: None,
            goal_touched: false,
            continue_goal: false,
            authority: TurnAuthority::Human,
        }
    }

    pub fn with_goal_context(
        mut self,
        goal: Option<Goal>,
        authority: TurnAuthority,
    ) -> Self {
        self.continue_goal = authority == TurnAuthority::AutomaticGoal;
        self.goal = goal;
        self.authority = authority;
        self
    }

    pub fn authority(&self) -> TurnAuthority {
        self.authority
    }

    pub fn goal(&self) -> Option<Goal> {
        self.goal.clone()
    }

    pub fn goal_touched(&self) -> bool {
        self.goal_touched
    }

    pub fn continue_goal(&self) -> bool {
        self.continue_goal
    }

    pub fn todos(&self) -> Option<Vec<TodoItem>> {
        self.todos.clone()
    }

    pub fn presentations(&self) -> Vec<PresentedFile> {
        self.presentations.clone()
    }
}

#[derive(Clone)]
pub struct SessionTools {
    native: NativeTools,
    state: Arc<Mutex<TurnToolState>>,
    session_id: Uuid,
    generation: Uuid,
}

impl SessionTools {
    pub fn new(
        native: NativeTools,
        state: Arc<Mutex<TurnToolState>>,
        session_id: Uuid,
        generation: Uuid,
    ) -> Self {
        Self {
            native,
            state,
            session_id,
            generation,
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, TurnToolState>, ToolError> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.session_id != self.session_id || state.generation != self.generation {
            return Err(ToolError::new(
                "session tool state does not belong to this call's session and generation",
            ));
        }
        Ok(state)
    }

    fn todo_write(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let value: Value = serde_json::from_str(&call.arguments)
            .map_err(|error| ToolError::new(format!("invalid todo_write arguments: {error}")))?;
        let object = value
            .as_object()
            .ok_or_else(|| ToolError::new("todo_write arguments must be an object"))?;
        reject_unknown(object, &["todos"])?;
        let items = object
            .get("todos")
            .and_then(Value::as_array)
            .ok_or_else(|| ToolError::new("todo_write requires a todos array"))?;
        if items.len() > MAX_TODOS {
            return Err(ToolError::new(format!(
                "todo_write accepts at most {MAX_TODOS} items"
            )));
        }
        let mut todos = Vec::with_capacity(items.len());
        for item in items {
            let item = item
                .as_object()
                .ok_or_else(|| ToolError::new("each todo must be an object"))?;
            reject_unknown(item, &["content", "status"])?;
            let content = required_text(item, "content", MAX_TODO_BYTES)?;
            let status = match item.get("status").and_then(Value::as_str) {
                Some("pending") => TodoStatus::Pending,
                Some("in_progress") => TodoStatus::InProgress,
                Some("completed") => TodoStatus::Completed,
                _ => {
                    return Err(ToolError::new(
                        "todo status must be pending, in_progress, or completed",
                    ))
                }
            };
            todos.push(TodoItem { content, status });
        }
        let mut state = self.lock()?;
        state.todos = Some(todos.clone());
        Ok(ToolOutput::text(format!(
            "Todo list replaced with {} item(s).",
            todos.len()
        )))
    }

    fn present(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let value: Value = serde_json::from_str(&call.arguments)
            .map_err(|error| ToolError::new(format!("invalid present arguments: {error}")))?;
        let object = value
            .as_object()
            .ok_or_else(|| ToolError::new("present arguments must be an object"))?;
        reject_unknown(object, &["files"])?;
        let files = object
            .get("files")
            .and_then(Value::as_array)
            .ok_or_else(|| ToolError::new("present requires a files array"))?;
        if files.is_empty() || files.len() > MAX_PRESENT_FILES {
            return Err(ToolError::new(format!(
                "present requires between 1 and {MAX_PRESENT_FILES} files per call"
            )));
        }
        let mut presentations = Vec::with_capacity(files.len());
        let mut paths = HashSet::new();
        for file in files {
            let file = file
                .as_object()
                .ok_or_else(|| ToolError::new("each presented file must be an object"))?;
            reject_unknown(file, &["path", "description"])?;
            let source = required_text(file, "path", MAX_PATH_BYTES)?;
            let description = match file.get("description") {
                None => None,
                Some(Value::String(value)) if value.len() <= MAX_DESCRIPTION_BYTES => {
                    let value = value.trim();
                    (!value.is_empty()).then(|| value.to_string())
                }
                Some(Value::String(_)) => {
                    return Err(ToolError::new("present description is too long"))
                }
                Some(_) => {
                    return Err(ToolError::new("present description must be a string"))
                }
            };
            let path = self.native.resolve_regular_file(&source)?;
            if !paths.insert(path.clone()) {
                return Err(ToolError::new(format!(
                    "duplicate presented path '{}'",
                    path.display()
                )));
            }
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .ok_or_else(|| ToolError::new("presented file has no file name"))?;
            presentations.push(PresentedFile {
                path: path.to_string_lossy().into_owned(),
                name,
                description,
            });
        }
        let mut state = self.lock()?;
        if state
            .presentations
            .iter()
            .any(|existing| presentations.iter().any(|new| new.path == existing.path))
        {
            return Err(ToolError::new(
                "a file was already presented in this turn; duplicate declarations are rejected",
            ));
        }
        let count = presentations.len();
        state.presentations.extend(presentations);
        Ok(ToolOutput::text(format!(
            "Declared {count} deliverable file(s); they will be shown after the turn ends. Contents were not copied."
        )))
    }

    fn create_goal(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let object = tool_object(call)?;
        reject_unknown(&object, &["objective", "max_goal_rounds"])?;
        let objective = required_text(&object, "objective", 8_192)?;
        let max_goal_rounds = optional_rounds(&object)?.unwrap_or(20);
        let mut state = self.lock()?;
        if state.authority != TurnAuthority::Human {
            return Err(ToolError::new(
                "create_goal requires a direct top-level human request",
            ));
        }
        if state
            .goal
            .as_ref()
            .is_some_and(|goal| goal.status != GoalStatus::Complete)
        {
            return Err(ToolError::new(
                "this session already has an active, paused, or blocked goal",
            ));
        }
        let now = Utc::now();
        let goal = Goal {
            id: Uuid::new_v4(),
            objective,
            max_goal_rounds,
            revision: 1,
            status: GoalStatus::Active,
            rounds: 0,
            blocked_reason: None,
            created_at: now,
            updated_at: now,
        };
        state.goal = Some(goal);
        state.goal_touched = true;
        state.continue_goal = true;
        Ok(goal_output(state.goal.as_ref().expect("goal was inserted")))
    }

    fn get_goal(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let object = tool_object(call)?;
        reject_unknown(&object, &[])?;
        let state = self.lock()?;
        Ok(match state.goal.as_ref() {
            Some(goal) => goal_output(goal),
            None => ToolOutput::text("No goal exists in this session.")
                .with_programmatic_content(Value::Null),
        })
    }

    fn update_goal(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let object = tool_object(call)?;
        reject_unknown(
            &object,
            &["goal_id", "revision", "action", "objective", "max_goal_rounds", "blocked_reason"],
        )?;
        let goal_id = required_text(&object, "goal_id", 128)?;
        let goal_id = Uuid::parse_str(&goal_id)
            .map_err(|_| ToolError::new("goal_id must be a UUID"))?;
        let revision = object
            .get("revision")
            .and_then(Value::as_u64)
            .filter(|revision| *revision > 0)
            .ok_or_else(|| ToolError::new("revision must be a positive integer"))?;
        let action = required_text(&object, "action", 32)?;
        let objective = optional_text(&object, "objective", 8_192)?;
        let max_goal_rounds = optional_rounds(&object)?;
        let blocked_reason = optional_text(&object, "blocked_reason", 4_096)?;
        let mut state = self.lock()?;
        let authority = state.authority;
        let continue_goal: bool;
        let goal = state
            .goal
            .as_mut()
            .ok_or_else(|| ToolError::new("no goal exists in this session"))?;
        if goal.id != goal_id || goal.revision != revision {
            return Err(ToolError::new(
                "goal_conflict: id or revision does not match the current goal",
            ));
        }
        match action.as_str() {
            "edit" => {
                require_human(authority, "edit")?;
                if objective.is_none() && max_goal_rounds.is_none() {
                    return Err(ToolError::new("edit requires objective or max_goal_rounds"));
                }
                if let Some(objective) = objective {
                    goal.objective = objective;
                }
                if let Some(max_goal_rounds) = max_goal_rounds {
                    goal.max_goal_rounds = max_goal_rounds;
                }
                goal.blocked_reason = None;
                if goal.status == GoalStatus::Blocked {
                    goal.status = GoalStatus::Active;
                }
                continue_goal = goal.status == GoalStatus::Active;
            }
            "pause" => {
                require_human(authority, "pause")?;
                if goal.status != GoalStatus::Active {
                    return Err(ToolError::new("only an active goal can be paused"));
                }
                goal.status = GoalStatus::Paused;
                continue_goal = false;
            }
            "resume" => {
                require_human(authority, "resume")?;
                if goal.status != GoalStatus::Paused {
                    return Err(ToolError::new("only a paused goal can be resumed"));
                }
                goal.status = GoalStatus::Active;
                continue_goal = true;
            }
            "complete" => {
                require_goal_round_authority(authority)?;
                goal.status = GoalStatus::Complete;
                goal.blocked_reason = None;
                continue_goal = false;
            }
            "blocked" => {
                require_goal_round_authority(authority)?;
                if goal.rounds < 3 {
                    return Err(ToolError::new(
                        "blocked requires at least three admitted goal rounds",
                    ));
                }
                goal.blocked_reason = Some(
                    blocked_reason.ok_or_else(|| {
                        ToolError::new("blocked requires a concrete blocked_reason")
                    })?,
                );
                goal.status = GoalStatus::Blocked;
                continue_goal = false;
            }
            _ => return Err(ToolError::new("unknown goal action")),
        }
        goal.revision = goal.revision.saturating_add(1);
        goal.updated_at = Utc::now();
        let output = goal_output(goal);
        state.continue_goal = continue_goal;
        state.goal_touched = true;
        Ok(output)
    }
}

#[async_trait]
impl ToolExecutor for SessionTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(vec![
            ToolDefinition {
                name: "todo_write".into(),
                description: "Replace the complete session task list. Use one short imperative item per concrete step; statuses are pending, in_progress, and completed. Several items may be in_progress only for genuinely parallel work. Changes are committed when the turn completes successfully.".into(),
                parameters: json!({
                    "type": "object",
                    "properties": {
                        "todos": {
                            "type": "array",
                            "maxItems": MAX_TODOS,
                            "items": {
                                "type": "object",
                                "properties": {
                                    "content": {"type": "string", "minLength": 1, "maxLength": MAX_TODO_BYTES},
                                    "status": {"type": "string", "enum": ["pending", "in_progress", "completed"]}
                                },
                                "required": ["content", "status"],
                                "additionalProperties": false
                            }
                        }
                    },
                    "required": ["todos"],
                    "additionalProperties": false
                }),
            },
            ToolDefinition {
                name: "present".into(),
                description: "Declare 1-4 existing regular workspace files as final deliverables. Files are shown only after a successful turn; current files are opened later and contents are not copied. Discarded turns roll back declarations.".into(),
                parameters: json!({
                    "type": "object",
                    "properties": {
                        "files": {
                            "type": "array",
                            "minItems": 1,
                            "maxItems": MAX_PRESENT_FILES,
                            "items": {
                                "type": "object",
                                "properties": {
                                    "path": {"type": "string", "minLength": 1, "maxLength": MAX_PATH_BYTES},
                                    "description": {"type": "string", "maxLength": MAX_DESCRIPTION_BYTES}
                                },
                                "required": ["path"],
                                "additionalProperties": false
                            }
                        }
                    },
                    "required": ["files"],
                    "additionalProperties": false
                }),
            },
            ToolDefinition {
                name: "create_goal".into(),
                description: "Create a persisted session goal for a long-running direct human objective. Requires direct top-level human authority. Mica continues active goals in automatic rounds up to max_goal_rounds (default 20, maximum 1000).".into(),
                parameters: json!({"type":"object","properties":{"objective":{"type":"string","minLength":1,"maxLength":8192},"max_goal_rounds":{"type":"integer","minimum":1,"maximum":1000}},"required":["objective"],"additionalProperties":false}),
            },
            ToolDefinition {
                name: "get_goal".into(),
                description: "Read the current session goal including id and revision required by update_goal.".into(),
                parameters: json!({"type":"object","properties":{},"additionalProperties":false}),
            },
            ToolDefinition {
                name: "update_goal".into(),
                description: "Update the current goal with exact id and revision. edit/pause/resume require direct human authority; complete/blocked also accept the current automatic goal round. blocked requires at least three admitted rounds and a concrete reason.".into(),
                parameters: json!({"type":"object","properties":{"goal_id":{"type":"string"},"revision":{"type":"integer","minimum":1},"action":{"type":"string","enum":["edit","pause","resume","complete","blocked"]},"objective":{"type":"string","maxLength":8192},"max_goal_rounds":{"type":"integer","minimum":1,"maximum":1000},"blocked_reason":{"type":"string","maxLength":4096}},"required":["goal_id","revision","action"],"additionalProperties":false}),
            },
        ])
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        match call.name.as_str() {
            "todo_write" => self.todo_write(call),
            "present" => self.present(call),
            "create_goal" => self.create_goal(call),
            "get_goal" => self.get_goal(call),
            "update_goal" => self.update_goal(call),
            _ => Err(ToolError::new(format!(
                "tool '{}' is not available from session tools",
                call.name
            ))),
        }
    }

    fn owns_tool(&self, name: &str) -> bool {
        matches!(
            name,
            "todo_write" | "present" | "create_goal" | "get_goal" | "update_goal"
        )
    }
}

fn tool_object(call: &ToolCall) -> Result<Map<String, Value>, ToolError> {
    let value: Value = serde_json::from_str(&call.arguments)
        .map_err(|error| ToolError::new(format!("invalid session-tool arguments: {error}")))?;
    value
        .as_object()
        .cloned()
        .ok_or_else(|| ToolError::new("session-tool arguments must be an object"))
}

fn optional_text(
    object: &Map<String, Value>,
    key: &str,
    maximum: usize,
) -> Result<Option<String>, ToolError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if value.len() <= maximum => {
            let value = value.trim();
            Ok((!value.is_empty()).then(|| value.to_string()))
        }
        Some(Value::String(_)) => Err(ToolError::new(format!("'{key}' is too long"))),
        Some(_) => Err(ToolError::new(format!("'{key}' must be a string"))),
    }
}

fn optional_rounds(object: &Map<String, Value>) -> Result<Option<u32>, ToolError> {
    match object.get("max_goal_rounds") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let rounds = value
                .as_u64()
                .filter(|rounds| (1..=1_000).contains(rounds))
                .ok_or_else(|| {
                    ToolError::new("max_goal_rounds must be between 1 and 1000")
                })?;
            Ok(Some(rounds as u32))
        }
    }
}

fn require_human(authority: TurnAuthority, action: &str) -> Result<(), ToolError> {
    if authority == TurnAuthority::Human {
        Ok(())
    } else {
        Err(ToolError::new(format!(
            "goal {action} requires a direct top-level human request"
        )))
    }
}

fn require_goal_round_authority(authority: TurnAuthority) -> Result<(), ToolError> {
    if matches!(
        authority,
        TurnAuthority::Human | TurnAuthority::AutomaticGoal
    ) {
        Ok(())
    } else {
        Err(ToolError::new(
            "this goal action requires human or current goal-round authority",
        ))
    }
}

fn goal_output(goal: &Goal) -> ToolOutput {
    let value = serde_json::to_value(goal).unwrap_or(Value::Null);
    ToolOutput::text(format!(
        "Goal: {}",
        serde_json::to_string(&value).unwrap_or_default()
    ))
    .with_programmatic_content(value)
}

fn reject_unknown(object: &Map<String, Value>, allowed: &[&str]) -> Result<(), ToolError> {
    if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(ToolError::new(format!("unknown argument '{key}'")));
    }
    Ok(())
}

fn required_text(
    object: &Map<String, Value>,
    key: &str,
    maximum: usize,
) -> Result<String, ToolError> {
    let value = object
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::new(format!("missing string argument '{key}'")))?;
    if value.len() > maximum {
        return Err(ToolError::new(format!("'{key}' exceeds {maximum} bytes")));
    }
    let value = value.trim();
    if value.is_empty() {
        return Err(ToolError::new(format!("'{key}' must not be empty")));
    }
    Ok(value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, arguments: Value) -> ToolCall {
        ToolCall {
            id: format!("test-{name}"),
            name: name.into(),
            arguments: arguments.to_string(),
        }
    }

    fn tools() -> (tempfile::TempDir, SessionTools, Arc<Mutex<TurnToolState>>) {
        let temp = tempfile::tempdir().unwrap();
        let native = NativeTools::new(temp.path().to_path_buf()).unwrap();
        let session_id = Uuid::new_v4();
        let generation = Uuid::new_v4();
        let state = Arc::new(Mutex::new(TurnToolState::new(session_id, generation)));
        let tools = SessionTools::new(native, state.clone(), session_id, generation);
        (temp, tools, state)
    }

    #[tokio::test]
    async fn todo_replaces_the_whole_list_and_validation_is_atomic() {
        let (_temp, tools, state) = tools();
        tools
            .call_tool(&call(
                "todo_write",
                json!({"todos": [
                    {"content": "First", "status": "in_progress"},
                    {"content": "Second", "status": "pending"}
                ]}),
            ))
            .await
            .unwrap();
        tools
            .call_tool(&call(
                "todo_write",
                json!({"todos": [{"content": "Only", "status": "completed"}]}),
            ))
            .await
            .unwrap();
        assert_eq!(state.lock().unwrap().todos().unwrap().len(), 1);
        let error = tools
            .call_tool(&call(
                "todo_write",
                json!({"todos": [{"content": "Bad", "status": "done"}]}),
            ))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("status"));
        let todos = state.lock().unwrap().todos().unwrap();
        assert_eq!(todos.len(), 1);
        assert_eq!(todos[0].content, "Only");
    }

    #[tokio::test]
    async fn present_validates_all_files_and_stores_metadata_only() {
        let (temp, tools, state) = tools();
        for index in 0..5 {
            std::fs::write(temp.path().join(format!("f{index}.txt")), "secret content").unwrap();
        }
        let too_many = (0..5)
            .map(|index| json!({"path": format!("f{index}.txt")}))
            .collect::<Vec<_>>();
        let error = tools
            .call_tool(&call("present", json!({"files": too_many})))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("between 1 and 4"));
        assert!(state.lock().unwrap().presentations().is_empty());

        let error = tools
            .call_tool(&call(
                "present",
                json!({"files": [{"path": "f0.txt"}, {"path": "missing.txt"}]}),
            ))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("could not inspect"));
        assert!(state.lock().unwrap().presentations().is_empty());

        let output = tools
            .call_tool(&call(
                "present",
                json!({"files": [{"path": "f0.txt", "description": "Result"}]}),
            ))
            .await
            .unwrap();
        assert!(output.content.contains("after the turn ends"));
        assert!(output.attachments.is_empty());
        let presented = state.lock().unwrap().presentations();
        assert_eq!(presented.len(), 1);
        assert_eq!(presented[0].name, "f0.txt");
        assert_eq!(presented[0].description.as_deref(), Some("Result"));
        assert!(!presented[0].path.contains("secret content"));
    }

    #[tokio::test]
    async fn goals_enforce_revision_authority_and_blocked_rounds() {
        let (_temp, tools, state) = tools();
        tools
            .call_tool(&call("create_goal", json!({"objective": "Finish the migration"})))
            .await
            .unwrap();
        let goal = state.lock().unwrap().goal().unwrap();
        assert_eq!(goal.revision, 1);
        assert!(state.lock().unwrap().continue_goal());
        let error = tools
            .call_tool(&call(
                "update_goal",
                json!({"goal_id": goal.id, "revision": 99, "action": "pause"}),
            ))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("goal_conflict"));
        assert_eq!(state.lock().unwrap().goal().unwrap().revision, 1);

        let error = tools
            .call_tool(&call(
                "update_goal",
                json!({"goal_id": goal.id, "revision": 1, "action": "blocked", "blocked_reason": "Still blocked"}),
            ))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("three"));
        state.lock().unwrap().goal.as_mut().unwrap().rounds = 3;
        tools
            .call_tool(&call(
                "update_goal",
                json!({"goal_id": goal.id, "revision": 1, "action": "blocked", "blocked_reason": "Provider unavailable"}),
            ))
            .await
            .unwrap();
        let goal = state.lock().unwrap().goal().unwrap();
        assert_eq!(goal.status, GoalStatus::Blocked);
        assert_eq!(goal.revision, 2);
        assert!(!state.lock().unwrap().continue_goal());
    }

    #[tokio::test]
    async fn automatic_round_cannot_create_or_pause_a_goal() {
        let temp = tempfile::tempdir().unwrap();
        let native = NativeTools::new(temp.path().to_path_buf()).unwrap();
        let session_id = Uuid::new_v4();
        let generation = Uuid::new_v4();
        let state = Arc::new(Mutex::new(
            TurnToolState::new(session_id, generation)
                .with_goal_context(None, TurnAuthority::AutomaticGoal),
        ));
        let tools = SessionTools::new(native, state, session_id, generation);
        let error = tools
            .call_tool(&call("create_goal", json!({"objective": "Not allowed"})))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("human"));
    }
}
