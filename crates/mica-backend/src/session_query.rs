use std::cmp::Ordering;
use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use mica_domain::chat::{Message, MessageOrigin, Role, ToolCall, ToolDefinition, ToolOutput};
use mica_domain::session::{Session, SessionStore};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::engine::{ToolError, ToolExecutor};

const WORKSPACE_ID: &str = "mica-local";
const MAX_OUTPUT_BYTES: usize = 100_000;
const FIELDS: &[&str] = &["title", "prompt", "response", "thinking", "tool-call", "tool-result"];

#[derive(Clone)]
pub struct SessionQueryTools {
    store: SessionStore,
    current_session_id: Uuid,
}

impl SessionQueryTools {
    pub fn new(store: SessionStore, current_session_id: Uuid) -> Self {
        Self {
            store,
            current_session_id,
        }
    }

    fn sessions(&self) -> Result<Vec<Session>, ToolError> {
        self.store
            .list()
            .map_err(|error| ToolError::new(format!("could not list sessions: {error}")))
    }

    fn session(&self, id: Option<&str>) -> Result<Session, ToolError> {
        let id = parse_session_id(id.unwrap_or(&self.current_session_id.to_string()))?;
        self.store
            .load(id)
            .map_err(|error| ToolError::new(format!("could not load session '{id}': {error}")))
    }

    fn list_workspace(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        reject_unknown(arguments, &["limit", "offset"])?;
        let (limit, offset) = page(arguments, 20)?;
        let root = self.store.root();
        let workspace = root.parent().unwrap_or(root).join("workspace");
        let sessions = self.sessions()?;
        let now = Utc::now();
        let value = json!({
            "workspaces": [{
                "id": WORKSPACE_ID,
                "title": "Mica Workspace",
                "path": workspace.to_string_lossy(),
                "created_at": sessions.iter().map(|session| session.created_at).min().unwrap_or(now),
                "updated_at": sessions.iter().map(|session| session.updated_at).max().unwrap_or(now),
                "session_count": sessions.len(),
            }],
            "limit": limit,
            "offset": offset,
            "note": "Mica currently has one local workspace and no workspace registry."
        });
        Ok(output(value))
    }

    fn list_session(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        reject_unknown(arguments, &["workspace_id", "archived", "limit", "offset"])?;
        if arguments.get("workspace_id").and_then(Value::as_str).is_some_and(|id| id != WORKSPACE_ID) {
            return Err(ToolError::new(format!("unknown workspace; expected '{WORKSPACE_ID}'")));
        }
        if arguments.get("archived").and_then(Value::as_bool) == Some(true) {
            return Err(ToolError::new("Mica does not currently support archived sessions"));
        }
        let (limit, offset) = page(arguments, 20)?;
        let mut sessions = self.sessions()?;
        sessions.sort_by(|left, right| {
            let ordering = latest_human(right).cmp(&latest_human(left));
            if ordering == Ordering::Equal {
                left.id.cmp(&right.id)
            } else {
                ordering
            }
        });
        let entries: Vec<Value> = sessions
            .iter()
            .skip(offset)
            .take(limit)
            .map(|session| json!({
                "id": session.id,
                "title": (!session.title.is_empty()).then_some(session.title.clone()),
                "created_at": session.created_at,
                "updated_at": session.updated_at,
                "latest_human_at": latest_human(session),
            }))
            .collect();
        Ok(output(json!({"sessions": entries, "limit": limit, "offset": offset})))
    }

    fn session_search(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        reject_unknown(
            arguments,
            &["query", "session_ids", "created_at_from", "created_at_to", "fields", "limit"],
        )?;
        let query = required_text(arguments, "query", 512)?;
        let terms = search_terms(&query)?;
        let fields = fields(arguments)?;
        let from = optional_time(arguments, "created_at_from")?;
        let to = optional_time(arguments, "created_at_to")?;
        let ids = optional_ids(arguments)?;
        let (limit, _) = page(arguments, 20)?;
        let mut matches = Vec::new();
        for session in self.sessions()? {
            if ids.as_ref().is_some_and(|ids| !ids.contains(&session.id))
                || from.is_some_and(|from| session.created_at < from)
                || to.is_some_and(|to| session.created_at > to)
            {
                continue;
            }
            if let Some(found) = find_in_session(&session, &terms, &fields, None, None, None, None) {
                matches.push((latest_human(&session), session.id, found));
            }
        }
        matches.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
        let entries: Vec<Value> = matches
            .into_iter()
            .take(limit)
            .map(|(_, _, found)| found)
            .collect();
        Ok(output(json!({"matches": entries, "limit": limit})))
    }

