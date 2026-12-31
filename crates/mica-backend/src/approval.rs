use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;
use uuid::Uuid;

use crate::engine::ToolError;

pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalKind {
    Screenshot,
    WindowList,
    Mouse,
    Keyboard,
    Scroll,
    FileMutation,
    Question,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionOption {
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserQuestion {
    pub id: String,
    pub header: String,
    pub question: String,
    pub options: Vec<QuestionOption>,
    pub multi_select: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionAnswer {
    pub id: String,
    pub selected: Vec<String>,
    pub custom: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalResponse {
    Allow,
    Deny,
    Skip,
    Answers(Vec<QuestionAnswer>),
}

impl ApprovalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Screenshot => "Screenshot",
            Self::WindowList => "Fensterliste",
            Self::Mouse => "Mausaktion",
            Self::Keyboard => "Tastatureingabe",
            Self::Scroll => "Scrollaktion",
            Self::FileMutation => "Dateilöschung/-verschiebung",
            Self::Question => "Benutzerfrage",
        }
    }
}

#[derive(Debug, Default)]
struct ResponseState {
    sender: Option<oneshot::Sender<ApprovalResponse>>,
    closed: bool,
}

type ResponseSlot = Arc<Mutex<ResponseState>>;
type WeakResponseSlot = Weak<Mutex<ResponseState>>;

#[derive(Clone)]
pub struct ApprovalRequest {
    id: Uuid,
    session_id: Uuid,
    generation: Uuid,
    kind: ApprovalKind,
    title: String,
    detail: String,
    questions: Vec<UserQuestion>,
    expires_at: Instant,
    response: ResponseSlot,
}

impl fmt::Debug for ApprovalRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ApprovalRequest")
            .field("id", &self.id)
            .field("session_id", &self.session_id)
            .field("generation", &self.generation)
            .field("kind", &self.kind)
            .field("title", &self.title)
            .field("detail", &self.detail)
            .field("questions", &self.questions)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl ApprovalRequest {
    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn session_id(&self) -> Uuid {
        self.session_id
    }

    pub fn generation(&self) -> Uuid {
        self.generation
    }

    pub fn kind(&self) -> ApprovalKind {
        self.kind
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn detail(&self) -> &str {
        &self.detail
    }

    pub fn questions(&self) -> &[UserQuestion] {
        &self.questions
    }

    pub fn expires_at(&self) -> Instant {
        self.expires_at
    }

    /// Returns true only when this response won the one-shot race.
    pub fn respond(&self, allow: bool) -> bool {
        self.respond_with(if allow {
            ApprovalResponse::Allow
        } else {
            ApprovalResponse::Deny
        })
    }

    pub fn respond_with(&self, response: ApprovalResponse) -> bool {
        let sender = {
            let mut state = lock_unpoisoned(&self.response);
            if state.closed {
                return false;
            }
            state.closed = true;
            state.sender.take()
        };
        sender.is_some_and(|sender| sender.send(response).is_ok())
    }

    fn is_pending(&self) -> bool {
        let state = lock_unpoisoned(&self.response);
        !state.closed && state.sender.is_some()
    }
}

#[derive(Default)]
struct BrokerState {
    closed: bool,
    queue: VecDeque<ApprovalRequest>,
    responses: HashMap<Uuid, WeakResponseSlot>,
}

/// A per-turn, fail-closed approval channel.
///
/// The broker keeps only weak references to responses already delivered to the
/// UI. Dropping such a request therefore drops its sender and denies the action.
pub struct ApprovalBroker {
    state: Mutex<BrokerState>,
    timeout: Duration,
}

impl fmt::Debug for ApprovalBroker {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ApprovalBroker")
            .field("state", &lock_unpoisoned(&self.state))
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl fmt::Debug for BrokerState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BrokerState")
            .field("closed", &self.closed)
            .field("queued", &self.queue.len())
            .field("responses", &self.responses.len())
            .finish()
    }
}

impl Default for ApprovalBroker {
    fn default() -> Self {
        Self::new()
    }
}

impl ApprovalBroker {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(BrokerState::default()),
            timeout: APPROVAL_TIMEOUT,
        }
    }

    pub fn try_recv(&self) -> Option<ApprovalRequest> {
        let mut state = lock_unpoisoned(&self.state);
        if state.closed {
            return None;
        }
        while let Some(request) = state.queue.pop_front() {
            if request.is_pending() {
                return Some(request);
            }
        }
        None
    }

    /// Permanently closes this turn's broker and denies every outstanding action.
    pub fn close(&self) {
        let slots = {
            let mut state = lock_unpoisoned(&self.state);
            if state.closed {
                return;
            }
            state.closed = true;
            let slots = state
                .responses
                .values()
                .filter_map(Weak::upgrade)
                .collect::<Vec<_>>();
            state.queue.clear();
            state.responses.clear();
            slots
        };
        for slot in slots {
            close_slot(&slot, ApprovalResponse::Deny);
        }
    }

    pub fn is_closed(&self) -> bool {
        lock_unpoisoned(&self.state).closed
    }

    pub(crate) async fn request(
        &self,
        session_id: Uuid,
        generation: Uuid,
        kind: ApprovalKind,
        title: String,
        detail: String,
    ) -> Result<(), ToolError> {
        let (request, receiver) =
            self.enqueue(session_id, generation, kind, title, detail)?;
        let id = request.id();
        let expires_at = request.expires_at();
        let kind = request.kind();
        // The waiter must not keep the UI request alive. Once the queue has
        // delivered it, dropping the UI request therefore drops the sender and
        // denies the action instead of leaving a hidden strong reference here.
        drop(request);
        let result = tokio::time::timeout_at(
            tokio::time::Instant::from_std(expires_at),
            receiver,
        )
        .await;
        match result {
            Ok(Ok(ApprovalResponse::Allow)) => Ok(()),
            Ok(Ok(ApprovalResponse::Deny)) => Err(ToolError::new(format!(
                "{} denied by the user; no desktop action was performed",
                kind.as_str()
            ))),
            Ok(Ok(_)) => Err(ToolError::new(format!(
                "{} returned an invalid approval response; no desktop action was performed",
                kind.as_str()
            ))),
            Ok(Err(_)) => Err(ToolError::new(format!(
                "{} approval response was dropped; no desktop action was performed",
                kind.as_str()
            ))),
            Err(_) => {
                self.deny(id);
                Err(ToolError::new(format!(
                    "{} approval timed out; no desktop action was performed",
                    kind.as_str()
                )))
            }
        }
    }

    fn enqueue(
        &self,
        session_id: Uuid,
        generation: Uuid,
        kind: ApprovalKind,
        title: String,
        detail: String,
    ) -> Result<(ApprovalRequest, oneshot::Receiver<ApprovalResponse>), ToolError> {
        self.enqueue_with_questions(session_id, generation, kind, title, detail, Vec::new())
    }

    pub(crate) async fn ask(
        &self,
        session_id: Uuid,
        generation: Uuid,
        questions: Vec<UserQuestion>,
    ) -> Result<Vec<QuestionAnswer>, ToolError> {
        let detail = questions
            .iter()
            .map(|question| question.question.clone())
            .collect::<Vec<_>>()
            .join("\n");
        let (request, receiver) = match self.enqueue_with_questions(
            session_id,
            generation,
            ApprovalKind::Question,
            "Benutzerfrage".into(),
            detail,
            questions,
        ) {
            Ok(pair) => pair,
            Err(_) => return Ok(Vec::new()),
        };
        let id = request.id();
        let expires_at = request.expires_at();
        drop(request);
        let result = tokio::time::timeout_at(
            tokio::time::Instant::from_std(expires_at),
            receiver,
        )
        .await;
        match result {
            Ok(Ok(ApprovalResponse::Answers(answers))) => Ok(answers),
            Ok(Ok(_)) | Ok(Err(_)) => Ok(Vec::new()),
            Err(_) => {
                self.deny(id);
                Ok(Vec::new())
            }
        }
    }

    pub(crate) async fn review(
        &self,
        session_id: Uuid,
        generation: Uuid,
        questions: Vec<UserQuestion>,
    ) -> Result<Option<Vec<QuestionAnswer>>, ToolError> {
        let detail = questions
            .iter()
            .map(|question| question.question.clone())
            .collect::<Vec<_>>()
            .join("\n");
        let (request, receiver) = self.enqueue_with_questions(
            session_id,
            generation,
            ApprovalKind::Question,
            "Plan-Review".into(),
            detail,
            questions,
        )?;
        let id = request.id();
        let expires_at = request.expires_at();
        drop(request);
        let result = tokio::time::timeout_at(
            tokio::time::Instant::from_std(expires_at),
            receiver,
        )
        .await;
        match result {
            Ok(Ok(ApprovalResponse::Answers(answers))) => Ok(Some(answers)),
            Ok(Ok(ApprovalResponse::Skip)) => Ok(None),
            Ok(Ok(_)) => Err(ToolError::new(
                "PLAN_REVIEW_INTERRUPTED: invalid review response; plan mode remains active",
            )),
            Ok(Err(_)) => Err(ToolError::new(
                "PLAN_REVIEW_INTERRUPTED: review response was dropped; plan mode remains active",
            )),
            Err(_) => {
                self.deny(id);
                Err(ToolError::new(
                    "PLAN_REVIEW_INTERRUPTED: review timed out; plan mode remains active",
                ))
            }
        }
    }

    fn enqueue_with_questions(
        &self,
        session_id: Uuid,
        generation: Uuid,
        kind: ApprovalKind,
        title: String,
        detail: String,
        questions: Vec<UserQuestion>,
    ) -> Result<(ApprovalRequest, oneshot::Receiver<ApprovalResponse>), ToolError> {
        if title.trim().is_empty() || detail.trim().is_empty() {
            return Err(ToolError::new(
                "approval title and detail must not be empty",
            ));
        }
        if (kind == ApprovalKind::Question) != !questions.is_empty() {
            return Err(ToolError::new(
                "questions are required only for the question approval kind",
            ));
        }
        let (sender, receiver) = oneshot::channel();
        let response = Arc::new(Mutex::new(ResponseState {
            sender: Some(sender),
            closed: false,
        }));
        let request = ApprovalRequest {
            id: Uuid::new_v4(),
            session_id,
            generation,
            kind,
            title,
            detail,
            questions,
            expires_at: Instant::now() + self.timeout,
            response,
        };
        let mut state = self.state.lock().map_err(|_| {
            ToolError::new("approval broker is poisoned; desktop action denied")
        })?;
        if state.closed {
            return Err(ToolError::new(format!(
                "{} approval channel is closed; no desktop action was performed",
                kind.as_str()
            )));
        }
        state
            .responses
            .insert(request.id, Arc::downgrade(&request.response));
        state.queue.push_back(request.clone());
        Ok((request, receiver))
    }

    fn deny(&self, id: Uuid) {
        let slot = {
            let mut state = lock_unpoisoned(&self.state);
            state.responses.remove(&id).and_then(|slot| slot.upgrade())
        };
        if let Some(slot) = slot {
            close_slot(&slot, ApprovalResponse::Deny);
        }
    }
}

