use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::approval::{ApprovalBroker, QuestionAnswer, QuestionOption, UserQuestion};
use crate::engine::{ToolError, ToolExecutor};

const MAX_QUESTIONS: usize = 8;
const MAX_OPTIONS: usize = 8;
const MAX_ID_BYTES: usize = 128;
const MAX_QUESTION_BYTES: usize = 4_096;
const MAX_LABEL_BYTES: usize = 256;
const MAX_OPTION_DESCRIPTION_BYTES: usize = 1_024;
const MAX_CUSTOM_BYTES: usize = 2_048;

#[derive(Clone)]
pub struct AskUserQuestionTools {
    broker: Arc<ApprovalBroker>,
    session_id: Uuid,
    generation: Uuid,
    skipped: Arc<Mutex<HashSet<String>>>,
}

impl AskUserQuestionTools {
    pub fn new(broker: Arc<ApprovalBroker>, session_id: Uuid, generation: Uuid) -> Self {
        Self {
            broker,
            session_id,
            generation,
            skipped: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    async fn ask(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let questions = parse_questions(&call.arguments)?;
        let skipped = self
            .skipped
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let pending: Vec<UserQuestion> = questions
            .iter()
            .filter(|question| !skipped.contains(&question.id))
            .cloned()
            .collect();
        let mut answers = if pending.is_empty() {
            Vec::new()
        } else {
            self.broker
                .ask(self.session_id, self.generation, pending.clone())
                .await?
        };
        if !pending.is_empty() && answers.is_empty() {
            let mut skipped = self
                .skipped
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for question in &pending {
                skipped.insert(question.id.clone());
            }
        } else if !pending.is_empty() {
            validate_answers(&pending, &answers)?;
            let mut skipped = self
                .skipped
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for answer in &mut answers {
                answer.custom = answer.custom.take().and_then(|custom| {
                    let custom = custom.trim().to_string();
                    (!custom.is_empty()).then_some(custom)
                });
                if answer.selected.is_empty() && answer.custom.is_none() {
                    skipped.insert(answer.id.clone());
                }
            }
        }
        let mut all_answers = Vec::with_capacity(questions.len());
        for question in &questions {
            if let Some(answer) = answers.iter().find(|answer| answer.id == question.id) {
                all_answers.push(answer.clone());
            } else {
                all_answers.push(QuestionAnswer {
                    id: question.id.clone(),
                    selected: Vec::new(),
                    custom: None,
                });
            }
        }
        let payload = json!({
            "answers": all_answers.iter().map(|answer| json!({
                "id": answer.id,
                "selected": answer.selected,
                "custom": answer.custom,
            })).collect::<Vec<_>>(),
        });
        let skipped_any = all_answers
            .iter()
            .any(|answer| answer.selected.is_empty() && answer.custom.is_none());
        let notice = if skipped_any {
            " Empty selections are skips, not denial, permission, or confirmation; do not ask those IDs again in this turn."
        } else {
            ""
        };
        Ok(ToolOutput::text(format!(
            "User question results: {}{notice}",
            serde_json::to_string(&payload).unwrap_or_default()
        ))
        .with_programmatic_content(payload))
    }
}

#[async_trait]
impl ToolExecutor for AskUserQuestionTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(vec![ToolDefinition {
            name: "ask_user_question".into(),
            description: "Ask concise blocking questions with stable IDs, options, multi_select, and custom text. An empty selected list with no custom text means SKIP: continue without that answer, do not ask that ID again this turn, and never treat skip as denial, permission, or confirmation. Timed mode and late answers are not supported.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "questions": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": MAX_QUESTIONS,
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": {"type": "string", "minLength": 1, "maxLength": MAX_ID_BYTES},
                                "question": {"type": "string", "minLength": 1, "maxLength": MAX_QUESTION_BYTES},
                                "header": {"type": "string", "maxLength": MAX_ID_BYTES},
                                "options": {
                                    "type": "array",
                                    "maxItems": MAX_OPTIONS,
                                    "items": {
                                        "type": "object",
                                        "properties": {
                                            "label": {"type": "string", "minLength": 1, "maxLength": MAX_LABEL_BYTES},
                                            "description": {"type": "string", "maxLength": MAX_OPTION_DESCRIPTION_BYTES}
                                        },
                                        "required": ["label"]
                                    }
                                },
                                "multi_select": {"type": "boolean", "default": false}
                            },
                            "required": ["id", "question"]
                        }
                    }
                },
                "required": ["questions"]
            }),
        }])
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        if call.name != "ask_user_question" {
            return Err(ToolError::new(format!(
                "tool '{}' is not available from ask_user_question",
                call.name
            )));
        }
        self.ask(call).await
    }

    fn owns_tool(&self, name: &str) -> bool {
        name == "ask_user_question"
    }
}