    fn session_event_search(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        reject_unknown(
            arguments,
            &["session_id", "query", "fields", "seq_from", "seq_to", "time_from", "time_to", "limit"],
        )?;
        let session = self.session(arguments.get("session_id").and_then(Value::as_str))?;
        let query = required_text(arguments, "query", 512)?;
        let terms = search_terms(&query)?;
        let fields = fields(arguments)?;
        let seq_from = optional_usize(arguments, "seq_from")?;
        let seq_to = optional_usize(arguments, "seq_to")?;
        let time_from = optional_time(arguments, "time_from")?;
        let time_to = optional_time(arguments, "time_to")?;
        let (limit, _) = page(arguments, 50)?;
        let mut entries = Vec::new();
        for (index, message) in session.messages.iter().enumerate() {
            let seq = index + 1;
            if seq_from.is_some_and(|from| seq < from)
                || seq_to.is_some_and(|to| seq > to)
                || time_from.is_some_and(|from| event_time(message, &session) < from)
                || time_to.is_some_and(|to| event_time(message, &session) > to)
            {
                continue;
            }
            for (field, text) in message_fields(&session, index, message) {
                if fields.contains(field.as_str()) && matches_terms(&text, &terms) {
                    entries.push(json!({
                        "session_id": session.id,
                        "seq": seq,
                        "field": field,
                        "created_at": event_time(message, &session),
                        "snippet": snippet(&text, 500),
                    }));
                }
            }
        }
        entries.reverse();
        entries.truncate(limit);
        Ok(output(json!({"matches": entries, "limit": limit})))
    }

    fn session_event_read(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        reject_unknown(arguments, &["session_id", "seq", "before", "after"])?;
        let session = self.session(arguments.get("session_id").and_then(Value::as_str))?;
        let seq = required_usize(arguments, "seq")?;
        let before = optional_usize(arguments, "before")?.unwrap_or(0).min(20);
        let after = optional_usize(arguments, "after")?.unwrap_or(0).min(20);
        if seq == 0 || seq > session.messages.len() {
            return Err(ToolError::new(format!(
                "seq must be between 1 and {}",
                session.messages.len()
            )));
        }
        let index = seq - 1;
        let message = &session.messages[index];
        let raw = serde_json::to_value(message)
            .map_err(|error| ToolError::new(format!("could not encode event: {error}")))?;
        let mut visible = raw.clone();
        redact_attachments(&mut visible);
        let neighbors = |from: usize, to: usize| -> Vec<Value> {
            (from..to)
                .map(|index| event_summary(&session, index))
                .collect()
        };
        let before_start = index.saturating_sub(before);
        let after_end = (index + after + 1).min(session.messages.len());
        let mut result = output(json!({
            "session_id": session.id,
            "seq": seq,
            "event": visible,
            "before": neighbors(before_start, index),
            "after": neighbors(index + 1, after_end),
        }));
        result.programmatic_content = Some(json!({
            "session_id": session.id,
            "seq": seq,
            "event": raw,
        }));
        Ok(result)
    }

    fn session_event_trace(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        reject_unknown(arguments, &["session_id", "seq"])?;
        let session = self.session(arguments.get("session_id").and_then(Value::as_str))?;
        let seq = required_usize(arguments, "seq")?;
        if seq == 0 || seq > session.messages.len() {
            return Err(ToolError::new("event seq is outside this session"));
        }
        let index = seq - 1;
        let message = &session.messages[index];
        let mut relationships = Vec::new();
        for call in &message.tool_calls {
            let result_seq = session.messages.iter().enumerate().find_map(|(other_index, other)| {
                (other.role == Role::Tool && other.tool_call_id.as_deref() == Some(call.id.as_str()))
                    .then_some(other_index + 1)
            });
            relationships.push(json!({
                "type": "tool-call",
                "seq": seq,
                "call_id": call.id,
                "result_seq": result_seq,
            }));
        }
        if message.role == Role::Tool {
            if let Some(call_id) = &message.tool_call_id {
                let source_seq = session.messages.iter().enumerate().find_map(|(other_index, other)| {
                    other.tool_calls.iter().any(|call| &call.id == call_id).then_some(other_index + 1)
                });
                relationships.push(json!({
                    "type": "tool-result",
                    "seq": seq,
                    "call_id": call_id,
                    "source_seq": source_seq,
                }));
            }
        }
        Ok(output(json!({
            "session_id": session.id,
            "seq": seq,
            "event": event_summary(&session, index),
            "replacements": [],
            "replacement_history": "Mica discards incomplete turns instead of retaining replacement history.",
            "relationships": relationships,
        })))
    }

