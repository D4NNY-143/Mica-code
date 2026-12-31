use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use mica_domain::chat::{
    Message, ToolCall, ToolCatalog, ToolDefinition, ToolOutput,
};
use mica_domain::runtime_prompt::plan_system_message;
use mica_domain::session::SessionStore;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::approval::{ApprovalBroker, QuestionAnswer, QuestionOption, UserQuestion};
use crate::engine::{ToolError, ToolExecutor};

const MAX_PLAN_BYTES: usize = 32_000;
const MAX_FEEDBACK_BYTES: usize = 4_096;
const REVIEW_ID: &str = "plan-review";
const APPROVE_LABEL: &str = "Freigeben";
const KEEP_PLANNING_LABEL: &str = "Weiter planen";

#[derive(Debug)]
pub struct PlanModeState {
    session_id: Uuid,
    generation: Uuid,
    active: bool,
    pending_exit: bool,
}

impl PlanModeState {
    pub fn new(session_id: Uuid, generation: Uuid, active: bool) -> Self {
        Self {
            session_id,
            generation,
            active,
            pending_exit: false,
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn pending_exit(&self) -> bool {
        self.pending_exit
    }

    fn lock(state: &Arc<Mutex<Self>>, session_id: Uuid, generation: Uuid) -> Result<MutexGuard<'_, Self>, ToolError> {
        let state = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.session_id != session_id || state.generation != generation {
            return Err(ToolError::new(
                "PLAN_REVIEW_INTERRUPTED: plan state belongs to another turn",
            ));
        }
        Ok(state)
    }
}

#[derive(Clone)]
pub struct PlanModeTools {
    inner: Arc<dyn ToolExecutor>,
    state: Arc<Mutex<PlanModeState>>,
    broker: Arc<ApprovalBroker>,
    session_store: SessionStore,
    session_id: Uuid,
    generation: Uuid,
}

impl PlanModeTools {
    pub fn new(
        inner: Arc<dyn ToolExecutor>,
        state: Arc<Mutex<PlanModeState>>,
        broker: Arc<ApprovalBroker>,
        session_store: SessionStore,
        session_id: Uuid,
        generation: Uuid,
    ) -> Self {
        Self {
            inner,
            state,
            broker,
            session_store,
            session_id,
            generation,
        }
    }

    fn snapshot(&self) -> Result<(bool, bool), ToolError> {
        let state = PlanModeState::lock(&self.state, self.session_id, self.generation)?;
        Ok((state.active, state.pending_exit))
    }

    async fn exit(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let plan = parse_plan(&call.arguments)?;
        let (active, pending_exit) = self.snapshot()?;
        if !active {
            return Err(ToolError::new(
                "PLAN_NOT_ACTIVE: exit_plan_mode requires an active plan mode",
            ));
        }
        if pending_exit {
            return Ok(approved_output());
        }
        let question = UserQuestion {
            id: REVIEW_ID.into(),
            header: "Plan Mode".into(),
            question: format!(
                "Prüfe den vollständigen Plan:\n\n{plan}\n\nWie möchtest du fortfahren?"
            ),
            options: vec![
                QuestionOption {
                    label: APPROVE_LABEL.into(),
                    description: "Plan Mode erst am nächsten Schritt verlassen und dann ausführen.".into(),
                },
                QuestionOption {
                    label: KEEP_PLANNING_LABEL.into(),
                    description: "Optional Feedback eingeben und den Plan überarbeiten.".into(),
                },
            ],
            multi_select: false,
        };
        let answers = self
            .broker
            .review(self.session_id, self.generation, vec![question])
            .await?;
        let Some(answers) = answers else {
            return Ok(ToolOutput::text(
                "Plan review dismissed; plan mode remains active and the turn is concluded.",
            )
            .with_programmatic_content(json!({"approved": false, "dismissed": true}))
            .conclude_turn());
        };
        let answer = validate_review_answer(answers)?;
        if answer.selected.iter().any(|label| label == APPROVE_LABEL) {
            let mut state = PlanModeState::lock(&self.state, self.session_id, self.generation)?;
            if !state.active {
                return Err(ToolError::new("PLAN_NOT_ACTIVE: plan mode changed during review"));
            }
            state.pending_exit = true;
            drop(state);
            return Ok(approved_output());
        }
        let feedback = answer
            .custom
            .as_deref()
            .map(str::trim)
            .filter(|feedback| !feedback.is_empty())
            .unwrap_or("Der Benutzer möchte eine Überarbeitung des Plans.")
            .to_string();
        Err(ToolError::new(format!(
            "PLAN_REVISION_REQUESTED: {feedback}"
        )))
    }