fn parse_questions(source: &str) -> Result<Vec<UserQuestion>, ToolError> {
    let value: Value = serde_json::from_str(source)
        .map_err(|error| ToolError::new(format!("invalid question arguments: {error}")))?;
    let object = value
        .as_object()
        .ok_or_else(|| ToolError::new("question arguments must be an object"))?;
    reject_unknown(object, &["questions"])?;
    let items = object
        .get("questions")
        .and_then(Value::as_array)
        .ok_or_else(|| ToolError::new("ask_user_question requires a questions array"))?;
    if items.is_empty() || items.len() > MAX_QUESTIONS {
        return Err(ToolError::new(format!(
            "ask_user_question requires between 1 and {MAX_QUESTIONS} questions"
        )));
    }
    let mut questions = Vec::with_capacity(items.len());
    let mut ids = HashSet::new();
    for item in items {
        let item = item
            .as_object()
            .ok_or_else(|| ToolError::new("each question must be an object"))?;
        reject_unknown(item, &["id", "question", "header", "options", "multi_select"])?;
        let id = required_text(item, "id", MAX_ID_BYTES)?;
        if !ids.insert(id.clone()) {
            return Err(ToolError::new(format!("duplicate question id '{id}'")));
        }
        let question = required_text(item, "question", MAX_QUESTION_BYTES)?;
        let header = optional_text(item, "header", MAX_ID_BYTES)?.unwrap_or_else(|| id.clone());
        let multi_select = match item.get("multi_select") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(value)) => *value,
            Some(_) => return Err(ToolError::new("multi_select must be a boolean")),
        };
        let mut options = Vec::new();
        let mut labels = HashSet::new();
        if let Some(value) = item.get("options") {
            let entries = value
                .as_array()
                .ok_or_else(|| ToolError::new("options must be an array"))?;
            if entries.len() > MAX_OPTIONS {
                return Err(ToolError::new(format!("at most {MAX_OPTIONS} options are allowed")));
            }
            for entry in entries {
                let entry = entry
                    .as_object()
                    .ok_or_else(|| ToolError::new("each option must be an object"))?;
                reject_unknown(entry, &["label", "description"])?;
                let label = required_text(entry, "label", MAX_LABEL_BYTES)?;
                if !labels.insert(label.clone()) {
                    return Err(ToolError::new(format!("duplicate option label '{label}'")));
                }
                let description = optional_text(entry, "description", MAX_OPTION_DESCRIPTION_BYTES)?
                    .unwrap_or_default();
                options.push(QuestionOption { label, description });
            }
        }
        questions.push(UserQuestion {
            id,
            header,
            question,
            options,
            multi_select,
        });
    }
    Ok(questions)
}

fn validate_answers(
    questions: &[UserQuestion],
    answers: &[QuestionAnswer],
) -> Result<(), ToolError> {
    if answers.len() != questions.len() {
        return Err(ToolError::new("question response count does not match the request"));
    }
    let mut ids = HashSet::new();
    for answer in answers {
        if !ids.insert(answer.id.clone()) {
            return Err(ToolError::new("duplicate question response id"));
        }
        let question = questions
            .iter()
            .find(|question| question.id == answer.id)
            .ok_or_else(|| ToolError::new("answer contains an unknown question id"))?;
        if answer.selected.len() > question.options.len()
            || (!question.multi_select && answer.selected.len() > 1)
        {
            return Err(ToolError::new("answer selects too many options"));
        }
        let mut selected = HashSet::new();
        for label in &answer.selected {
            if !question.options.iter().any(|option| &option.label == label)
                || !selected.insert(label.clone())
            {
                return Err(ToolError::new("answer contains an unknown or duplicate option"));
            }
        }
        if answer.custom.as_ref().is_some_and(|custom| custom.len() > MAX_CUSTOM_BYTES) {
            return Err(ToolError::new("custom answer is too long"));
        }
    }
    Ok(())
}