    fn session_trace(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        reject_unknown(arguments, &["session_id"])?;
        let session = self.session(arguments.get("session_id").and_then(Value::as_str))?;
        Ok(output(json!({
            "session_id": session.id,
            "lineage_root": session.id,
            "ancestors": [],
            "descendants": [],
            "note": "Mica sessions currently have no parent/child lineage; no relationships are invented."
        })))
    }
}

#[async_trait]
impl ToolExecutor for SessionQueryTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(vec![
            definition("list_workspace", "List the single local Mica workspace.", json!({"type":"object","properties":{"limit":{"type":"integer","minimum":1,"maximum":100},"offset":{"type":"integer","minimum":0}},"additionalProperties":false})),
            definition("list_session", "List local sessions by latest human prompt, newest first.", json!({"type":"object","properties":{"workspace_id":{"type":"string"},"archived":{"type":"boolean"},"limit":{"type":"integer","minimum":1,"maximum":100},"offset":{"type":"integer","minimum":0}},"additionalProperties":false})),
            definition("session_search", "Search local session titles, prompts, responses, thinking, and tool activity; one representative match per session.", search_schema(false)),
            definition("session_event_search", "Search events inside one local session with optional sequence/time bounds.", search_schema(true)),
            definition("session_event_read", "Read one full event and bounded neighboring summaries. Attachments are redacted visibly and raw only for programmatic callers.", json!({"type":"object","properties":{"session_id":{"type":"string"},"seq":{"type":"integer","minimum":1},"before":{"type":"integer","minimum":0,"maximum":20},"after":{"type":"integer","minimum":0,"maximum":20}},"required":["seq"],"additionalProperties":false})),
            definition("session_event_trace", "Read tool-call/result relationships for one event; Mica retains no replacement history.", json!({"type":"object","properties":{"session_id":{"type":"string"},"seq":{"type":"integer","minimum":1}},"required":["seq"],"additionalProperties":false})),
            definition("session_trace", "Read local lineage. Mica currently has no parent/child relationships and returns an explicit empty lineage.", json!({"type":"object","properties":{"session_id":{"type":"string"}},"additionalProperties":false})),
        ])
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let arguments: Value = serde_json::from_str(&call.arguments)
            .map_err(|error| ToolError::new(format!("invalid session-query arguments: {error}")))?;
        if !arguments.is_object() {
            return Err(ToolError::new("session-query arguments must be an object"));
        }
        match call.name.as_str() {
            "list_workspace" => self.list_workspace(&arguments),
            "list_session" => self.list_session(&arguments),
            "session_search" => self.session_search(&arguments),
            "session_event_search" => self.session_event_search(&arguments),
            "session_event_read" => self.session_event_read(&arguments),
            "session_event_trace" => self.session_event_trace(&arguments),
            "session_trace" => self.session_trace(&arguments),
            _ => Err(ToolError::new(format!("unknown session-query tool '{}'", call.name))),
        }
    }

    fn owns_tool(&self, name: &str) -> bool {
        matches!(
            name,
            "list_workspace"
                | "list_session"
                | "session_search"
                | "session_event_search"
                | "session_event_read"
                | "session_event_trace"
                | "session_trace"
        )
    }
}

fn definition(name: &str, description: &str, parameters: Value) -> ToolDefinition {
    ToolDefinition {
        name: name.into(),
        description: description.into(),
        parameters,
    }
}

