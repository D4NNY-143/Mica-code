use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use mica_domain::schedule::{
    ScheduleStore, ScheduleTarget, ScheduledTask, SessionPreset, next_occurrence,
};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::engine::{ToolError, ToolExecutor};

const MAX_TITLE_BYTES: usize = 480;
const MAX_PROMPT_BYTES: usize = 16_384;
const MAX_RRULE_BYTES: usize = 4_096;

#[derive(Clone)]
pub struct ScheduleTools {
    store: Arc<Mutex<ScheduleStore>>,
    session_id: Uuid,
    preset: SessionPreset,
}

impl ScheduleTools {
    pub fn new(
        store: Arc<Mutex<ScheduleStore>>,
        session_id: Uuid,
        preset: SessionPreset,
    ) -> Self {
        Self {
            store,
            session_id,
            preset,
        }
    }

    fn lock(&self) -> MutexGuard<'_, ScheduleStore> {
        self.store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn create(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let object = tool_object(call)?;
        reject_unknown(&object, &["title", "prompt", "rrule", "target"])?;
        let title = required_text(&object, "title", MAX_TITLE_BYTES)?;
        let prompt = required_text(&object, "prompt", MAX_PROMPT_BYTES)?;
        let rrule = required_text(&object, "rrule", MAX_RRULE_BYTES)?;
        let target = parse_target(&object)?;
        let now = Utc::now();
        let next_run_at = next_occurrence(&rrule, now)
            .map_err(ToolError::new)?
            .ok_or_else(|| ToolError::new("the recurrence has no future occurrence"))?;
        let task = ScheduledTask {
            id: Uuid::new_v4(),
            title,
            prompt,
            rrule,
            target,
            active: true,
            ended: false,
            created_at: now,
            updated_at: now,
            next_run_at: Some(next_run_at),
            last_delivered_at: None,
            last_scheduled_at: None,
            target_session_id: match target {
                ScheduleTarget::ThisSession => Some(self.session_id),
                ScheduleTarget::NewOnce => Some(Uuid::new_v4()),
                ScheduleTarget::New => None,
            },
            last_error: None,
            preset: self.preset.clone(),
        };
        let mut store = self.lock();
        store.tasks_mut().push(task.clone());
        if let Err(error) = store.save() {
            store.tasks_mut().pop();
            return Err(ToolError::new(format!(
                "schedule could not be persisted: {error}"
            )));
        }
        Ok(task_output(&task))
    }