fn reject_unknown(object: &Map<String, Value>, allowed: &[&str]) -> Result<(), ToolError> {
    if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(ToolError::new(format!(
            "unsupported question argument '{key}'; timed mode and late answers are not supported"
        )));
    }
    Ok(())
}

fn required_text(
    object: &Map<String, Value>,
    key: &str,
    maximum: usize,
) -> Result<String, ToolError> {
    let value = optional_text(object, key, maximum)?
        .ok_or_else(|| ToolError::new(format!("missing string argument '{key}'")))?;
    if value.is_empty() {
        return Err(ToolError::new(format!("'{key}' must not be empty")));
    }
    Ok(value)
}

fn optional_text(
    object: &Map<String, Value>,
    key: &str,
    maximum: usize,
) -> Result<Option<String>, ToolError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if value.len() <= maximum => {
            Ok(Some(value.trim().to_string()))
        }
        Some(Value::String(_)) => Err(ToolError::new(format!("'{key}' exceeds {maximum} bytes"))),
        Some(_) => Err(ToolError::new(format!("'{key}' must be a string"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval::ApprovalResponse;
    use std::time::Duration;

    fn call(value: Value) -> ToolCall {
        ToolCall {
            id: "question-test".into(),
            name: "ask_user_question".into(),
            arguments: value.to_string(),
        }
    }

    fn questions() -> Value {
        json!({"questions": [{
            "id": "mode",
            "header": "Modus",
            "question": "Welcher Modus?",
            "options": [{"label": "A", "description": "Option A"}, {"label": "B"}],
            "multi_select": false
        }]})
    }

    #[tokio::test]
    async fn answers_skip_and_repeat_suppression_are_not_errors() {
        let broker = Arc::new(ApprovalBroker::new());
        let tools = AskUserQuestionTools::new(broker.clone(), Uuid::new_v4(), Uuid::new_v4());
        let waiter = {
            let tools = tools.clone();
            tokio::spawn(async move { tools.call_tool(&call(questions())).await })
        };
        tokio::time::sleep(Duration::from_millis(5)).await;
        let request = broker.try_recv().unwrap();
        assert!(request.respond_with(ApprovalResponse::Answers(vec![QuestionAnswer {
            id: "mode".into(),
            selected: vec![],
            custom: None,
        }])));
        let output = waiter.await.unwrap().unwrap();
        assert!(output.content.contains("skips, not denial"));
        assert!(output.programmatic_content.is_some());

        let output = tools.call_tool(&call(questions())).await.unwrap();
        assert!(output.content.contains("User question results"));
        assert!(broker.try_recv().is_none());
    }

    #[tokio::test]
    async fn entire_skip_and_timed_mode_are_handled_explicitly() {
        let broker = Arc::new(ApprovalBroker::new());
        let tools = AskUserQuestionTools::new(broker.clone(), Uuid::new_v4(), Uuid::new_v4());
        let waiter = {
            let tools = tools.clone();
            tokio::spawn(async move { tools.call_tool(&call(questions())).await })
        };
        tokio::time::sleep(Duration::from_millis(5)).await;
        let request = broker.try_recv().unwrap();
        assert!(request.respond_with(ApprovalResponse::Skip));
        assert!(waiter.await.unwrap().is_ok());

        let mut timed = questions();
        timed["mode"] = Value::String("timed".into());
        let error = tools.call_tool(&call(timed)).await.unwrap_err();
        assert!(error.to_string().contains("timed mode"));
    }

    #[test]
    fn schemas_reject_duplicate_ids_and_invalid_answers() {
        let mut value = questions();
        let duplicate = value["questions"][0].clone();
        value["questions"].as_array_mut().unwrap().push(duplicate);
        assert!(parse_questions(&value.to_string()).unwrap_err().to_string().contains("duplicate"));
        let parsed = parse_questions(&questions().to_string()).unwrap();
        let invalid = vec![QuestionAnswer {
            id: "mode".into(),
            selected: vec!["A".into(), "B".into()],
            custom: None,
        }];
        assert!(validate_answers(&parsed, &invalid).is_err());
    }
}