fn search_schema(event: bool) -> Value {
    let mut properties = json!({
        "query": {"type":"string","minLength":1,"maxLength":512},
        "fields": {"type":"array","items":{"type":"string","enum":FIELDS},"uniqueItems":true},
        "limit": {"type":"integer","minimum":1,"maximum":100}
    });
    if event {
        properties["session_id"] = json!({"type":"string"});
        properties["seq_from"] = json!({"type":"integer","minimum":1});
        properties["seq_to"] = json!({"type":"integer","minimum":1});
        properties["time_from"] = json!({"type":"string"});
        properties["time_to"] = json!({"type":"string"});
    } else {
        properties["session_ids"] = json!({"type":"array","items":{"type":"string"},"maxItems":100});
        properties["created_at_from"] = json!({"type":"string"});
        properties["created_at_to"] = json!({"type":"string"});
    }
    json!({"type":"object","properties":properties,"required":["query"],"additionalProperties":false})
}

fn output(value: Value) -> ToolOutput {
    let mut content = serde_json::to_string(&value).unwrap_or_default();
    if content.len() > MAX_OUTPUT_BYTES {
        let mut end = MAX_OUTPUT_BYTES - 32;
        while !content.is_char_boundary(end) {
            end -= 1;
        }
        content.truncate(end);
        content.push_str("\n[session-query output truncated]");
    }
    ToolOutput::text(content).with_programmatic_content(value)
}

fn latest_human(session: &Session) -> DateTime<Utc> {
    session
        .messages
        .iter()
        .rev()
        .find(|message| message.role == Role::User && message.origin == MessageOrigin::Human)
        .and_then(|message| message.created_at)
        .unwrap_or(session.created_at)
}

fn event_time(message: &Message, session: &Session) -> DateTime<Utc> {
    message.created_at.unwrap_or(session.updated_at)
}

fn event_summary(session: &Session, index: usize) -> Value {
    let message = &session.messages[index];
    json!({
        "seq": index + 1,
        "role": message.role,
        "origin": message.origin,
        "name": message.name,
        "created_at": event_time(message, session),
        "snippet": snippet(&message.content, 240),
        "tool_calls": message.tool_calls.iter().map(|call| call.name.clone()).collect::<Vec<_>>(),
    })
}

fn message_fields(session: &Session, index: usize, message: &Message) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    if index == 0 {
        fields.push(("title".into(), session.title.clone()));
    }
    match message.role {
        Role::User if message.origin == MessageOrigin::Human => fields.push(("prompt".into(), message.content.clone())),
        Role::Assistant => fields.push(("response".into(), message.content.clone())),
        Role::System | Role::User | Role::Tool => {}
    }
    if let Some(reasoning) = &message.reasoning {
        fields.push(("thinking".into(), reasoning.clone()));
    }
    for call in &message.tool_calls {
        fields.push(("tool-call".into(), format!("{} {}", call.name, call.arguments)));
    }
    if message.role == Role::Tool {
        fields.push(("tool-result".into(), message.content.clone()));
    }
    fields
}

fn find_in_session(
    session: &Session,
    terms: &[String],
    fields: &HashSet<String>,
    seq_from: Option<usize>,
    seq_to: Option<usize>,
    time_from: Option<DateTime<Utc>>,
    time_to: Option<DateTime<Utc>>,
) -> Option<Value> {
    for (index, message) in session.messages.iter().enumerate().rev() {
        let seq = index + 1;
        if seq_from.is_some_and(|from| seq < from)
            || seq_to.is_some_and(|to| seq > to)
            || time_from.is_some_and(|from| event_time(message, session) < from)
            || time_to.is_some_and(|to| event_time(message, session) > to)
        {
            continue;
        }
        for (field, text) in message_fields(session, index, message) {
            if fields.contains(field.as_str()) && matches_terms(&text, terms) {
                return Some(json!({
                    "session_id": session.id,
                    "title": session.title,
                    "seq": seq,
                    "field": field,
                    "created_at": event_time(message, session),
                    "snippet": snippet(&text, 500),
                }));
            }
        }
    }
    if fields.contains("title") && matches_terms(&session.title, terms) {
        return Some(json!({
            "session_id": session.id,
            "title": session.title,
            "seq": 0,
            "field": "title",
            "created_at": session.created_at,
            "snippet": snippet(&session.title, 500),
        }));
    }
    None
}