    fn persist_pending_exit(&self) -> Result<(), ToolError> {
        let pending = self.snapshot()?.1;
        if !pending {
            return Ok(());
        }
        let mut session = self
            .session_store
            .load(self.session_id)
            .map_err(|error| ToolError::new(format!("could not load session for plan exit: {error}")))?;
        session.plan_mode = false;
        self.session_store
            .save(&session)
            .map_err(|error| ToolError::new(format!("could not persist plan exit: {error}")))?;
        let mut state = PlanModeState::lock(&self.state, self.session_id, self.generation)?;
        state.active = false;
        state.pending_exit = false;
        Ok(())
    }
}

#[async_trait]
impl ToolExecutor for PlanModeTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        let mut tools = self.inner.list_tools().await?;
        add_exit_definition(&mut tools)?;
        Ok(tools)
    }

    async fn list_tool_catalog(&self) -> Result<ToolCatalog, ToolError> {
        let mut catalog = self.inner.list_tool_catalog().await?;
        add_exit_definition(&mut catalog.tools)?;
        Ok(catalog)
    }

    async fn begin_step(&self, step: usize) -> Result<(), ToolError> {
        self.inner.begin_step(step).await?;
        self.persist_pending_exit()
    }

    async fn context_messages(&self) -> Vec<Message> {
        let mut messages = self.inner.context_messages().await;
        match self.snapshot() {
            Ok((true, _)) | Err(_) => messages.push(plan_system_message()),
            Ok((false, _)) => {}
        }
        messages
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        if call.name == "exit_plan_mode" {
            return self.exit(call).await;
        }
        let (active, _) = self.snapshot()?;
        if active && !is_read_only_call(call) {
            return Err(ToolError::new(format!(
                "PLAN_READ_ONLY: tool '{}' is blocked while plan mode is active; no action was performed",
                call.name
            )));
        }
        self.inner.call_tool(call).await
    }

    fn owns_tool(&self, name: &str) -> bool {
        name == "exit_plan_mode" || self.inner.owns_tool(name)
    }
}

fn approved_output() -> ToolOutput {
    ToolOutput::text(
        "Plan approved. Plan mode remains active for the rest of this step and deactivates at the next step boundary.",
    )
    .with_programmatic_content(json!({"approved": true, "pending_next_step": true}))
}

fn add_exit_definition(tools: &mut Vec<ToolDefinition>) -> Result<(), ToolError> {
    if tools.iter().any(|tool| tool.name == "exit_plan_mode") {
        return Err(ToolError::new("duplicate exit_plan_mode tool definition"));
    }
    tools.push(ToolDefinition {
        name: "exit_plan_mode".into(),
        description: "Use only in plan mode. Present the complete markdown plan for user review. Approval deactivates the read-only guard at the next step boundary; keep-planning returns feedback for revision. Outside plan mode this call rejects with PLAN_NOT_ACTIVE.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "plan": {
                    "type": "string",
                    "minLength": 3,
                    "maxLength": MAX_PLAN_BYTES,
                    "description": "Complete markdown plan whose first line is a nonempty # heading."
                }
            },
            "required": ["plan"],
            "additionalProperties": false
        }),
    });
    Ok(())
}

fn parse_plan(source: &str) -> Result<String, ToolError> {
    let value: Value = serde_json::from_str(source)
        .map_err(|error| ToolError::new(format!("invalid exit_plan_mode arguments: {error}")))?;
    let object = value
        .as_object()
        .ok_or_else(|| ToolError::new("exit_plan_mode arguments must be an object"))?;
    if object.keys().any(|key| key != "plan") {
        return Err(ToolError::new("exit_plan_mode accepts only the plan argument"));
    }
    let plan = object
        .get("plan")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::new("exit_plan_mode requires a string plan"))?;
    if plan.len() > MAX_PLAN_BYTES {
        return Err(ToolError::new("plan is too long"));
    }
    let first_line = plan.lines().next().unwrap_or_default();
    if !first_line.starts_with("# ") || first_line.trim_start_matches("# ").trim().is_empty() {
        return Err(ToolError::new(
            "plan must be complete markdown beginning with a nonempty # heading",
        ));
    }
    Ok(plan.to_string())
}