    fn edit(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let object = tool_object(call)?;
        reject_unknown(
            &object,
            &[
                "id",
                "action",
                "title",
                "prompt",
                "rrule",
                "target",
                "active",
                "expectedUpdatedAt",
            ],
        )?;
        let id = required_uuid(&object, "id")?;
        let action = required_text(&object, "action", 32)?;
        if !matches!(action.as_str(), "update" | "delete") {
            return Err(ToolError::new("action must be update or delete"));
        }
        let expected = object.get("expectedUpdatedAt");
        if expected.is_some_and(|value| !value.is_string() && !value.is_null()) {
            return Err(ToolError::new("expectedUpdatedAt must be a string or null"));
        }
        let title = optional_text(&object, "title", MAX_TITLE_BYTES)?;
        let prompt = optional_text(&object, "prompt", MAX_PROMPT_BYTES)?;
        let rrule = optional_text(&object, "rrule", MAX_RRULE_BYTES)?;
        let target = match object.get("target") {
            Some(_) => Some(parse_target(&object)?),
            None => None,
        };
        let active = match object.get("active") {
            None => None,
            Some(Value::Bool(value)) => Some(*value),
            Some(_) => return Err(ToolError::new("active must be a boolean")),
        };
        if action == "delete"
            && (title.is_some()
                || prompt.is_some()
                || rrule.is_some()
                || target.is_some()
                || active.is_some())
        {
            return Err(ToolError::new("delete does not accept update fields"));
        }
        if action == "update"
            && title.is_none()
                && prompt.is_none()
                && rrule.is_none()
                && target.is_none()
                && active.is_none()
        {
            return Err(ToolError::new("update requires at least one field"));
        }

        let mut store = self.lock();
        let index = store
            .tasks()
            .iter()
            .position(|task| task.id == id)
            .ok_or_else(|| ToolError::new("schedule task not found"))?;
        let previous = store.tasks()[index].clone();
        check_revision(&previous, expected)?;
        if action == "delete" {
            store.tasks_mut().remove(index);
            if let Err(error) = store.save() {
                store.tasks_mut().insert(index, previous);
                return Err(ToolError::new(format!(
                    "schedule deletion could not be persisted: {error}"
                )));
            }
            return Ok(ToolOutput::text(format!("Deleted schedule task {id}."))
                .with_programmatic_content(json!({"id": id, "deleted": true})));
        }

        let mut updated = previous.clone();
        if let Some(title) = title {
            updated.title = title;
        }
        if let Some(prompt) = prompt {
            updated.prompt = prompt;
        }
        let rule_changed = rrule.as_ref().is_some_and(|rule| rule != &previous.rrule);
        if let Some(rrule) = rrule {
            updated.rrule = rrule;
        }
        if let Some(target) = target {
            updated.target = target;
            updated.target_session_id = match target {
                ScheduleTarget::ThisSession => Some(self.session_id),
                ScheduleTarget::NewOnce => Some(Uuid::new_v4()),
                ScheduleTarget::New => None,
            };
            updated.preset = self.preset.clone();
        }
        let resuming = active == Some(true) && !previous.active;
        if rule_changed || resuming {
            let next = next_occurrence(&updated.rrule, Utc::now()).map_err(ToolError::new)?;
            let next = next.ok_or_else(|| {
                ToolError::new("the recurrence has no future occurrence; provide a new rrule")
            })?;
            updated.next_run_at = Some(next);
            updated.ended = false;
        }
        if let Some(active) = active {
            if active && updated.next_run_at.is_none() {
                return Err(ToolError::new(
                    "an ended task needs a new rrule with a future occurrence",
                ));
            }
            updated.active = active;
        }
        if rule_changed && active == Some(true) {
            updated.active = true;
            updated.ended = false;
        }
        updated.last_error = None;
        updated.updated_at = monotonic_revision(previous.updated_at);
        store.tasks_mut()[index] = updated.clone();
        if let Err(error) = store.save() {
            store.tasks_mut()[index] = previous;
            return Err(ToolError::new(format!(
                "schedule edit could not be persisted: {error}"
            )));
        }
        Ok(task_output(&updated))
    }

    fn list(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let object = tool_object(call)?;
        reject_unknown(&object, &["active", "limit", "offset"])?;
        let active = match object.get("active") {
            None => None,
            Some(Value::Bool(value)) => Some(*value),
            Some(_) => return Err(ToolError::new("active must be a boolean")),
        };
        let limit = optional_usize(&object, "limit", 100, 500)?;
        let offset = optional_usize(&object, "offset", 0, usize::MAX)?;
        let store = self.lock();
        let mut tasks: Vec<ScheduledTask> = store
            .tasks()
            .iter()
            .filter(|task| active.is_none_or(|active| task.active == active))
            .cloned()
            .collect();
        tasks.sort_by(|left, right| {
            right
                .active
                .cmp(&left.active)
                .then_with(|| match (left.next_run_at, right.next_run_at) {
                    (Some(left), Some(right)) => left.cmp(&right),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => right.updated_at.cmp(&left.updated_at),
                })
        });
        let total = tasks.len();
        let items: Vec<Value> = tasks
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|task| serde_json::to_value(task).unwrap_or(Value::Null))
            .collect();
        let shown = items.len();
        let value = json!({
            "items": items,
            "shown": shown,
            "total": total,
            "limit": limit,
            "offset": offset,
        });
        Ok(ToolOutput::text(format!(
            "Showing {shown} of {total} schedule task(s)."
        ))
        .with_programmatic_content(value))
    }

    fn view(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let object = tool_object(call)?;
        reject_unknown(&object, &["id"])?;
        let id = required_uuid(&object, "id")?;
        let store = self.lock();
        let task = store
            .tasks()
            .iter()
            .find(|task| task.id == id)
            .ok_or_else(|| ToolError::new("schedule task not found"))?;
        Ok(task_output(task))
    }
}