fn search_terms(query: &str) -> Result<Vec<String>, ToolError> {
    let mut terms = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in query.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                if !current.is_empty() {
                    terms.push(current.to_lowercase());
                    current.clear();
                }
            }
            character if character.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    terms.push(current.to_lowercase());
                    current.clear();
                }
            }
            _ => current.push(character),
        }
    }
    if quoted {
        return Err(ToolError::new("search query has an unterminated quote"));
    }
    if !current.is_empty() {
        terms.push(current.to_lowercase());
    }
    if terms.is_empty() {
        return Err(ToolError::new("search query must contain at least one word or phrase"));
    }
    Ok(terms)
}

fn matches_terms(text: &str, terms: &[String]) -> bool {
    let text = text.to_lowercase();
    terms.iter().all(|term| text.contains(term))
}

fn fields(arguments: &Value) -> Result<HashSet<String>, ToolError> {
    match arguments.get("fields") {
        None => Ok(FIELDS.iter().map(|field| field.to_string()).collect()),
        Some(value) => {
            let values = value
                .as_array()
                .ok_or_else(|| ToolError::new("fields must be an array"))?;
            let mut fields = HashSet::new();
            for value in values {
                let field = value
                    .as_str()
                    .filter(|field| FIELDS.contains(field))
                    .ok_or_else(|| ToolError::new("unknown session search field"))?;
                fields.insert(field.to_string());
            }
            if fields.is_empty() {
                return Err(ToolError::new("fields must not be empty"));
            }
            Ok(fields)
        }
    }
}

fn snippet(text: &str, maximum: usize) -> String {
    if text.len() <= maximum {
        return text.to_string();
    }
    let mut end = maximum;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &text[..end])
}

fn redact_attachments(value: &mut Value) {
    if let Some(attachments) = value.get_mut("attachments").and_then(Value::as_array_mut) {
        for attachment in attachments {
            let length = attachment
                .get("data")
                .and_then(Value::as_str)
                .map(str::len);
            if let Some(length) = length {
                attachment["data"] = Value::String(format!(
                    "[binary attachment: {length} base64 characters; available to programmatic callers]"
                ));
            }
        }
    }
}

fn parse_session_id(value: &str) -> Result<Uuid, ToolError> {
    Uuid::parse_str(value).map_err(|_| ToolError::new(format!("invalid session id '{value}'")))
}

fn optional_ids(arguments: &Value) -> Result<Option<HashSet<Uuid>>, ToolError> {
    let Some(value) = arguments.get("session_ids") else {
        return Ok(None);
    };
    let values = value
        .as_array()
        .ok_or_else(|| ToolError::new("session_ids must be an array"))?;
    if values.len() > 100 {
        return Err(ToolError::new("session_ids accepts at most 100 IDs"));
    }
    values
        .iter()
        .map(|value| {
            value
                .as_str()
                .ok_or_else(|| ToolError::new("session_ids must contain strings"))
                .and_then(parse_session_id)
        })
        .collect::<Result<HashSet<_>, _>>()
        .map(Some)
}

fn optional_time(arguments: &Value, key: &str) -> Result<Option<DateTime<Utc>>, ToolError> {
    match arguments.get(key) {
        None => Ok(None),
        Some(value) => {
            let value = value
                .as_str()
                .ok_or_else(|| ToolError::new(format!("{key} must be an ISO 8601 string")))?;
            DateTime::parse_from_rfc3339(value)
                .map(|time| Some(time.with_timezone(&Utc)))
                .map_err(|_| ToolError::new(format!("{key} must be timezone-qualified ISO 8601")))
        }
    }
}

fn required_text(arguments: &Value, key: &str, maximum: usize) -> Result<String, ToolError> {
    let value = arguments
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::new(format!("missing string argument '{key}'")))?;
    if value.is_empty() || value.len() > maximum {
        return Err(ToolError::new(format!("'{key}' must contain 1..={maximum} bytes")));
    }
    Ok(value.to_string())
}

fn required_usize(arguments: &Value, key: &str) -> Result<usize, ToolError> {
    arguments
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| ToolError::new(format!("'{key}' must be a positive integer")))
}