fn validate_review_answer(answers: Vec<QuestionAnswer>) -> Result<QuestionAnswer, ToolError> {
    if answers.len() != 1 || answers[0].id != REVIEW_ID {
        return Err(ToolError::new("PLAN_REVIEW_INTERRUPTED: invalid review answer"));
    }
    let answer = answers.into_iter().next().expect("length checked");
    if answer.selected.len() > 1
        || answer
            .selected
            .iter()
            .any(|label| label != APPROVE_LABEL && label != KEEP_PLANNING_LABEL)
        || answer.custom.as_ref().is_some_and(|custom| custom.len() > MAX_FEEDBACK_BYTES)
    {
        return Err(ToolError::new("PLAN_REVIEW_INTERRUPTED: invalid review selection"));
    }
    if answer.selected.iter().any(|label| label == APPROVE_LABEL)
        && (answer.selected.len() != 1
            || answer.custom.as_ref().is_some_and(|custom| !custom.trim().is_empty()))
    {
        return Err(ToolError::new(
            "PLAN_REVIEW_INTERRUPTED: approval cannot be combined with revision feedback",
        ));
    }
    if answer.selected.is_empty() && answer.custom.as_ref().is_none_or(|custom| custom.trim().is_empty()) {
        return Err(ToolError::new(
            "PLAN_REVIEW_INTERRUPTED: empty review answer is not an approval",
        ));
    }
    Ok(answer)
}