#[async_trait]
impl ToolExecutor for ScheduleTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(vec![
            ToolDefinition {
                name: "schedule_create".into(),
                description: "Create a host-wide scheduled task. Mica supports DAILY/WEEKLY/MONTHLY/YEARLY RRULEs with INTERVAL, COUNT, UNTIL, BYHOUR, BYMINUTE, weekly BYDAY, BYMONTHDAY and yearly BYMONTH, in UTC or fixed Etc/GMT±N zones. Dynamic IANA zones and other RRULE parts are rejected explicitly. this_session reuses this conversation; new_once reserves one new conversation and reuses it; new creates a new conversation for every delivery. Missed downtime collapses to the latest occurrence and delivery is at least once.".into(),
                parameters: json!({
                    "type":"object",
                    "properties": {
                        "title":{"type":"string","minLength":1,"maxLength":MAX_TITLE_BYTES},
                        "prompt":{"type":"string","minLength":1,"maxLength":MAX_PROMPT_BYTES},
                        "rrule":{"type":"string","minLength":1,"maxLength":MAX_RRULE_BYTES},
                        "target":{"type":"string","enum":["this_session","new_once","new"]}
                    },
                    "required":["title","prompt","rrule","target"],
                    "additionalProperties":false
                }),
            },
            ToolDefinition {
                name: "schedule_edit".into(),
                description: "Update, pause, resume, retarget, or delete a scheduled task by id. update requires at least one of title, prompt, rrule, target, active. expectedUpdatedAt is the updatedAt from the latest view/list result; a mismatch returns schedule_conflict and changes nothing. Deleting does not retract already delivered messages.".into(),
                parameters: json!({
                    "type":"object",
                    "properties": {
                        "id":{"type":"string"},
                        "action":{"type":"string","enum":["update","delete"]},
                        "title":{"type":"string","maxLength":MAX_TITLE_BYTES},
                        "prompt":{"type":"string","maxLength":MAX_PROMPT_BYTES},
                        "rrule":{"type":"string","maxLength":MAX_RRULE_BYTES},
                        "target":{"type":"string","enum":["this_session","new_once","new"]},
                        "active":{"type":"boolean"},
                        "expectedUpdatedAt":{"type":["string","null"]}
                    },
                    "required":["id","action"],
                    "additionalProperties":false
                }),
            },
            ToolDefinition {
                name: "schedule_list".into(),
                description: "List scheduled tasks from every local session without activating them. Active tasks come first, ordered by next_run_at. Returns items, shown, total, limit, and offset.".into(),
                parameters: json!({
                    "type":"object",
                    "properties": {
                        "active":{"type":"boolean"},
                        "limit":{"type":"integer","minimum":1,"maximum":500},
                        "offset":{"type":"integer","minimum":0}
                    },
                    "additionalProperties":false
                }),
            },
            ToolDefinition {
                name: "schedule_view".into(),
                description: "Read one scheduled task by id, including its current updatedAt revision and reserved target session where applicable.".into(),
                parameters: json!({
                    "type":"object",
                    "properties":{"id":{"type":"string"}},
                    "required":["id"],
                    "additionalProperties":false
                }),
            },
        ])
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        match call.name.as_str() {
            "schedule_create" => self.create(call),
            "schedule_edit" => self.edit(call),
            "schedule_list" => self.list(call),
            "schedule_view" => self.view(call),
            _ => Err(ToolError::new(format!(
                "tool '{}' is not available from schedule tools",
                call.name
            ))),
        }
    }

    fn owns_tool(&self, name: &str) -> bool {
        matches!(
            name,
            "schedule_create" | "schedule_edit" | "schedule_list" | "schedule_view"
        )
    }
}

fn task_output(task: &ScheduledTask) -> ToolOutput {
    let value = serde_json::to_value(task).unwrap_or(Value::Null);
    ToolOutput::text(format!(
        "Schedule task: {}",
        serde_json::to_string(&value).unwrap_or_default()
    ))
    .with_programmatic_content(value)
}