fn optional_usize(arguments: &Value, key: &str) -> Result<Option<usize>, ToolError> {
    match arguments.get(key) {
        None => Ok(None),
        Some(_) => required_usize(arguments, key).map(Some),
    }
}

fn page(arguments: &Value, default_limit: usize) -> Result<(usize, usize), ToolError> {
    let limit = match arguments.get("limit") {
        None => default_limit,
        Some(_) => required_usize(arguments, "limit")?,
    };
    if limit == 0 || limit > 100 {
        return Err(ToolError::new("limit must be between 1 and 100"));
    }
    let offset = optional_usize(arguments, "offset")?.unwrap_or(0);
    Ok((limit, offset))
}

fn reject_unknown(arguments: &Value, allowed: &[&str]) -> Result<(), ToolError> {
    let object = arguments
        .as_object()
        .ok_or_else(|| ToolError::new("arguments must be an object"))?;
    if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(ToolError::new(format!("unsupported session-query argument '{key}'")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mica_domain::config::ProviderKind;

    fn call(name: &str, arguments: Value) -> ToolCall {
        ToolCall {
            id: format!("test-{name}"),
            name: name.into(),
            arguments: arguments.to_string(),
        }
    }

    fn fixture() -> (tempfile::TempDir, SessionStore, Uuid, Uuid) {
        let temp = tempfile::tempdir().unwrap();
        let store = SessionStore::new(temp.path().join("sessions"));
        let mut first = Session::new(ProviderKind::LmStudio, "local");
        first.title = "News research".into();
        let mut prompt = Message::user("Current news in Germany");
        prompt.created_at = Some(DateTime::parse_from_rfc3339("2026-01-02T03:04:05Z").unwrap().with_timezone(&Utc));
        let call = ToolCall {
            id: "call-1".into(),
            name: "read".into(),
            arguments: "{\"path\":\"news.txt\"}".into(),
        };
        let assistant = Message::assistant("Reading").with_tool_calls(vec![call]);
        let result = Message::tool("call-1", "read", "Headline");
        first.messages = vec![prompt, assistant, result];
        store.save(&first).unwrap();
        let mut second = Session::new(ProviderKind::LmStudio, "local");
        second.created_at = DateTime::parse_from_rfc3339("2025-01-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        store.save(&second).unwrap();
        (temp, store, first.id, second.id)
    }

    #[tokio::test]
    async fn lists_searches_and_traces_real_session_events() {
        let (_temp, store, first, _second) = fixture();
        let tools = SessionQueryTools::new(store, first);
        let workspaces = tools.call_tool(&call("list_workspace", json!({}))).await.unwrap();
        assert!(workspaces.content.contains(WORKSPACE_ID));
        let sessions = tools.call_tool(&call("list_session", json!({"limit": 1}))).await.unwrap();
        assert!(sessions.content.contains("News research"));

        let found = tools
            .call_tool(&call("session_search", json!({"query": "\"news in germany\""})))
            .await
            .unwrap();
        assert!(found.content.contains("prompt"));
        let read = tools
            .call_tool(&call("session_event_read", json!({"seq": 3, "before": 1})))
            .await
            .unwrap();
        assert!(read.content.contains("Headline"));
        assert!(read.programmatic_content.is_some());
        let trace = tools
            .call_tool(&call("session_event_trace", json!({"seq": 3})))
            .await
            .unwrap();
        assert!(trace.content.contains("\"source_seq\":2"));
        assert!(trace.content.contains("replacement_history"));
        let lineage = tools.call_tool(&call("session_trace", json!({}))).await.unwrap();
        assert!(lineage.content.contains("no parent/child lineage"));
    }

    #[tokio::test]
    async fn rejects_invalid_filters_and_event_bounds() {
        let (_temp, store, first, _second) = fixture();
        let tools = SessionQueryTools::new(store, first);
        assert!(tools.call_tool(&call("list_session", json!({"archived": true}))).await.is_err());
        assert!(tools.call_tool(&call("session_event_read", json!({"seq": 99}))).await.is_err());
        assert!(tools.call_tool(&call("session_search", json!({"query": "unterminated\""}))).await.is_err());
        assert!(tools.call_tool(&call("session_search", json!({"query": "news", "parent_session_ids": []}))).await.is_err());
    }
}