fn close_slot(slot: &ResponseSlot, decision: ApprovalResponse) {
    let sender = {
        let mut state = lock_unpoisoned(slot);
        if state.closed {
            return;
        }
        state.closed = true;
        state.sender.take()
    };
    if let Some(sender) = sender {
        let _ = sender.send(decision);
    }
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> (Uuid, Uuid) {
        (Uuid::new_v4(), Uuid::new_v4())
    }

    fn enqueue(broker: &ApprovalBroker) -> (ApprovalRequest, oneshot::Receiver<ApprovalResponse>) {
        let (session_id, generation) = ids();
        broker
            .enqueue(
                session_id,
                generation,
                ApprovalKind::Mouse,
                "Mausaktion".into(),
                "Klick auf 100, 200".into(),
            )
            .unwrap()
    }

    #[tokio::test]
    async fn allow_and_deny_are_one_shot_decisions() {
        let broker = ApprovalBroker::new();
        let (allow, allow_receiver) = enqueue(&broker);
        assert!(allow.respond(true));
        assert!(!allow.respond(true));
        assert_eq!(allow_receiver.await.unwrap(), ApprovalResponse::Allow);

        let (deny, deny_receiver) = enqueue(&broker);
        assert!(deny.respond(false));
        assert_eq!(deny_receiver.await.unwrap(), ApprovalResponse::Deny);
    }

    #[tokio::test]
    async fn dropping_a_delivered_request_denies_the_action() {
        let broker = ApprovalBroker::new();
        let (request, receiver) = enqueue(&broker);
        let delivered = broker.try_recv().unwrap();
        assert_eq!(delivered.id(), request.id());
        drop(delivered);
        drop(request);
        assert!(receiver.await.is_err());
    }

    #[tokio::test]
    async fn close_denies_even_an_already_displayed_request() {
        let broker = ApprovalBroker::new();
        let (request, receiver) = enqueue(&broker);
        let delivered = broker.try_recv().unwrap();
        broker.close();
        assert!(!delivered.respond(true));
        assert!(!request.respond(true));
        assert_eq!(receiver.await.unwrap(), ApprovalResponse::Deny);
        assert!(broker.is_closed());
        assert!(broker.try_recv().is_none());
    }

    #[tokio::test]
    async fn close_denies_requests_still_waiting_in_the_queue() {
        let broker = ApprovalBroker::new();
        let (_request, receiver) = enqueue(&broker);
        broker.close();
        assert_eq!(receiver.await.unwrap(), ApprovalResponse::Deny);
        assert!(broker.try_recv().is_none());
    }

    #[tokio::test]
    async fn a_closed_broker_rejects_new_actions() {
        let broker = ApprovalBroker::new();
        broker.close();
        let (session_id, generation) = ids();
        let error = broker
            .request(
                session_id,
                generation,
                ApprovalKind::Keyboard,
                "Tastatureingabe".into(),
                "Text".into(),
            )
            .await
            .unwrap_err();
        assert!(error.to_string().contains("closed"));
    }

    #[tokio::test]
    async fn dropping_the_delivered_ui_request_denies_the_real_waiter() {
        let broker = Arc::new(ApprovalBroker::new());
        let (session_id, generation) = ids();
        let waiter = {
            let broker = broker.clone();
            tokio::spawn(async move {
                broker
                    .request(
                        session_id,
                        generation,
                        ApprovalKind::Mouse,
                        "Mausaktion".into(),
                        "Klick auf 100, 200".into(),
                    )
                    .await
            })
        };
        tokio::time::sleep(Duration::from_millis(5)).await;
        let delivered = broker.try_recv().unwrap();
        drop(delivered);
        let error = waiter.await.unwrap().unwrap_err();
        assert!(error.to_string().contains("dropped"));
    }

    #[tokio::test]
    async fn timeout_denies_and_late_allow_cannot_win() {
        let broker = Arc::new(ApprovalBroker {
            state: Mutex::new(BrokerState::default()),
            timeout: Duration::from_millis(20),
        });
        let (session_id, generation) = ids();
        let waiter = {
            let broker = broker.clone();
            tokio::spawn(async move {
                broker
                    .request(
                        session_id,
                        generation,
                        ApprovalKind::Screenshot,
                        "Screenshot".into(),
                        "Gesamter Bildschirm".into(),
                    )
                    .await
            })
        };
        tokio::time::sleep(Duration::from_millis(5)).await;
        let delivered = broker.try_recv().unwrap();
        let error = waiter.await.unwrap().unwrap_err();
        assert!(error.to_string().contains("timed out"));
        assert!(!delivered.respond(true));
    }

    fn question() -> UserQuestion {
        UserQuestion {
            id: "mode".into(),
            header: "Modus".into(),
            question: "Welcher Modus?".into(),
            options: vec![QuestionOption {
                label: "A".into(),
                description: "Option A".into(),
            }],
            multi_select: false,
        }
    }

    #[tokio::test]
    async fn question_answers_and_skip_are_one_shot() {
        let broker = Arc::new(ApprovalBroker::new());
        let (session_id, generation) = ids();
        let waiter = {
            let broker = broker.clone();
            tokio::spawn(async move { broker.ask(session_id, generation, vec![question()]).await })
        };
        tokio::time::sleep(Duration::from_millis(5)).await;
        let delivered = broker.try_recv().unwrap();
        assert_eq!(delivered.kind(), ApprovalKind::Question);
        assert_eq!(delivered.questions(), &[question()]);
        let answers = vec![QuestionAnswer {
            id: "mode".into(),
            selected: vec!["A".into()],
            custom: None,
        }];
        assert!(delivered.respond_with(ApprovalResponse::Answers(answers.clone())));
        assert!(!delivered.respond_with(ApprovalResponse::Skip));
        assert_eq!(waiter.await.unwrap().unwrap(), answers);

        let waiter = {
            let broker = broker.clone();
            tokio::spawn(async move { broker.ask(session_id, generation, vec![question()]).await })
        };
        tokio::time::sleep(Duration::from_millis(5)).await;
        let delivered = broker.try_recv().unwrap();
        assert!(delivered.respond_with(ApprovalResponse::Skip));
        assert!(waiter.await.unwrap().unwrap().is_empty());
    }

    #[tokio::test]
    async fn answer_payloads_never_authorize_desktop_actions_and_close_skips_questions() {
        let broker = Arc::new(ApprovalBroker::new());
        let (session_id, generation) = ids();
        let waiter = {
            let broker = broker.clone();
            tokio::spawn(async move {
                broker
                    .request(
                        session_id,
                        generation,
                        ApprovalKind::Mouse,
                        "Mausaktion".into(),
                        "Klick".into(),
                    )
                    .await
            })
        };
        tokio::time::sleep(Duration::from_millis(5)).await;
        let delivered = broker.try_recv().unwrap();
        assert!(delivered.respond_with(ApprovalResponse::Answers(Vec::new())));
        assert!(waiter.await.unwrap().unwrap_err().to_string().contains("invalid"));

        let waiter = {
            let broker = broker.clone();
            tokio::spawn(async move { broker.ask(session_id, generation, vec![question()]).await })
        };
        tokio::time::sleep(Duration::from_millis(5)).await;
        let delivered = broker.try_recv().unwrap();
        broker.close();
        assert!(waiter.await.unwrap().unwrap().is_empty());
        assert!(!delivered.respond_with(ApprovalResponse::Skip));
    }
}