fn check_revision(task: &ScheduledTask, expected: Option<&Value>) -> Result<(), ToolError> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let matches = match expected {
        Value::String(expected) => DateTime::parse_from_rfc3339(expected)
            .ok()
            .is_some_and(|expected| expected.with_timezone(&Utc) == task.updated_at),
        Value::Null => false,
        _ => false,
    };
    if matches {
        Ok(())
    } else {
        Err(ToolError::new(
            "schedule_conflict: expectedUpdatedAt does not match the current task revision",
        ))
    }
}

fn monotonic_revision(previous: DateTime<Utc>) -> DateTime<Utc> {
    Utc::now().max(previous + Duration::milliseconds(1))
}

fn parse_target(object: &Map<String, Value>) -> Result<ScheduleTarget, ToolError> {
    match required_text(object, "target", 32)?.as_str() {
        "this_session" => Ok(ScheduleTarget::ThisSession),
        "new_once" => Ok(ScheduleTarget::NewOnce),
        "new" => Ok(ScheduleTarget::New),
        _ => Err(ToolError::new(
            "target must be this_session, new_once, or new",
        )),
    }
}

fn tool_object(call: &ToolCall) -> Result<Map<String, Value>, ToolError> {
    let value: Value = serde_json::from_str(&call.arguments)
        .map_err(|error| ToolError::new(format!("invalid schedule arguments: {error}")))?;
    value
        .as_object()
        .cloned()
        .ok_or_else(|| ToolError::new("schedule arguments must be an object"))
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

fn optional_text(
    object: &Map<String, Value>,
    key: &str,
    maximum: usize,
) -> Result<Option<String>, ToolError> {
    match object.get(key) {
        None => Ok(None),
        Some(_) => required_text(object, key, maximum).map(Some),
    }
}

fn required_uuid(object: &Map<String, Value>, key: &str) -> Result<Uuid, ToolError> {
    Uuid::parse_str(&required_text(object, key, 128)?)
        .map_err(|_| ToolError::new(format!("'{key}' must be a UUID")))
}

fn optional_usize(
    object: &Map<String, Value>,
    key: &str,
    default: usize,
    maximum: usize,
) -> Result<usize, ToolError> {
    match object.get(key) {
        None => Ok(default),
        Some(value) => {
            let minimum = usize::from(key == "limit");
            value
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .filter(|value| (minimum..=maximum).contains(value))
                .ok_or_else(|| {
                    ToolError::new(format!("'{key}' must be between {minimum} and {maximum}"))
                })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mica_domain::{ProviderKind, ReasoningEffort};

    fn call(name: &str, arguments: Value) -> ToolCall {
        ToolCall {
            id: format!("test-{name}"),
            name: name.into(),
            arguments: arguments.to_string(),
        }
    }

    fn preset() -> SessionPreset {
        SessionPreset {
            provider: ProviderKind::LmStudio,
            model: "local-model".into(),
            reasoning_effort: ReasoningEffort::Auto,
        }
    }

    fn tools() -> (tempfile::TempDir, Arc<Mutex<ScheduleStore>>, ScheduleTools, Uuid) {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(Mutex::new(ScheduleStore::empty(
            temp.path().join("schedules.json"),
        )));
        let session_id = Uuid::new_v4();
        let tools = ScheduleTools::new(store.clone(), session_id, preset());
        (temp, store, tools, session_id)
    }

    fn create_arguments(target: &str) -> Value {
        json!({
            "title": "Statusbericht",
            "prompt": "Fasse den aktuellen Status zusammen.",
            "rrule": "DTSTART:20990101T080000Z\nRRULE:FREQ=DAILY;BYHOUR=8;BYMINUTE=0",
            "target": target,
        })
    }

    #[tokio::test]
    async fn create_reserves_targets_and_persists_across_executors() {
        let (_temp, store, tools, session_id) = tools();
        let this = tools
            .call_tool(&call("schedule_create", create_arguments("this_session")))
            .await
            .unwrap();
        let this: ScheduledTask = serde_json::from_value(this.programmatic_content.unwrap()).unwrap();
        assert_eq!(this.target_session_id, Some(session_id));
        let once = tools
            .call_tool(&call("schedule_create", create_arguments("new_once")))
            .await
            .unwrap();
        let once: ScheduledTask = serde_json::from_value(once.programmatic_content.unwrap()).unwrap();
        assert!(once.target_session_id.is_some());
        assert_ne!(once.target_session_id, Some(session_id));
        let new = tools
            .call_tool(&call("schedule_create", create_arguments("new")))
            .await
            .unwrap();
        let new: ScheduledTask = serde_json::from_value(new.programmatic_content.unwrap()).unwrap();
        assert_eq!(new.target_session_id, None);

        let other = ScheduleTools::new(store.clone(), Uuid::new_v4(), preset());
        let listed = other
            .call_tool(&call("schedule_list", json!({"limit": 2})))
            .await
            .unwrap();
        let listed = listed.programmatic_content.unwrap();
        assert_eq!(listed["total"], 3);
        assert_eq!(listed["shown"], 2);
        assert_eq!(store.lock().unwrap().tasks().len(), 3);
        assert!(store.lock().unwrap().path().exists());
    }

    #[tokio::test]
    async fn edit_checks_revision_pause_resume_and_delete() {
        let (_temp, store, tools, _) = tools();
        let created = tools
            .call_tool(&call("schedule_create", create_arguments("this_session")))
            .await
            .unwrap();
        let task: ScheduledTask = serde_json::from_value(created.programmatic_content.unwrap()).unwrap();
        let conflict = tools
            .call_tool(&call(
                "schedule_edit",
                json!({
                    "id": task.id,
                    "action": "update",
                    "title": "Neue Titel",
                    "expectedUpdatedAt": "2000-01-01T00:00:00Z",
                }),
            ))
            .await;
        assert!(conflict.unwrap_err().to_string().contains("schedule_conflict"));
        assert_eq!(store.lock().unwrap().tasks()[0].title, "Statusbericht");

        let paused = tools
            .call_tool(&call(
                "schedule_edit",
                json!({
                    "id": task.id,
                    "action": "update",
                    "active": false,
                    "expectedUpdatedAt": task.updated_at,
                }),
            ))
            .await
            .unwrap();
        let paused: ScheduledTask = serde_json::from_value(paused.programmatic_content.unwrap()).unwrap();
        assert!(!paused.active);
        assert!(paused.updated_at > task.updated_at);
        let resumed = tools
            .call_tool(&call(
                "schedule_edit",
                json!({"id": task.id, "action": "update", "active": true}),
            ))
            .await
            .unwrap();
        let resumed: ScheduledTask = serde_json::from_value(resumed.programmatic_content.unwrap()).unwrap();
        assert!(resumed.active);
        tools
            .call_tool(&call(
                "schedule_edit",
                json!({"id": task.id, "action": "delete"}),
            ))
            .await
            .unwrap();
        assert!(store.lock().unwrap().tasks().is_empty());
    }

    #[tokio::test]
    async fn invalid_rules_and_empty_updates_do_not_mutate_storage() {
        let (_temp, store, tools, _) = tools();
        let mut arguments = create_arguments("new");
        arguments["rrule"] = json!("DTSTART;TZID=Europe/Berlin:20990101T080000\nRRULE:FREQ=DAILY");
        assert!(tools.call_tool(&call("schedule_create", arguments)).await.is_err());
        assert!(store.lock().unwrap().tasks().is_empty());
        let created = tools
            .call_tool(&call("schedule_create", create_arguments("new")))
            .await
            .unwrap();
        let task: ScheduledTask = serde_json::from_value(created.programmatic_content.unwrap()).unwrap();
        assert!(
            tools
                .call_tool(&call(
                    "schedule_edit",
                    json!({"id": task.id, "action": "update"}),
                ))
                .await
                .is_err()
        );
        assert_eq!(store.lock().unwrap().tasks()[0].updated_at, task.updated_at);
    }
}