fn is_read_only_call(call: &ToolCall) -> bool {
    match call.name.as_str() {
        "read" | "read_image" | "glob" | "grep" | "pdf_read" | "get_goal"
        | "list_workspace" | "list_session" | "session_search" | "session_event_search"
        | "session_event_read" | "session_event_trace" | "session_trace"
        | "schedule_list" | "schedule_view" | "list_mcp_resources"
        | "list_mcp_resource_templates" | "read_mcp_resource" | "ask_user_question"
        | "computer_screenshot" | "computer_windows" | "skill" | "exa__web_search_exa"
        | "exa__web_fetch_exa" => true,
        "str_replace_editor" => serde_json::from_str::<Value>(&call.arguments)
            .ok()
            .and_then(|value| value.get("command").and_then(Value::as_str).map(str::to_string))
            .is_some_and(|command| command == "view"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::approval::ApprovalResponse;
    use mica_domain::chat::ToolDefinition;
    use mica_domain::session::Session;
    use mica_domain::ProviderKind;

    use super::*;

    #[derive(Clone, Default)]
    struct FakeTools {
        calls: Arc<Mutex<Vec<String>>>,
    }

    #[async_trait]
    impl ToolExecutor for FakeTools {
        async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
            Ok(["read", "write", "run_code", "str_replace_editor"]
                .into_iter()
                .map(|name| ToolDefinition {
                    name: name.into(),
                    description: name.into(),
                    parameters: json!({"type": "object"}),
                })
                .collect())
        }

        async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
            self.calls.lock().unwrap().push(call.name.clone());
            Ok(ToolOutput::text("inner call"))
        }

        fn owns_tool(&self, name: &str) -> bool {
            matches!(name, "read" | "write" | "run_code" | "str_replace_editor")
        }
    }

    fn call(name: &str, arguments: Value) -> ToolCall {
        ToolCall {
            id: format!("test-{name}"),
            name: name.into(),
            arguments: arguments.to_string(),
        }
    }

    fn plan_call() -> ToolCall {
        call("exit_plan_mode", json!({"plan": "# Testplan\n\n1. Lesen\n2. Prüfen"}))
    }

    fn setup(active: bool) -> (tempfile::TempDir, Arc<ApprovalBroker>, Arc<Mutex<PlanModeState>>, PlanModeTools, FakeTools, Uuid, Uuid) {
        let temp = tempfile::tempdir().unwrap();
        let store = SessionStore::new(temp.path().to_path_buf());
        let mut session = Session::new(ProviderKind::LmStudio, "local");
        session.plan_mode = active;
        store.save(&session).unwrap();
        let session_id = session.id;
        let generation = Uuid::new_v4();
        let state = Arc::new(Mutex::new(PlanModeState::new(session_id, generation, active)));
        let broker = Arc::new(ApprovalBroker::new());
        let inner = FakeTools::default();
        let tools = PlanModeTools::new(
            Arc::new(inner.clone()),
            state.clone(),
            broker.clone(),
            store,
            session_id,
            generation,
        );
        (temp, broker, state, tools, inner, session_id, generation)
    }

    async fn respond_next(broker: &ApprovalBroker, response: ApprovalResponse) {
        for _ in 0..200 {
            if let Some(request) = broker.try_recv() {
                assert!(request.respond_with(response));
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("review request was not delivered");
    }

    #[tokio::test]
    async fn hard_guard_blocks_writes_and_code_before_the_inner_executor() {
        let (_temp, _broker, _state, tools, inner, _, _) = setup(true);
        for call in [
            call("write", json!({"path": "x", "content": "x"})),
            call("run_code", json!({"code": "return 1"})),
            call("str_replace_editor", json!({"command": "create", "path": "x"})),
        ] {
            let error = tools.call_tool(&call).await.unwrap_err();
            assert!(error.to_string().contains("PLAN_READ_ONLY"));
        }
        assert!(inner.calls.lock().unwrap().is_empty());
        tools.call_tool(&call("read", json!({"path": "x"}))).await.unwrap();
        tools
            .call_tool(&call("str_replace_editor", json!({"command": "view", "path": "x"})))
            .await
            .unwrap();
        assert_eq!(&*inner.calls.lock().unwrap(), &["read", "str_replace_editor"]);
        assert!(tools.list_tools().await.unwrap().iter().any(|tool| tool.name == "exit_plan_mode"));
    }

    #[tokio::test]
    async fn approval_is_deferred_to_the_next_step_and_persisted() {
        let (_temp, broker, state, tools, inner, session_id, _) = setup(true);
        let call_task = {
            let tools = tools.clone();
            tokio::spawn(async move { tools.call_tool(&plan_call()).await })
        };
        respond_next(&broker, ApprovalResponse::Answers(vec![QuestionAnswer {
            id: REVIEW_ID.into(),
            selected: vec![APPROVE_LABEL.into()],
            custom: None,
        }])).await;
        let output = call_task.await.unwrap().unwrap();
        assert_eq!(output.programmatic_content.unwrap()["approved"], true);
        assert!(state.lock().unwrap().active());
        assert!(state.lock().unwrap().pending_exit());
        assert!(tools.call_tool(&call("write", json!({}))).await.is_err());
        assert!(inner.calls.lock().unwrap().is_empty());

        tools.begin_step(1).await.unwrap();
        assert!(!state.lock().unwrap().active());
        assert!(!state.lock().unwrap().pending_exit());
        let store = SessionStore::new(_temp.path().to_path_buf());
        assert!(!store.load(session_id).unwrap().plan_mode);
        tools.call_tool(&call("write", json!({}))).await.unwrap();
        assert_eq!(&*inner.calls.lock().unwrap(), &["write"]);
    }

    #[tokio::test]
    async fn revision_and_dismissal_never_exit_plan_mode() {
        let (_temp, broker, state, tools, _, _, _) = setup(true);
        let revision = {
            let tools = tools.clone();
            tokio::spawn(async move { tools.call_tool(&plan_call()).await })
        };
        respond_next(&broker, ApprovalResponse::Answers(vec![QuestionAnswer {
            id: REVIEW_ID.into(),
            selected: vec![KEEP_PLANNING_LABEL.into()],
            custom: Some("Mehr Randfälle".into()),
        }])).await;
        let error = revision.await.unwrap().unwrap_err();
        assert!(error.to_string().contains("PLAN_REVISION_REQUESTED"));
        assert!(error.to_string().contains("Mehr Randfälle"));
        tools.begin_step(1).await.unwrap();
        assert!(state.lock().unwrap().active());

        let dismissed = {
            let tools = tools.clone();
            tokio::spawn(async move { tools.call_tool(&plan_call()).await })
        };
        respond_next(&broker, ApprovalResponse::Skip).await;
        let output = dismissed.await.unwrap().unwrap();
        assert!(output.conclude_turn);
        assert!(state.lock().unwrap().active());
    }

    #[tokio::test]
    async fn inactive_exit_and_invalid_plans_fail_closed() {
        let (_temp, _broker, _state, tools, inner, _, _) = setup(false);
        let error = tools.call_tool(&plan_call()).await.unwrap_err();
        assert!(error.to_string().contains("PLAN_NOT_ACTIVE"));
        let error = tools
            .call_tool(&call("exit_plan_mode", json!({"plan": "keine Überschrift"})))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("# heading"));
        assert!(inner.calls.lock().unwrap().is_empty());
    }
}
