use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{Duration as ChronoDuration, Utc};
use futures::channel::mpsc;
use futures::future::{AbortHandle, Abortable};
use futures::StreamExt;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use mica_backend::{
    ApprovalBroker, ApprovalKind, ApprovalRequest, ApprovalResponse, AskUserQuestionTools,
    ChartRenderer, ChatEngine, CodeTools, CompositeTools, QuestionAnswer,
    ComputerTools, EngineEvent, McpRegistry, ModelProvider, NativeTools, PlanModeState,
    PlanModeTools, PythonTools, RenderedChart, ScheduleTools, SessionQueryTools, SessionTools,
    SkillTools, ToolExecutor, TurnAuthority,
    TurnToolState, discover_deno, discover_tools_dir, provider_from_settings,
};
use mica_domain::charts::{ChartKind, MarkdownBlock, parse_markdown};
use mica_domain::config::{AppConfig, AppPaths, CredentialStore, ProviderKind, ThemePreference};
use mica_domain::project::{
    create_project_root, existing_project_root, protect_runtime_tools, session_project_root,
};
use mica_domain::koboldcpp::{
    KOBOLDCPP_FIELDS, KoboldCppFieldKind, KoboldCppSettings, compact_koboldcpp_settings,
    koboldcpp_form_settings, validate_koboldcpp,
};
use mica_domain::model_settings::{
    MODEL_SETTING_FIELDS, MODEL_SETTING_SECTIONS, ModelArgument, ModelDefaults,
    ModelSettingField, ModelSettingKind, ModelSettingSection, model_argument_preview,
    validate_model_defaults,
};
use mica_domain::usage::{Pricing, Throughput};
use mica_domain::{
    AnswerMetric, ChatRequest, ContextSnapshot, Goal, GoalStatus, MAX_CONTEXT_HISTORY, Message,
    MessageOrigin, ModelInfo, OccurrenceResolution, ReasoningEffort, Role, ScheduleStore,
    ScheduleTarget, ScheduledTask, Session, SessionPreset, SessionStore, ToolCall, Usage,
    format_usd, resolve_due,
};
use uuid::Uuid;

#[path = "activity_render.rs"]
mod activity_render;
#[path = "chat_render.rs"]
mod render;
#[path = "settings_render.rs"]
mod settings_render;

const POLL_INTERVAL: Duration = Duration::from_secs(5);
const SCHEDULE_INTERVAL: Duration = Duration::from_secs(1);
const THROUGHPUT_INTERVAL: Duration = Duration::from_millis(500);

fn apply_theme_preference(
    preference: ThemePreference,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    match preference {
        ThemePreference::System => Theme::sync_system_appearance(window, cx),
        ThemePreference::Light => Theme::change(ThemeMode::Light, window, cx),
        ThemePreference::Dark => Theme::change(ThemeMode::Dark, window, cx),
    }
    apply_mica_palette(cx);
}

fn apply_mica_palette(cx: &mut App) {
    let dark = Theme::global(cx).is_dark();
    Theme::update(cx, |theme| {
        let colors = &mut theme.colors;
        colors.primary = rgb(0x4c8dff).into();
        colors.primary_hover = rgb(0x639bff).into();
        colors.primary_active = rgb(0x3b82f6).into();
        colors.primary_foreground = rgb(0xffffff).into();
        colors.ring = rgb(0x4c8dff).into();
        colors.progress_bar = rgb(0x4c8dff).into();
        colors.link = rgb(0x4c8dff).into();

        if dark {
            colors.background = rgb(0x181818).into();
            colors.foreground = rgb(0xe8e8e8).into();
            colors.sidebar = rgb(0x1f1f1f).into();
            colors.sidebar_foreground = rgb(0xe8e8e8).into();
            colors.sidebar_border = rgb(0x2c2c2c).into();
            colors.sidebar_accent = rgb(0x4c8dff).into();
            colors.sidebar_accent_foreground = rgb(0xffffff).into();
            colors.border = rgb(0x303030).into();
            colors.input = rgb(0x202020).into();
            colors.muted = rgb(0x262626).into();
            colors.muted_foreground = rgb(0xa3a3a3).into();
            colors.popover = rgb(0x252525).into();
            colors.popover_foreground = rgb(0xe8e8e8).into();
            colors.secondary = rgb(0x2d2d2d).into();
            colors.secondary_hover = rgb(0x383838).into();
            colors.secondary_active = rgb(0x404040).into();
            colors.secondary_foreground = rgb(0xe8e8e8).into();
            colors.accent = rgb(0x333333).into();
            colors.accent_foreground = rgb(0xe8e8e8).into();
            colors.danger = rgb(0xf87171).into();
        } else {
            colors.background = rgb(0xffffff).into();
            colors.foreground = rgb(0x1f1f1f).into();
            colors.sidebar = rgb(0xf5f5f7).into();
            colors.sidebar_foreground = rgb(0x1f1f1f).into();
            colors.sidebar_border = rgb(0xdedee3).into();
            colors.sidebar_accent = rgb(0x4c8dff).into();
            colors.sidebar_accent_foreground = rgb(0xffffff).into();
            colors.border = rgb(0xd9d9de).into();
            colors.input = rgb(0xffffff).into();
            colors.muted = rgb(0xf0f0f2).into();
            colors.muted_foreground = rgb(0x6f6f78).into();
            colors.popover = rgb(0xffffff).into();
            colors.popover_foreground = rgb(0x1f1f1f).into();
            colors.secondary = rgb(0xe9e9ee).into();
            colors.secondary_hover = rgb(0xdfdfe5).into();
            colors.secondary_active = rgb(0xd5d5dc).into();
            colors.secondary_foreground = rgb(0x1f1f1f).into();
            colors.accent = rgb(0xe9e9ee).into();
            colors.accent_foreground = rgb(0x1f1f1f).into();
            colors.danger = rgb(0xdc2626).into();
        }

        colors.button = colors.secondary;
        colors.button_hover = colors.secondary_hover;
        colors.button_active = colors.secondary_active;
        colors.button_foreground = colors.secondary_foreground;
        colors.button_primary = colors.primary;
        colors.button_primary_hover = colors.primary_hover;
        colors.button_primary_active = colors.primary_active;
        colors.button_primary_foreground = colors.primary_foreground;
        colors.button_secondary = colors.secondary;
        colors.button_secondary_hover = colors.secondary_hover;
        colors.button_secondary_active = colors.secondary_active;
        colors.button_secondary_foreground = colors.secondary_foreground;
        colors.sidebar_primary = colors.primary;
        colors.sidebar_primary_foreground = colors.primary_foreground;
        colors.list_hover = colors.secondary_hover;
        colors.list_active = colors.primary;
        colors.list_active_border = colors.primary;
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ChartKey {
    session_id: Uuid,
    message_index: usize,
    block_index: usize,
}

#[derive(Clone)]
enum ChartViewState {
    Loading,
    Ready(Arc<RenderedChart>),
    Error(String),
}

struct StepView {
    message: Message,
    output_tokens: u64,
    context_usage: Usage,
    duration_ms: u64,
}

impl StepView {
    fn tokens_per_second(&self) -> f64 {
        AnswerMetric {
            message_index: 0,
            output_tokens: self.output_tokens,
            duration_ms: self.duration_ms,
        }
        .tokens_per_second()
    }
}

struct ToolView {
    call: ToolCall,
    output: Option<String>,
    is_error: bool,
    step: usize,
}

struct StreamingView {
    session_id: Uuid,
    generation: Uuid,
    cancel: AbortHandle,
    user_message_index: usize,
    previous_title: String,
    draft_text: String,
    restore_draft: bool,
    provider: ProviderKind,
    pricing: Option<Pricing>,
    step_started: Instant,
    current_step: usize,
    reasoning: String,
    text: String,
    throughput: Throughput,
    current_tps: f64,
    completed_steps: Vec<StepView>,
    context_history: Vec<ContextSnapshot>,
    tools: Vec<ToolView>,
    latest_usage: Usage,
    context_usage: Usage,
    final_messages: Option<Vec<Message>>,
    final_usage: Option<Usage>,
    interaction_state: Arc<Mutex<TurnToolState>>,
    plan_state: Arc<Mutex<PlanModeState>>,
}

impl StreamingView {
    fn new(
        session_id: Uuid,
        generation: Uuid,
        cancel: AbortHandle,
        user_message_index: usize,
        previous_title: String,
        draft_text: String,
        restore_draft: bool,
        provider: ProviderKind,
        pricing: Option<Pricing>,
        interaction_state: Arc<Mutex<TurnToolState>>,
        plan_state: Arc<Mutex<PlanModeState>>,
    ) -> Self {
        Self {
            session_id,
            generation,
            cancel,
            user_message_index,
            previous_title,
            draft_text,
            restore_draft,
            provider,
            pricing,
            step_started: Instant::now(),
            current_step: 0,
            reasoning: String::new(),
            text: String::new(),
            throughput: Throughput::default(),
            current_tps: 0.0,
            completed_steps: Vec::new(),
            context_history: Vec::new(),
            tools: Vec::new(),
            latest_usage: Usage::default(),
            context_usage: Usage::default(),
            final_messages: None,
            final_usage: None,
            interaction_state,
            plan_state,
        }
    }
}

struct TurnTools {
    tools: Arc<dyn ToolExecutor>,
    interaction_state: Arc<Mutex<TurnToolState>>,
    plan_state: Arc<Mutex<PlanModeState>>,
    runtime_notice: Option<String>,
    code_available: bool,
}

struct CodeRunView {
    session_id: Uuid,
    generation: Uuid,
}

struct CodeResultView {
    session_id: Uuid,
    output: String,
    is_error: bool,
}

struct PendingQuestion {
    request: ApprovalRequest,
    selected: HashMap<String, HashSet<usize>>,
}

struct StreamEvent {
    session_id: Uuid,
    generation: Uuid,
    event: Result<EngineEvent, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsPage {
    Appearance,
    Models,
    ModelDefaults,
    KoboldCpp,
    Providers,
    Mcp,
    Charts,
}

impl SettingsPage {
    fn as_str(self) -> &'static str {
        match self {
            Self::Appearance => "appearance",
            Self::Models => "models",
            Self::ModelDefaults => "model-defaults",
            Self::KoboldCpp => "koboldcpp",
            Self::Providers => "providers",
            Self::Mcp => "mcp",
            Self::Charts => "charts",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Erscheinungsbild",
            Self::Models => "Bibliothek",
            Self::ModelDefaults => "Modellstandardwerte",
            Self::KoboldCpp => "KoboldCpp Vulkan",
            Self::Providers => "Anbieter",
            Self::Mcp => "MCP Connectoren",
            Self::Charts => "Diagramme und Daten",
        }
    }
}

#[derive(Clone)]
enum ModelDefaultInput {
    Single(Entity<InputState>),
    Multi(Entity<TextareaState>),
}

impl ModelDefaultInput {
    fn value(&self, cx: &App) -> String {
        match self {
            Self::Single(input) => input.read(cx).value().to_string(),
            Self::Multi(input) => input.read(cx).value().to_string(),
        }
    }

    fn set_value(&self, value: String, window: &mut Window, cx: &mut App) {
        match self {
            Self::Single(input) => {
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
            Self::Multi(input) => {
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContextTab {
    Growth,
    Total,
    Cache,
}

impl ContextTab {
    const ALL: [Self; 3] = [Self::Growth, Self::Total, Self::Cache];

    fn title(self) -> &'static str {
        match self {
            Self::Growth => "Zuwachs",
            Self::Total => "Gesamt",
            Self::Cache => "Cache",
        }
    }
}

pub struct MicaApp {
    paths: AppPaths,
    runtime_tools_dir: PathBuf,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pending_drag: crate::hybrid_chrome::PendingDrag,
    config: AppConfig,
    credentials: CredentialStore,
    session_store: SessionStore,
    schedules: Arc<Mutex<ScheduleStore>>,
    schedules_available: bool,
    sessions: Vec<Session>,
    active_session_id: Option<Uuid>,
    providers: HashMap<ProviderKind, Arc<dyn ModelProvider>>,
    models: Vec<ModelInfo>,
    models_loading: bool,
    model_search: Entity<InputState>,
    expanded_model_providers: HashSet<ProviderKind>,
    effort_slider: Entity<SliderState>,
    draft: Entity<InputState>,
    code_draft: Entity<TextareaState>,
    code_run: Option<CodeRunView>,
    code_result: Option<CodeResultView>,
    code_console_open: bool,
    credential_inputs: HashMap<String, Entity<InputState>>,
    credential_configured: HashSet<String>,
    koboldcpp_draft: KoboldCppSettings,
    koboldcpp_inputs: HashMap<String, Entity<InputState>>,
    model_defaults_draft: ModelDefaults,
    model_defaults_inputs: HashMap<String, ModelDefaultInput>,
    model_default_sliders: HashMap<String, Entity<SliderState>>,
    model_defaults_key: (ProviderKind, String),
    scroll_handle: ScrollHandle,
    settings_scroll_handle: ScrollHandle,
    streaming: Option<StreamingView>,
    status: Option<String>,
    error: Option<String>,
    show_settings: bool,
    show_context: bool,
    show_context_raw: bool,
    context_tab: ContextTab,
    sidebar_open: bool,
    settings_page: SettingsPage,
    activity_expanded: HashSet<String>,
    charts: HashMap<ChartKey, ChartViewState>,
    chart_renderer: Option<Arc<ChartRenderer>>,
    chart_renderer_loading: bool,
    chart_renderer_error: Option<String>,
    workspace: PathBuf,
    approval_broker: Arc<ApprovalBroker>,
    pending_approval: Option<ApprovalRequest>,
    pending_question: Option<PendingQuestion>,
    question_custom_inputs: Vec<Entity<InputState>>,
    question_inputs_request: Option<Uuid>,
    _input_events: Subscription,
    _model_search_events: Subscription,
    _effort_slider_events: Subscription,
    _appearance_observer: Subscription,
}

impl MicaApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let paths = AppPaths::new().expect("Mica-code app directories must be available");
        let runtime_tools_dir = discover_tools_dir(&paths.tools_dir())
            .unwrap_or_else(|| paths.tools_dir());
        let mut config = AppConfig::load(&paths).unwrap_or_else(|error| {
            eprintln!("Could not load Mica-code config: {error}");
            AppConfig::default()
        });
        let mut startup_error = config.validate().err().map(|error| error.to_string());
        if config.providers.is_empty() {
            config = AppConfig::default();
        }
        apply_theme_preference(config.theme, Some(window), cx);
        let credentials = CredentialStore::default();
        let session_store = SessionStore::new(paths.sessions_dir());
        let schedule_path = paths.data_dir().join("schedules.json");
        let (schedule_store, schedules_available) = match ScheduleStore::load(schedule_path.clone()) {
            Ok(store) => (store, true),
            Err(error) => {
                let message = format!("Zeitplan konnte nicht geladen werden; Zustellung ist deaktiviert: {error}");
                eprintln!("{message}");
                startup_error = Some(match startup_error.take() {
                    Some(existing) => format!("{existing}\n{message}"),
                    None => message,
                });
                (ScheduleStore::empty(schedule_path), false)
            }
        };
        let schedules = Arc::new(Mutex::new(schedule_store));
        let mut sessions = session_store.list().unwrap_or_else(|error| {
            eprintln!("Could not load Mica-code sessions: {error}");
            Vec::new()
        });
        if sessions.is_empty() {
            let mut session = Session::new(
                config.selected_provider,
                config.provider(config.selected_provider).model.clone(),
            );
            session.reasoning_effort = config.reasoning_effort;
            if let Err(error) = session_store.save(&session) {
                eprintln!("Could not create Mica-code session: {error}");
            }
            sessions.push(session);
        }
        let active_session_id = sessions.first().map(|session| session.id);
        if let Some(session) = sessions.first() {
            config.reasoning_effort = session.reasoning_effort;
        }
        let workspace = paths.data_dir().join("workspace");
        if let Err(error) = std::fs::create_dir_all(&workspace) {
            eprintln!("Could not create Mica-code workspace: {error}");
        }

        let draft = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Was möchtest du entwickeln?")
        });
        let input_events = cx.subscribe_in(&draft, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.send(window, cx);
            } else {
                cx.notify();
            }
        });
        let code_draft = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("TypeScript-Code für die isolierte Deno-Sandbox …")
                .rows(10)
                .soft_wrap(true)
        });
        let model_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Modelle durchsuchen")
        });
        let model_search_events = cx.subscribe_in(
            &model_search,
            window,
            |_, _, _: &InputEvent, _, cx| cx.notify(),
        );
        let effort_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(ReasoningEffort::SLIDER_STEPS as f32)
                .step(1.0)
                .default_value(config.reasoning_effort.slider_value())
        });
        let effort_slider_events = cx.subscribe_in(
            &effort_slider,
            window,
            |this, _, event: &SliderEvent, _, cx| {
                let (value, persist) = match event {
                    SliderEvent::Change(SliderValue::Single(value)) => (Some(*value), false),
                    SliderEvent::Release(SliderValue::Single(value)) => (Some(*value), true),
                    _ => (None, false),
                };
                if let Some(value) = value {
                    this.set_reasoning_effort(ReasoningEffort::from_slider(value), persist, cx);
                }
            },
        );

        let mut credential_inputs = HashMap::new();
        let mut credential_configured = HashSet::new();
        let mut environments: Vec<String> = ProviderKind::ALL
            .iter()
            .map(|kind| kind.credential_env().to_string())
            .collect();
        environments.extend([
            "EXA_API_KEY".into(),
            "HF_TOKEN".into(),
            "KCPP_PASSWORD".into(),
            "KCPP_ADMIN_PASSWORD".into(),
        ]);
        for environment in environments {
            let input = cx.new(|cx| {
                let mut input = InputState::new(window, cx).placeholder("API-Schlüssel eingeben");
                input.set_masked(true, window, cx);
                input
            });
            if credentials
                .get(&environment)
                .ok()
                .flatten()
                .is_some_and(|value| !value.trim().is_empty())
            {
                credential_configured.insert(environment.clone());
            }
            credential_inputs.insert(environment, input);
        }

        let model_defaults_key = (
            config.selected_provider,
            config.provider(config.selected_provider).model.clone(),
        );
        let model_defaults_draft = config.model_defaults(
            model_defaults_key.0,
            &model_defaults_key.1,
        );
        let mut model_defaults_inputs = HashMap::new();
        for field in MODEL_SETTING_FIELDS.iter().filter(|field| {
            matches!(
                field.kind,
                ModelSettingKind::Text
                    | ModelSettingKind::Multiline
                    | ModelSettingKind::Integer
                    | ModelSettingKind::Float
            )
        }) {
            let value = model_defaults_draft.value(field).to_string();
            let placeholder = if field.default.is_empty() {
                field.label
            } else {
                field.default
            };
            let input = if field.kind == ModelSettingKind::Multiline {
                let input = cx.new(|cx| {
                    let mut input = TextareaState::new(window, cx)
                        .placeholder(placeholder)
                        .rows(6)
                        .soft_wrap(true);
                    input.set_value(value, window, cx);
                    input
                });
                ModelDefaultInput::Multi(input)
            } else {
                let input = cx.new(|cx| {
                    let mut input = InputState::new(window, cx).placeholder(placeholder);
                    input.set_value(value, window, cx);
                    input
                });
                ModelDefaultInput::Single(input)
            };
            model_defaults_inputs.insert(field.id.to_string(), input);
        }
        let mut model_default_sliders = HashMap::new();
        for field in MODEL_SETTING_FIELDS
            .iter()
            .filter(|field| matches!(field.id, "temperature" | "top_p" | "min_p"))
        {
            let initial = model_defaults_draft
                .value(field)
                .parse::<f32>()
                .unwrap_or_else(|_| field.default.parse::<f32>().unwrap_or(0.0));
            let min = field.min.unwrap_or(0.0) as f32;
            let max = field.max.unwrap_or(1.0) as f32;
            let step = if field.id == "temperature" { 0.05 } else { 0.01 };
            let slider = cx.new(|_| {
                SliderState::new()
                    .min(min)
                    .max(max)
                    .step(step)
                    .default_value(initial)
            });
            let id = field.id;
            cx.subscribe_in(
                &slider,
                window,
                move |this, _, event: &SliderEvent, window, cx| {
                    let value = match event {
                        SliderEvent::Change(SliderValue::Single(value))
                        | SliderEvent::Release(SliderValue::Single(value)) => Some(*value),
                        _ => None,
                    };
                    if let Some(value) = value {
                        this.set_model_default_slider_value(id, value, window, cx);
                    }
                },
            )
            .detach();
            model_default_sliders.insert(field.id.to_string(), slider);
        }

        let koboldcpp_draft = koboldcpp_form_settings(&config.koboldcpp);
        let mut koboldcpp_inputs = HashMap::new();
        for field in KOBOLDCPP_FIELDS.iter().filter(|field| {
            matches!(
                field.kind,
                KoboldCppFieldKind::Text
                    | KoboldCppFieldKind::Integer
                    | KoboldCppFieldKind::Float
            )
        }) {
            let value = koboldcpp_draft
                .get(field.id)
                .cloned()
                .unwrap_or_else(|| field.default.to_string());
            let placeholder = if field.default.is_empty() {
                field.flag
            } else {
                field.default
            };
            let input = cx.new(|cx| {
                let mut input = InputState::new(window, cx).placeholder(placeholder);
                input.set_value(value, window, cx);
                input
            });
            koboldcpp_inputs.insert(field.id.to_string(), input);
        }

        let appearance_observer = cx.observe_window_appearance(window, |this, window, cx| {
            if this.config.theme == ThemePreference::System {
                apply_theme_preference(ThemePreference::System, Some(window), cx);
            }
        });
        let mut expanded_model_providers = HashSet::new();
        expanded_model_providers.insert(config.selected_provider);
        let question_custom_inputs = (0..8)
            .map(|_| {
                cx.new(|cx| {
                    InputState::new(window, cx).placeholder("Eigene Antwort (optional)")
                })
            })
            .collect::<Vec<_>>();
        let mut app = Self {
            paths,
            runtime_tools_dir,
            pending_drag: Default::default(),
            config,
            credentials,
            session_store,
            schedules,
            schedules_available,
            sessions,
            active_session_id,
            providers: HashMap::new(),
            models: Vec::new(),
            models_loading: false,
            model_search,
            expanded_model_providers,
            effort_slider,
            draft,
            code_draft,
            code_run: None,
            code_result: None,
            code_console_open: false,
            credential_inputs,
            credential_configured,
            koboldcpp_draft,
            koboldcpp_inputs,
            model_defaults_draft,
            model_defaults_inputs,
            model_default_sliders,
            model_defaults_key,
            scroll_handle: ScrollHandle::new(),
            settings_scroll_handle: ScrollHandle::new(),
            streaming: None,
            status: None,
            error: startup_error,
            show_settings: false,
            show_context: false,
            show_context_raw: false,
            context_tab: ContextTab::Growth,
            sidebar_open: true,
            settings_page: SettingsPage::Appearance,
            activity_expanded: HashSet::new(),
            charts: HashMap::new(),
            chart_renderer: None,
            chart_renderer_loading: false,
            chart_renderer_error: None,
            workspace,
            approval_broker: Arc::new(ApprovalBroker::new()),
            pending_approval: None,
            pending_question: None,
            question_custom_inputs,
            question_inputs_request: None,
            _input_events: input_events,
            _model_search_events: model_search_events,
            _effort_slider_events: effort_slider_events,
            _appearance_observer: appearance_observer,
        };
        app.refresh_models(cx);
        app.render_pending_charts(cx);
        app.start_model_polling(cx);
        app.start_approval_polling(cx);
        if app.schedules_available {
            app.start_schedule_polling(cx);
        }
        app
    }

    fn active_session(&self) -> Option<&Session> {
        let id = self.active_session_id?;
        self.sessions.iter().find(|session| session.id == id)
    }

    fn active_session_mut(&mut self) -> Option<&mut Session> {
        let id = self.active_session_id?;
        self.sessions.iter_mut().find(|session| session.id == id)
    }

    fn runtime_tools_dir(&self) -> PathBuf {
        self.runtime_tools_dir.clone()
    }

    fn protected_project_roots(&self) -> Vec<PathBuf> {
        let runtime_tools = self.runtime_tools_dir();
        let mut protected = vec![
            self.paths.data_dir().to_path_buf(),
            self.paths.config_dir().to_path_buf(),
            self.paths.tools_dir(),
        ];
        protect_runtime_tools(&mut protected, &runtime_tools);
        protected
    }

    fn workspace_for_session(&self, session_id: Uuid) -> Result<PathBuf, String> {
        let session = self
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .ok_or_else(|| "Die Ziel-Sitzung wurde nicht gefunden.".to_string())?;
        if session.code_mode && session.project_root.is_none() {
            return Err(
                "Wähle zuerst einen Projektordner aus. Der Code-Modus verwendet niemals still den globalen Mica-Workspace."
                    .into(),
            );
        }
        session_project_root(
            session,
            &self.workspace,
            &self.protected_project_roots(),
        )
    }

    fn apply_project_root(
        &mut self,
        session_id: Uuid,
        path: PathBuf,
        create: bool,
        cx: &mut Context<Self>,
    ) {
        if self.stream_change_blocked(cx) {
            return;
        }
        let protected = self.protected_project_roots();
        let result = if create {
            create_project_root(&path, &protected)
        } else {
            existing_project_root(&path, &protected)
        };
        let root = match result {
            Ok(root) => root,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        let Some(session) = self
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
        else {
            self.error = Some("Die Ziel-Sitzung wurde nicht gefunden.".into());
            cx.notify();
            return;
        };
        let previous_root = session.project_root.clone();
        let previous_code_mode = session.code_mode;
        session.project_root = Some(root.clone());
        session.code_mode = true;
        session.touch();
        if !self.persist_session(session_id) {
            if let Some(session) = self
                .sessions
                .iter_mut()
                .find(|session| session.id == session_id)
            {
                session.project_root = previous_root;
                session.code_mode = previous_code_mode;
            }
            cx.notify();
            return;
        }
        self.code_result = None;
        self.error = None;
        self.status = Some(format!("Projektordner aktiv: {}", root.display()));
        cx.notify();
    }

    fn choose_project_folder(&mut self, cx: &mut Context<Self>) {
        let Some(session_id) = self.active_session_id else {
            return;
        };
        if self.stream_change_blocked(cx) {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Projektordner wählen".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            this.update(cx, |app, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            app.apply_project_root(session_id, path, false, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => {
                        app.error = Some(format!("Ordnerauswahl fehlgeschlagen: {error}"));
                    }
                    Err(error) => {
                        app.error = Some(format!("Ordnerauswahl fehlgeschlagen: {error}"));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn create_project_folder(&mut self, cx: &mut Context<Self>) {
        let Some(session_id) = self.active_session_id else {
            return;
        };
        if self.stream_change_blocked(cx) {
            return;
        }
        let receiver = cx.prompt_for_new_path(&self.workspace, Some("neues-projekt"));
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            this.update(cx, |app, cx| {
                match result {
                    Ok(Ok(Some(path))) => app.apply_project_root(session_id, path, true, cx),
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => {
                        app.error = Some(format!("Ordner konnte nicht erstellt werden: {error}"));
                    }
                    Err(error) => {
                        app.error = Some(format!("Ordner konnte nicht erstellt werden: {error}"));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn persist_config(&mut self) {
        if let Err(error) = self.config.save(&self.paths) {
            self.error = Some(format!("Konfiguration konnte nicht gespeichert werden: {error}"));
        }
    }

    fn select_theme(
        &mut self,
        preference: ThemePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.theme = preference;
        apply_theme_preference(preference, Some(window), cx);
        self.persist_config();
        cx.notify();
    }

    fn toggle_activity(&mut self, key: String, cx: &mut Context<Self>) {
        if !self.activity_expanded.remove(&key) {
            self.activity_expanded.insert(key);
        }
        cx.notify();
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.show_settings {
            self.show_settings = false;
            self.sidebar_open = true;
        } else {
            self.sidebar_open = !self.sidebar_open;
        }
        cx.notify();
    }

    fn open_context(&mut self, cx: &mut Context<Self>) {
        self.show_context = true;
        self.show_settings = false;
        self.show_context_raw = false;
        self.sidebar_open = false;
        cx.notify();
    }

    fn close_context(&mut self, cx: &mut Context<Self>) {
        self.show_context = false;
        self.show_context_raw = false;
        cx.notify();
    }

    fn toggle_context_raw(&mut self, cx: &mut Context<Self>) {
        self.show_context_raw = !self.show_context_raw;
        cx.notify();
    }

    fn select_context_tab(&mut self, tab: ContextTab, cx: &mut Context<Self>) {
        self.context_tab = tab;
        cx.notify();
    }

    fn open_settings_page(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        self.settings_page = page;
        self.show_settings = true;
        self.show_context = false;
        self.show_context_raw = false;
        self.sidebar_open = false;
        self.settings_scroll_handle.set_offset(Point::default());
        cx.notify();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.settings_page;
        self.open_settings_page(page, cx);
        self.load_model_defaults_draft(window, cx);
        cx.notify();
    }

    fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.show_settings = false;
        self.sidebar_open = true;
        cx.notify();
    }

    fn select_settings_page(
        &mut self,
        page: SettingsPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_page = page;
        self.settings_scroll_handle.set_offset(Point::default());
        if page == SettingsPage::Models && self.models.is_empty() {
            self.refresh_models(cx);
        }
        if page == SettingsPage::ModelDefaults {
            self.load_model_defaults_draft(window, cx);
        }
        cx.notify();
    }

    fn selected_model_defaults_key(&self) -> (ProviderKind, String) {
        let kind = self.config.selected_provider;
        (kind, self.config.provider(kind).model.clone())
    }

    fn refresh_model_default_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for field in MODEL_SETTING_FIELDS.iter().filter(|field| {
            matches!(
                field.kind,
                ModelSettingKind::Text
                    | ModelSettingKind::Multiline
                    | ModelSettingKind::Integer
                    | ModelSettingKind::Float
            )
        }) {
            let Some(input) = self.model_defaults_inputs.get(field.id).cloned() else {
                continue;
            };
            let value = self.model_defaults_draft.value(field).to_string();
            input.set_value(value, window, cx);
        }
        for (id, slider) in self.model_default_sliders.clone() {
            let Some(field) = MODEL_SETTING_FIELDS
                .iter()
                .find(|field| field.id == id)
            else {
                continue;
            };
            let value = self
                .model_defaults_draft
                .value(field)
                .parse::<f32>()
                .unwrap_or_else(|_| field.default.parse::<f32>().unwrap_or(0.0));
            slider.update(cx, |slider, cx| slider.set_value(value, window, cx));
        }
    }

    fn load_model_defaults_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.selected_model_defaults_key();
        if self.model_defaults_key == key {
            return;
        }
        self.model_defaults_draft = self.config.model_defaults(key.0, &key.1);
        self.model_defaults_key = key;
        self.refresh_model_default_controls(window, cx);
        self.error = None;
        cx.notify();
    }

    fn set_model_default_slider_value(
        &mut self,
        id: &'static str,
        value: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = format!("{value:.2}");
        self.model_defaults_draft
            .values
            .insert(id.to_string(), value.clone());
        if let Some(input) = self.model_defaults_inputs.get(id).cloned() {
            input.set_value(value, window, cx);
        }
        self.error = None;
        cx.notify();
    }

    fn set_model_default_value(
        &mut self,
        id: &'static str,
        value: String,
        cx: &mut Context<Self>,
    ) {
        self.model_defaults_draft.values.insert(id.to_string(), value);
        self.error = None;
        cx.notify();
    }

    fn set_model_default_enabled(
        &mut self,
        id: &'static str,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        self.model_defaults_draft
            .optional
            .insert(id.to_string(), enabled);
        self.error = None;
        cx.notify();
    }

    fn save_model_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for field in MODEL_SETTING_FIELDS.iter().filter(|field| {
            matches!(
                field.kind,
                ModelSettingKind::Text
                    | ModelSettingKind::Multiline
                    | ModelSettingKind::Integer
                    | ModelSettingKind::Float
            )
        }) {
            let Some(input) = self.model_defaults_inputs.get(field.id).cloned() else {
                continue;
            };
            let value = input.value(cx).trim().to_string();
            self.model_defaults_draft
                .values
                .insert(field.id.to_string(), value);
        }
        if let Err(error) = validate_model_defaults(&self.model_defaults_draft) {
            self.error = Some(format!("Modellstandardwerte: {error}"));
            cx.notify();
            return;
        }
        self.refresh_model_default_controls(window, cx);
        let (kind, model) = self.model_defaults_key.clone();
        if model.trim().is_empty() {
            self.error = Some("Wähle zuerst in der Bibliothek ein Modell aus.".into());
            cx.notify();
            return;
        }
        self.config
            .set_model_defaults(kind, &model, &self.model_defaults_draft);
        self.error = None;
        self.persist_config();
        if self.error.is_none() {
            self.status = Some(format!(
                "Standardwerte für {model} gespeichert; laufende Instanzen und Requests bleiben unverändert."
            ));
        }
        cx.notify();
    }

    fn reset_model_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (kind, model) = self.model_defaults_key.clone();
        self.model_defaults_draft = self.config.model_defaults(kind, &model);
        self.refresh_model_default_controls(window, cx);
        self.error = None;
        self.status = Some("Nicht gespeicherte Modellstandardwerte verworfen.".into());
        cx.notify();
    }

    fn set_koboldcpp_value(
        &mut self,
        id: &'static str,
        value: String,
        cx: &mut Context<Self>,
    ) {
        self.koboldcpp_draft.insert(id.to_string(), value);
        self.error = None;
        cx.notify();
    }

    fn save_koboldcpp_settings(&mut self, cx: &mut Context<Self>) {
        for field in KOBOLDCPP_FIELDS.iter().filter(|field| {
            matches!(
                field.kind,
                KoboldCppFieldKind::Text
                    | KoboldCppFieldKind::Integer
                    | KoboldCppFieldKind::Float
            )
        }) {
            let Some(input) = self.koboldcpp_inputs.get(field.id).cloned() else {
                continue;
            };
            let value = input.read(cx).value().trim().to_string();
            self.koboldcpp_draft.insert(field.id.to_string(), value);
        }
        if let Err(error) = validate_koboldcpp(&self.koboldcpp_draft) {
            self.error = Some(format!("KoboldCpp-Einstellungen: {error}"));
            cx.notify();
            return;
        }
        self.config.koboldcpp = compact_koboldcpp_settings(&self.koboldcpp_draft);
        self.error = None;
        self.persist_config();
        if self.error.is_none() {
            self.status = Some(
                "KoboldCpp-Einstellungen gespeichert; das Backend bleibt in Vorbereitung.".into(),
            );
        }
        cx.notify();
    }

    fn reset_koboldcpp_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.koboldcpp_draft = koboldcpp_form_settings(&self.config.koboldcpp);
        for field in KOBOLDCPP_FIELDS.iter().filter(|field| {
            matches!(
                field.kind,
                KoboldCppFieldKind::Text
                    | KoboldCppFieldKind::Integer
                    | KoboldCppFieldKind::Float
            )
        }) {
            let Some(input) = self.koboldcpp_inputs.get(field.id).cloned() else {
                continue;
            };
            let value = self
                .koboldcpp_draft
                .get(field.id)
                .cloned()
                .unwrap_or_else(|| field.default.to_string());
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        self.error = None;
        self.status = Some("Nicht gespeicherte KoboldCpp-Änderungen verworfen.".into());
        cx.notify();
    }

    fn persist_session(&mut self, session_id: Uuid) -> bool {
        let session = self
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .cloned();
        if let Some(session) = session {
            return match self.session_store.save(&session) {
                Ok(()) => true,
                Err(error) => {
                    self.error = Some(format!("Sitzung konnte nicht gespeichert werden: {error}"));
                    false
                }
            };
        }
        self.error = Some("Sitzung konnte nicht gespeichert werden: nicht gefunden.".into());
        false
    }

    fn provider(&mut self, kind: ProviderKind) -> Result<Arc<dyn ModelProvider>, String> {
        if let Some(provider) = self.providers.get(&kind) {
            return Ok(Arc::clone(provider));
        }
        let settings = self.config.provider(kind);
        if !settings.enabled {
            return Err(format!("{} ist deaktiviert.", kind.display_name()));
        }
        let provider = provider_from_settings(kind, &settings, &self.credentials)
            .map_err(|error| error.to_string())?;
        self.providers.insert(kind, Arc::clone(&provider));
        Ok(provider)
    }

    fn start_approval_polling(&self, cx: &Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if this
                    .update(cx, |app, cx| app.poll_approval(cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn poll_approval(&mut self, cx: &mut Context<Self>) {
        let approval_expired = self
            .pending_approval
            .as_ref()
            .is_some_and(|request| Instant::now() >= request.expires_at());
        let question_expired = self
            .pending_question
            .as_ref()
            .is_some_and(|pending| Instant::now() >= pending.request.expires_at());
        if approval_expired {
            self.pending_approval.take();
        }
        if question_expired {
            if let Some(pending) = self.pending_question.take() {
                pending.request.respond_with(ApprovalResponse::Skip);
            }
            self.question_inputs_request = None;
        }
        if approval_expired || question_expired {
            cx.notify();
        }
        if self.pending_approval.is_some() || self.pending_question.is_some() {
            return;
        }
        if let Some(request) = self.approval_broker.try_recv() {
            if request.kind() == ApprovalKind::Question {
                self.pending_question = Some(PendingQuestion {
                    request,
                    selected: HashMap::new(),
                });
            } else {
                self.pending_approval = Some(request);
            }
            cx.notify();
        }
    }

    fn respond_approval(&mut self, allow: bool, cx: &mut Context<Self>) {
        if let Some(request) = self.pending_approval.take() {
            request.respond(allow);
        }
        cx.notify();
    }

    fn toggle_question_option(
        &mut self,
        question_index: usize,
        option_index: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.pending_question.as_mut() else {
            return;
        };
        let Some(question) = pending.request.questions().get(question_index) else {
            return;
        };
        if option_index >= question.options.len() {
            return;
        }
        let id = question.id.clone();
        let multi_select = question.multi_select;
        let selected = pending.selected.entry(id).or_default();
        if multi_select {
            if !selected.remove(&option_index) {
                selected.insert(option_index);
            }
        } else {
            selected.clear();
            selected.insert(option_index);
        }
        cx.notify();
    }

    fn respond_question(
        &mut self,
        skip: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.pending_question.take() else {
            return;
        };
        if skip {
            pending.request.respond_with(ApprovalResponse::Skip);
        } else {
            let mut answers = Vec::new();
            for (index, question) in pending.request.questions().iter().enumerate() {
                let selected = pending
                    .selected
                    .get(&question.id)
                    .into_iter()
                    .flatten()
                    .filter_map(|option| question.options.get(*option))
                    .map(|option| option.label.clone())
                    .collect::<Vec<_>>();
                let custom = self
                    .question_custom_inputs
                    .get(index)
                    .map(|input| input.read(cx).value().trim().to_string())
                    .filter(|value| !value.is_empty());
                answers.push(QuestionAnswer {
                    id: question.id.clone(),
                    selected,
                    custom,
                });
            }
            pending
                .request
                .respond_with(ApprovalResponse::Answers(answers));
        }
        for input in &self.question_custom_inputs {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.question_inputs_request = None;
        cx.notify();
    }

    fn close_approval(&mut self) {
        self.approval_broker.close();
        self.pending_approval.take();
        self.pending_question.take();
        self.question_inputs_request = None;
    }

    fn start_model_polling(&self, cx: &Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                let keep_going = this
                    .update(cx, |app, cx| {
                        if app.config.selected_provider == ProviderKind::LmStudio
                            && !app.models_loading
                        {
                            app.refresh_models(cx);
                        }
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn start_schedule_polling(&self, cx: &Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SCHEDULE_INTERVAL).await;
                let keep_going = this
                    .update_in(cx, |app, window, cx| {
                        app.poll_schedules(window, cx);
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn poll_schedules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.schedules_available || self.streaming.is_some() {
            return;
        }
        let now = Utc::now();
        let candidate = {
            let store = self
                .schedules
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store
                .tasks()
                .iter()
                .find(|task| {
                    if !task.active || task.ended {
                        return false;
                    }
                    let Some(next) = task.next_run_at else {
                        return false;
                    };
                    if next > now {
                        return false;
                    }
                    task.last_scheduled_at
                        .or(task.last_delivered_at)
                        .is_none_or(|last| last + ChronoDuration::seconds(60) <= now)
                })
                .cloned()
        };
        let Some(task) = candidate else {
            return;
        };
        let Some(stored_next) = task.next_run_at else {
            return;
        };
        let resolution = match resolve_due(&task.rrule, stored_next, now) {
            Ok(resolution) => resolution,
            Err(error) => {
                self.set_schedule_error(task.id, error);
                return;
            }
        };
        self.deliver_scheduled(task, resolution, window, cx);
        cx.notify();
    }

    fn deliver_scheduled(
        &mut self,
        mut task: ScheduledTask,
        resolution: OccurrenceResolution,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (target_id, needs_reservation) = match task.target {
            ScheduleTarget::ThisSession => {
                let Some(id) = task.target_session_id else {
                    self.set_schedule_error(task.id, "this_session has no target session".into());
                    return;
                };
                (id, false)
            }
            ScheduleTarget::NewOnce | ScheduleTarget::New => match task.target_session_id {
                Some(id) => (id, false),
                None => (Uuid::new_v4(), true),
            },
        };
        if needs_reservation
            && let Err(error) = self.reserve_schedule_target(&task, target_id)
        {
            self.set_schedule_error(task.id, error);
            return;
        }
        if needs_reservation {
            let store = self
                .schedules
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(updated) = store.tasks().iter().find(|item| item.id == task.id) {
                task = updated.clone();
            }
        }

        if !self.sessions.iter().any(|session| session.id == target_id) {
            if task.target == ScheduleTarget::ThisSession {
                self.set_schedule_error(task.id, "the target session no longer exists".into());
                return;
            }
            let path = self
                .paths
                .sessions_dir()
                .join(format!("{target_id}.json"));
            let session = if path.exists() {
                match self.session_store.load(target_id) {
                    Ok(session) => session,
                    Err(error) => {
                        self.set_schedule_error(
                            task.id,
                            format!("reserved session could not be loaded: {error}"),
                        );
                        return;
                    }
                }
            } else {
                let mut session = Session::new(task.preset.provider, task.preset.model.clone());
                session.id = target_id;
                session.reasoning_effort = task.preset.reasoning_effort;
                session.title = task.title.clone();
                if let Err(error) = self.session_store.save(&session) {
                    self.set_schedule_error(
                        task.id,
                        format!("reserved session could not be created: {error}"),
                    );
                    return;
                }
                session
            };
            self.sessions.insert(0, session);
        }

        let prompt = format!(
            "[MICA-SCHEDULED-TASK]\nTask: {}\nScheduled occurrence (UTC): {}\n\n{}",
            task.title,
            resolution.latest_due.to_rfc3339(),
            task.prompt
        );
        if !self.send_text_with_authority(
            window,
            cx,
            target_id,
            prompt,
            TurnAuthority::Scheduled,
            false,
        ) {
            let error = self
                .error
                .clone()
                .unwrap_or_else(|| "scheduled turn could not be started".into());
            self.set_schedule_error(task.id, error);
            return;
        }
        if let Err(error) = self.commit_schedule_delivery(&task, resolution) {
            self.error = Some(format!(
                "Geplante Nachricht wurde gespeichert, aber der Schedule-Beleg nicht: {error}. Eine Wiederholung ist möglich."
            ));
        }
    }

    fn reserve_schedule_target(
        &mut self,
        task: &ScheduledTask,
        target_id: Uuid,
    ) -> Result<(), String> {
        let mut store = self
            .schedules
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let index = store
            .tasks()
            .iter()
            .position(|item| item.id == task.id)
            .ok_or_else(|| "schedule task not found".to_string())?;
        if store.tasks()[index].updated_at != task.updated_at {
            return Err("schedule_conflict while reserving the target session".into());
        }
        let previous = store.tasks()[index].clone();
        let current = &mut store.tasks_mut()[index];
        current.target_session_id = Some(target_id);
        current.last_error = None;
        current.updated_at = Utc::now().max(previous.updated_at + ChronoDuration::milliseconds(1));
        if let Err(error) = store.save() {
            store.tasks_mut()[index] = previous;
            return Err(error);
        }
        Ok(())
    }

    fn commit_schedule_delivery(
        &mut self,
        task: &ScheduledTask,
        resolution: OccurrenceResolution,
    ) -> Result<(), String> {
        let mut store = self
            .schedules
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let index = store
            .tasks()
            .iter()
            .position(|item| item.id == task.id)
            .ok_or_else(|| "schedule task not found".to_string())?;
        if store.tasks()[index].updated_at != task.updated_at {
            return Err("schedule_conflict while writing the delivery receipt".into());
        }
        let previous = store.tasks()[index].clone();
        let current = &mut store.tasks_mut()[index];
        current.last_delivered_at = Some(Utc::now());
        current.last_scheduled_at = Some(resolution.latest_due);
        current.next_run_at = resolution.next;
        current.last_error = None;
        if resolution.next.is_some() {
            current.active = true;
            current.ended = false;
        } else {
            current.active = false;
            current.ended = true;
        }
        if current.target == ScheduleTarget::New {
            current.target_session_id = None;
        }
        current.updated_at = Utc::now().max(previous.updated_at + ChronoDuration::milliseconds(1));
        if let Err(error) = store.save() {
            store.tasks_mut()[index] = previous;
            return Err(error);
        }
        Ok(())
    }

    fn set_schedule_error(&mut self, id: Uuid, error: String) {
        {
            let mut store = self
                .schedules
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(index) = store.tasks().iter().position(|task| task.id == id) {
                let previous = store.tasks()[index].clone();
                let current = &mut store.tasks_mut()[index];
                current.last_error = Some(error.clone());
                current.updated_at =
                    Utc::now().max(previous.updated_at + ChronoDuration::milliseconds(1));
                if store.save().is_err() {
                    store.tasks_mut()[index] = previous;
                }
            }
        }
        self.error = Some(format!("Geplanter Auftrag {id}: {error}"));
    }

    fn refresh_models(&mut self, cx: &mut Context<Self>) {
        if self.models_loading {
            return;
        }
        let kind = self.config.selected_provider;
        let provider = match self.provider(kind) {
            Ok(provider) => provider,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        self.models_loading = true;
        self.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = mica_backend::runtime()
                .spawn(async move { provider.list_models().await })
                .await;
            this.update(cx, |app, cx| {
                app.models_loading = false;
                if app.config.selected_provider != kind {
                    app.refresh_models(cx);
                    return;
                }
                match result {
                    Ok(Ok(models)) => {
                        app.models = models;
                        app.ensure_model_selection(cx);
                        app.error = None;
                    }
                    Ok(Err(error)) => app.error = Some(error.to_string()),
                    Err(error) => app.error = Some(format!("Modellabfrage abgebrochen: {error}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn ensure_model_selection(&mut self, cx: &mut Context<Self>) {
        let kind = self.config.selected_provider;
        let current = self.config.provider(kind).model.clone();
        if self.models.iter().any(|model| {
            model.id == current && !self.config.is_model_hidden(kind, &model.id)
        }) {
            return;
        }
        if self.models.is_empty() {
            return;
        }
        let selected = self
            .models
            .iter()
            .filter(|model| !self.config.is_model_hidden(kind, &model.id))
            .find(|model| model.loaded)
            .or_else(|| {
                self.models
                    .iter()
                    .find(|model| !self.config.is_model_hidden(kind, &model.id))
            })
            .map(|model| model.id.clone())
            .unwrap_or_default();
        self.config.provider_mut(kind).model = selected.clone();
        if let Some(session) = self.active_session_mut()
            && session.provider == kind
        {
            session.model = selected;
            let id = session.id;
            self.persist_session(id);
        }
        self.persist_config();
        cx.spawn(async move |this, cx| {
            this.update_in(cx, |app, window, cx| {
                app.load_model_defaults_draft(window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn toggle_model_provider(
        &mut self,
        kind: ProviderKind,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.expanded_model_providers.remove(&kind) {
            self.expanded_model_providers.insert(kind);
        }
        cx.notify();
    }

    fn set_model_visible(
        &mut self,
        kind: ProviderKind,
        model_id: String,
        visible: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.stream_change_blocked(cx) {
            return;
        }
        self.config.set_model_hidden(kind, &model_id, !visible);
        let selection_changed = !visible
            && self.config.selected_provider == kind
            && self.config.provider(kind).model == model_id;
        if selection_changed {
            self.config.provider_mut(kind).model.clear();
            if let Some(session) = self.active_session_mut()
                && session.provider == kind
            {
                session.model.clear();
                let id = session.id;
                self.persist_session(id);
            }
        }
        self.persist_config();
        self.ensure_model_selection(cx);
        self.load_model_defaults_draft(window, cx);
        cx.notify();
    }

    fn set_provider_enabled(
        &mut self,
        kind: ProviderKind,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        if self.stream_change_blocked(cx) {
            return;
        }
        self.config.provider_mut(kind).enabled = enabled;
        self.providers.remove(&kind);
        if self.config.selected_provider == kind {
            self.models.clear();
            if enabled {
                self.refresh_models(cx);
            }
        }
        self.persist_config();
        cx.notify();
    }

    fn select_provider(
        &mut self,
        kind: ProviderKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.stream_change_blocked(cx) {
            return;
        }
        if !self.config.provider(kind).enabled {
            self.error = Some(format!("{} ist deaktiviert.", kind.display_name()));
            cx.notify();
            return;
        }
        self.config.selected_provider = kind;
        self.expanded_model_providers.insert(kind);
        let model = self.config.provider(kind).model.clone();
        if let Some(session) = self.active_session_mut() {
            session.provider = kind;
            session.model = model;
            let id = session.id;
            self.persist_session(id);
        }
        self.persist_config();
        self.models.clear();
        self.load_model_defaults_draft(window, cx);
        self.refresh_models(cx);
        cx.notify();
    }

    fn select_model(
        &mut self,
        kind: ProviderKind,
        model_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.stream_change_blocked(cx) {
            return;
        }
        if self.config.selected_provider != kind
            || self.config.is_model_hidden(kind, &model_id)
            || !self.models.iter().any(|model| model.id == model_id)
        {
            return;
        }
        self.config.provider_mut(kind).model = model_id.clone();
        if let Some(session) = self.active_session_mut()
            && session.provider == kind
        {
            session.model = model_id;
            let id = session.id;
            self.persist_session(id);
        }
        self.persist_config();
        self.load_model_defaults_draft(window, cx);
        cx.notify();
    }

    fn set_reasoning_effort(
        &mut self,
        effort: ReasoningEffort,
        persist: bool,
        cx: &mut Context<Self>,
    ) {
        if self.streaming.is_some() {
            return;
        }
        self.config.reasoning_effort = effort;
        if let Some(session_id) = self.active_session_id {
            if let Some(session) = self.active_session_mut() {
                session.reasoning_effort = effort;
            }
            if persist {
                self.persist_session(session_id);
            }
        }
        if persist {
            self.persist_config();
        }
        cx.notify();
    }

    fn sync_effort_slider(&self, window: &mut Window, cx: &mut Context<Self>) {
        let effort = self
            .active_session()
            .map(|session| session.reasoning_effort)
            .unwrap_or(self.config.reasoning_effort);
        self.effort_slider.update(cx, |slider, cx| {
            slider.set_value(effort.slider_value(), window, cx);
        });
    }

    fn select_session(
        &mut self,
        session_id: Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.stream_change_blocked(cx) {
            return;
        }
        self.active_session_id = Some(session_id);
        self.show_settings = false;
        self.show_context = false;
        self.show_context_raw = false;
        let selection = self.active_session().map(|session| {
            (
                session.provider,
                session.model.clone(),
                session.reasoning_effort,
            )
        });
        if let Some((kind, model, effort)) = selection {
            self.config.selected_provider = kind;
            self.config.provider_mut(kind).model = model;
            self.config.reasoning_effort = effort;
        }
        self.sync_effort_slider(window, cx);
        self.persist_config();
        self.models.clear();
        self.error = None;
        self.status = None;
        self.refresh_models(cx);
        self.render_pending_charts(cx);
        cx.notify();
    }

    fn new_chat(&mut self, cx: &mut Context<Self>) {
        if self.stream_change_blocked(cx) {
            return;
        }
        let mut session = Session::new(
            self.config.selected_provider,
            self.config.provider(self.config.selected_provider).model.clone(),
        );
        session.reasoning_effort = self.config.reasoning_effort;
        let id = session.id;
        if let Err(error) = self.session_store.save(&session) {
            self.error = Some(format!("Neuer Chat konnte nicht gespeichert werden: {error}"));
            return;
        }
        self.sessions.insert(0, session);
        self.active_session_id = Some(id);
        self.show_settings = false;
        self.show_context = false;
        self.show_context_raw = false;
        self.error = None;
        self.status = None;
        cx.notify();
    }

    fn delete_session(
        &mut self,
        session_id: Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .streaming
            .as_ref()
            .is_some_and(|stream| stream.session_id == session_id)
        {
            self.error = Some(
                "Stoppe die laufende Antwort, bevor du diesen Chat löschst.".into(),
            );
            cx.notify();
            return;
        }
        if let Err(error) = self.session_store.delete(session_id) {
            self.error = Some(format!("Chat konnte nicht gelöscht werden: {error}"));
            cx.notify();
            return;
        }
        let was_active = self.active_session_id == Some(session_id);
        self.sessions.retain(|session| session.id != session_id);
        self.charts
            .retain(|key, _| key.session_id != session_id);
        let session_key = session_id.to_string();
        self.activity_expanded
            .retain(|key| !key.contains(&session_key));
        if was_active {
            if let Some(next_id) = self.sessions.first().map(|session| session.id) {
                self.select_session(next_id, window, cx);
            } else {
                self.new_chat(cx);
            }
        } else {
            cx.notify();
        }
    }

    fn abort_stream(&mut self) {
        if let Some(stream) = &self.streaming {
            stream.cancel.abort();
        }
        self.close_approval();
    }

    fn stream_change_blocked(&mut self, cx: &mut Context<Self>) -> bool {
        if self.code_run.is_some() {
            self.error = Some(
                "Die Code-Ausführung läuft noch. Warte auf ihr Ende, bevor du den Kontext wechselst."
                    .into(),
            );
            cx.notify();
            return true;
        }
        if self.streaming.is_none() {
            return false;
        }
        self.abort_stream();
        self.status = Some("Abbruch läuft. Bitte danach erneut auswählen.".into());
        cx.notify();
        true
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send_with_authority(window, cx, TurnAuthority::Human);
    }

    fn send_with_authority(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        authority: TurnAuthority,
    ) {
        let text = self.draft.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        let session_id = match self.active_session_id {
            Some(session_id) => session_id,
            None => {
                self.new_chat(cx);
                let Some(session_id) = self.active_session_id else {
                    return;
                };
                session_id
            }
        };
        if authority == TurnAuthority::Human
            && (text == "/plan" || text == "/plan off" || text.starts_with("/plan "))
        {
            self.handle_plan_command(window, cx, session_id, &text);
            return;
        }
        self.send_text_with_authority(window, cx, session_id, text, authority, true);
    }

    fn toggle_code_console(&mut self, cx: &mut Context<Self>) {
        self.code_console_open = !self.code_console_open;
        cx.notify();
    }

    fn toggle_code_mode(&mut self, cx: &mut Context<Self>) {
        if self.stream_change_blocked(cx) {
            return;
        }
        let Some(session_id) = self.active_session_id else {
            return;
        };
        let Some(session) = self
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
        else {
            return;
        };
        let previous = session.code_mode;
        let active = !previous;
        session.code_mode = active;
        session.touch();
        if !self.persist_session(session_id) {
            if let Some(session) = self
                .sessions
                .iter_mut()
                .find(|session| session.id == session_id)
            {
                session.code_mode = previous;
            }
            cx.notify();
            return;
        }
        if !active {
            self.code_console_open = false;
        }
        self.error = None;
        self.status = Some(if active {
            "Code-Modus aktiv: Chat mit Projektordner und Sandbox für Code, Tests und Werkzeuge."
        } else {
            "Chat-Modus aktiv."
        }
        .into());
        cx.notify();
    }

    fn toggle_plan_mode(&mut self, cx: &mut Context<Self>) {
        if self.code_run.is_some() {
            self.error = Some("Warte auf das Ende der Code-Ausführung, bevor du den Plan Mode wechselst.".into());
            cx.notify();
            return;
        }
        if self.streaming.is_some() {
            self.error = Some("Stoppe die laufende Antwort, bevor du den Plan Mode wechselst.".into());
            cx.notify();
            return;
        }
        let Some(session_id) = self.active_session_id else {
            return;
        };
        let Some(session) = self
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
        else {
            return;
        };
        let previous = session.plan_mode;
        let active = !previous;
        session.plan_mode = active;
        session.touch();
        if !self.persist_session(session_id) {
            if let Some(session) = self
                .sessions
                .iter_mut()
                .find(|session| session.id == session_id)
            {
                session.plan_mode = previous;
            }
            cx.notify();
            return;
        }
        self.error = None;
        self.status = Some(
            if active {
                "Plan Mode aktiv: nur Read-only-Werkzeuge."
            } else {
                "Plan Mode deaktiviert."
            }
            .into(),
        );
        cx.notify();
    }

    fn handle_plan_command(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        session_id: Uuid,
        text: &str,
    ) {
        if self.streaming.is_some() {
            self.error = Some("Stoppe die laufende Antwort, bevor du den Plan Mode wechselst.".into());
            cx.notify();
            return;
        }
        let (active, message) = if text == "/plan off" {
            (false, None)
        } else if text == "/plan" {
            (true, None)
        } else {
            let message = text
                .strip_prefix("/plan ")
                .map(str::trim)
                .filter(|message| !message.is_empty())
                .map(str::to_string);
            let Some(message) = message else {
                return;
            };
            (true, Some(message))
        };
        let Some(session) = self
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
        else {
            self.error = Some("Die Ziel-Sitzung wurde nicht gefunden.".into());
            cx.notify();
            return;
        };
        session.plan_mode = active;
        session.touch();
        if !self.persist_session(session_id) {
            cx.notify();
            return;
        }
        self.draft.update(cx, |input, cx| input.set_value("", window, cx));
        self.error = None;
        if let Some(message) = message {
            self.send_text_with_authority(
                window,
                cx,
                session_id,
                message,
                TurnAuthority::Human,
                true,
            );
        } else {
            self.status = Some(if active {
                "Plan Mode aktiv: nur Read-only-Werkzeuge."
            } else {
                "Plan Mode deaktiviert."
            }
            .into());
            cx.notify();
        }
    }

    fn run_code_in_sandbox(&mut self, cx: &mut Context<Self>) {
        if self.code_run.is_some() {
            self.error = Some("Die Code-Ausführung läuft bereits.".into());
            cx.notify();
            return;
        }
        if self.streaming.is_some() {
            self.error = Some("Stoppe die laufende Chat-Antwort, bevor du die direkte Konsole startest.".into());
            cx.notify();
            return;
        }
        let Some(session_id) = self.active_session_id else {
            return;
        };
        let Some(session) = self.sessions.iter().find(|session| session.id == session_id) else {
            self.error = Some("Die Ziel-Sitzung wurde nicht gefunden.".into());
            cx.notify();
            return;
        };
        if !session.code_mode {
            return;
        }
        if session.plan_mode {
            self.error = Some("Der Plan Mode ist read-only. Deaktiviere ihn vor der Code-Ausführung.".into());
            cx.notify();
            return;
        }
        let kind = session.provider;
        let model = session.model.clone();
        let reasoning_effort = session.reasoning_effort;
        let code = self.code_draft.read(cx).value().trim().to_string();
        if code.is_empty() {
            self.error = Some("Bitte gib zuerst TypeScript-Code ein.".into());
            cx.notify();
            return;
        }
        let workspace = match self.workspace_for_session(session_id) {
            Ok(workspace) => workspace,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        let generation = Uuid::new_v4();
        let turn_tools = match self.build_turn_tools(
            session_id,
            generation,
            kind,
            &model,
            reasoning_effort,
            None,
            TurnAuthority::Human,
            false,
            workspace,
        ) {
            Ok(tools) => tools,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        let TurnTools {
            tools,
            code_available,
            runtime_notice,
            ..
        } = turn_tools;
        if !code_available {
            self.error = Some(
                "Die app-eigene Deno-Laufzeit wurde nicht gefunden. Es wurde kein Code ausgeführt."
                    .into(),
            );
            cx.notify();
            return;
        }
        let call = ToolCall {
            id: format!("manual-code-{generation}"),
            name: "run_code".into(),
            arguments: serde_json::json!({
                "code": code,
                "description": "Manuelle Ausführung im Mica-Code-Modus",
                "timeoutMs": mica_backend::DEFAULT_TIMEOUT_MS,
            })
            .to_string(),
        };
        self.code_run = Some(CodeRunView {
            session_id,
            generation,
        });
        self.code_result = None;
        self.error = None;
        self.status = Some(runtime_notice.unwrap_or_else(|| {
            "Code läuft in der isolierten Deno-Sandbox …".into()
        }));
        cx.spawn(async move |this, cx| {
            let result = mica_backend::runtime()
                .spawn(async move { tools.call_tool(&call).await })
                .await;
            this.update(cx, |app, cx| {
                let matches = app.code_run.as_ref().is_some_and(|run| {
                    run.session_id == session_id && run.generation == generation
                });
                if !matches {
                    return;
                }
                app.code_run = None;
                let (output, is_error) = match result {
                    Ok(Ok(output)) => {
                        let mut text = output.content;
                        if !output.attachments.is_empty() {
                            text.push_str(&format!(
                                "\n{} Datei-Anhang/Anhänge wurde(n) von der Sandbox erzeugt.",
                                output.attachments.len()
                            ));
                        }
                        app.status = Some("Code-Ausführung abgeschlossen.".into());
                        (text, false)
                    }
                    Ok(Err(error)) => {
                        app.status = Some("Code-Ausführung mit Fehler beendet.".into());
                        (error.to_string(), true)
                    }
                    Err(error) => {
                        app.status = Some("Code-Ausführung konnte nicht abgeschlossen werden.".into());
                        (error.to_string(), true)
                    }
                };
                app.code_result = Some(CodeResultView {
                    session_id,
                    output,
                    is_error,
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn build_turn_tools(
        &mut self,
        session_id: Uuid,
        generation: Uuid,
        kind: ProviderKind,
        model: &str,
        reasoning_effort: ReasoningEffort,
        goal: Option<Goal>,
        authority: TurnAuthority,
        plan_mode: bool,
        workspace: PathBuf,
    ) -> Result<TurnTools, String> {
        self.close_approval();
        let approval_broker = Arc::new(ApprovalBroker::new());
        self.approval_broker = approval_broker.clone();
        let interaction_state = Arc::new(Mutex::new(
            TurnToolState::new(session_id, generation).with_goal_context(goal, authority),
        ));
        let plan_state = Arc::new(Mutex::new(PlanModeState::new(
            session_id,
            generation,
            plan_mode,
        )));
        let native_tools = NativeTools::new(workspace.clone())
            .map_err(|error| error.to_string())?
            .with_approval(approval_broker.clone(), session_id, generation);
        let registry = McpRegistry::new(self.config.mcp_servers.clone(), self.credentials.clone());
        let mut direct_executors: Vec<Arc<dyn ToolExecutor>> = vec![
            Arc::new(native_tools.clone()),
            Arc::new(registry),
            Arc::new(SessionTools::new(
                native_tools.clone(),
                interaction_state.clone(),
                session_id,
                generation,
            )),
            Arc::new(AskUserQuestionTools::new(
                approval_broker.clone(),
                session_id,
                generation,
            )),
            Arc::new(SessionQueryTools::new(self.session_store.clone(), session_id)),
        ];
        if self.schedules_available {
            direct_executors.push(Arc::new(ScheduleTools::new(
                self.schedules.clone(),
                session_id,
                SessionPreset {
                    provider: kind,
                    model: model.to_string(),
                    reasoning_effort,
                },
            )));
        }
        #[cfg(windows)]
        direct_executors.push(Arc::new(ComputerTools::new(
            native_tools.clone(),
            approval_broker.clone(),
            session_id,
            generation,
        )));
        let direct_tools: Arc<dyn ToolExecutor> =
            Arc::new(CompositeTools::new(direct_executors));
        let skill_tools: Arc<dyn ToolExecutor> = Arc::new(SkillTools::new(direct_tools.clone()));
        let direct_tools: Arc<dyn ToolExecutor> =
            Arc::new(CompositeTools::new(vec![direct_tools, skill_tools]));
        let mut runtime_notice = None;
        let mut code_available = false;
        let tools_dir = self.runtime_tools_dir();
        let tools: Arc<dyn ToolExecutor> = match discover_deno(&tools_dir) {
            Some(deno_path) => {
                let python_tools = PythonTools::discover(
                    native_tools.clone(),
                    &tools_dir,
                    deno_path.clone(),
                )
                .map_err(|error| format!("Python-Laufzeit konnte nicht starten: {error}"))?;
                let mut inner_tools: Vec<Arc<dyn ToolExecutor>> = vec![direct_tools.clone()];
                let mut outer_tools: Vec<Arc<dyn ToolExecutor>> = vec![direct_tools.clone()];
                if let Some(python_tools) = python_tools {
                    inner_tools.push(Arc::new(python_tools.clone()));
                    outer_tools.push(Arc::new(python_tools));
                } else {
                    runtime_notice = Some(
                        "Pyodide-Laufzeit nicht gefunden; TypeScript und native Werkzeuge bleiben aktiv."
                            .to_string(),
                    );
                }
                let code_tools = CodeTools::new(
                    Arc::new(CompositeTools::new(inner_tools)),
                    deno_path,
                    workspace,
                )
                .map_err(|error| format!("Code-Laufzeit konnte nicht starten: {error}"))?;
                code_available = true;
                outer_tools.insert(0, Arc::new(code_tools));
                Arc::new(CompositeTools::new(outer_tools))
            }
            None => {
                runtime_notice = Some(
                    "Deno-Laufzeit nicht gefunden; direkte native Werkzeuge bleiben aktiv.".to_string(),
                );
                direct_tools
            }
        };
        let tools: Arc<dyn ToolExecutor> = Arc::new(PlanModeTools::new(
            tools,
            plan_state.clone(),
            approval_broker,
            self.session_store.clone(),
            session_id,
            generation,
        ));
        Ok(TurnTools {
            tools,
            interaction_state,
            plan_state,
            runtime_notice,
            code_available,
        })
    }

    fn send_text_with_authority(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        session_id: Uuid,
        text: String,
        authority: TurnAuthority,
        restore_draft: bool,
    ) -> bool {
        if self.code_run.is_some() {
            self.error = Some("Die Code-Ausführung läuft noch. Warte auf ihr Ende.".into());
            cx.notify();
            return false;
        }
        if self.streaming.is_some() {
            self.error = Some(
                "Die aktuelle Antwort läuft noch. Stoppe sie oder warte auf ihren Abschluss.".into(),
            );
            cx.notify();
            return false;
        }
        let Some(session) = self.sessions.iter().find(|session| session.id == session_id) else {
            self.error = Some("Die Ziel-Sitzung wurde nicht gefunden.".into());
            cx.notify();
            return false;
        };
        let kind = session.provider;
        let model = session.model.clone();
        let reasoning_effort = session.reasoning_effort;
        let goal = session.goal.clone();
        let plan_mode = session.plan_mode;
        let code_mode = session.code_mode;
        let user_message_index = session.messages.len();
        let previous_title = session.title.clone();
        let workspace = match self.workspace_for_session(session_id) {
            Ok(workspace) => workspace,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return false;
            }
        };
        let pricing = self
            .models
            .iter()
            .find(|info| info.id == model)
            .and_then(|info| info.pricing);
        if model.trim().is_empty() {
            self.error = Some("Wähle in den Einstellungen zuerst ein Modell aus.".into());
            cx.notify();
            return false;
        }
        let provider = match self.provider(kind) {
            Ok(provider) => provider,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return false;
            }
        };
        let generation = Uuid::new_v4();
        let turn_tools = match self.build_turn_tools(
            session_id,
            generation,
            kind,
            &model,
            reasoning_effort,
            goal,
            authority,
            plan_mode,
            workspace,
        ) {
            Ok(tools) => tools,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return false;
            }
        };
        let TurnTools {
            tools,
            interaction_state,
            plan_state,
            runtime_notice,
            ..
        } = turn_tools;

        if let Some(session) = self
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
        {
            let message = match authority {
                TurnAuthority::Human => Message::user(text.clone()),
                TurnAuthority::AutomaticGoal => Message::system(text.clone())
                    .with_origin(MessageOrigin::GoalContinuation),
                TurnAuthority::Scheduled => {
                    Message::system(text.clone()).with_origin(MessageOrigin::Scheduled)
                }
            };
            session.messages.push(message);
            session.ensure_title_from_first_message();
            session.touch();
        }
        if !self.persist_session(session_id) {
            if let Some(session) = self
                .sessions
                .iter_mut()
                .find(|session| session.id == session_id)
            {
                session.messages.truncate(user_message_index);
                session.title = previous_title.clone();
            }
            cx.notify();
            return false;
        }
        if restore_draft {
            self.draft.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.error = None;
        self.status = runtime_notice;
        self.scroll_handle.scroll_to_bottom();

        let mut request = ChatRequest::new(
            model,
            self.sessions
                .iter()
                .find(|session| session.id == session_id)
                .map(|session| session.messages.clone())
                .unwrap_or_default(),
        );
        request.reasoning_effort = reasoning_effort;
        request.code_mode = code_mode;
        let (cancel, registration) = AbortHandle::new_pair();
        self.streaming = Some(StreamingView::new(
            session_id,
            generation,
            cancel,
            user_message_index,
            previous_title,
            text,
            restore_draft,
            kind,
            pricing,
            interaction_state,
            plan_state,
        ));
        let (sender, mut receiver) = mpsc::unbounded::<StreamEvent>();

        cx.spawn(async move |this, cx| {
            let backend = mica_backend::runtime().spawn(Abortable::new(
                async move {
                    let engine = ChatEngine::new(provider, tools);
                    let mut stream = match engine.run(request).await {
                        Ok(stream) => stream,
                        Err(error) => {
                            let _ = sender.unbounded_send(StreamEvent {
                                session_id,
                                generation,
                                event: Err(error.to_string()),
                            });
                            return;
                        }
                    };
                    while let Some(event) = stream.next().await {
                        let event = event.map_err(|error| error.to_string());
                        if sender
                            .unbounded_send(StreamEvent {
                                session_id,
                                generation,
                                event,
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                },
                registration,
            ));

            while let Some(event) = receiver.next().await {
                if this
                    .update(cx, |app, cx| app.handle_stream_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
            drop(receiver);
            let _ = backend.await;
            let completed = this.update_in(cx, |app, window, cx| {
                app.complete_stream(session_id, generation, Some(window), cx);
            });
            if completed.is_err() {
                this.update(cx, |app, cx| {
                    app.complete_stream(session_id, generation, None, cx);
                })
                .ok();
            }
        })
        .detach();
        self.start_throughput_timer(generation, cx);
        cx.notify();
        true
    }

    fn start_throughput_timer(&self, generation: Uuid, cx: &Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(THROUGHPUT_INTERVAL).await;
                let active = this
                    .update(cx, |app, cx| {
                        let matches = app
                            .streaming
                            .as_ref()
                            .is_some_and(|stream| stream.generation == generation);
                        if !matches {
                            return false;
                        }
                        if let Some(stream) = app.streaming.as_mut() {
                            if !stream.text.is_empty() {
                                let text = stream.text.clone();
                                stream.throughput.record_text(&text);
                                stream.current_tps = stream.throughput.current_tokens_per_second();
                            }
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !active {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_stream_event(&mut self, event: StreamEvent, cx: &mut Context<Self>) {
        if !self.streaming.as_ref().is_some_and(|stream| {
            stream.session_id == event.session_id && stream.generation == event.generation
        }) {
            return;
        }
        let event = match event.event {
            Ok(event) => event,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        let Some(stream) = self.streaming.as_mut() else {
            return;
        };
        match event {
            EngineEvent::StepStarted { step, request } => {
                let plan_mode = stream
                    .plan_state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .active();
                if let Some(session) = self
                    .sessions
                    .iter_mut()
                    .find(|session| session.id == stream.session_id)
                {
                    session.plan_mode = plan_mode;
                }
                stream
                    .context_history
                    .push(ContextSnapshot::from_request(step, &request));
                stream.step_started = Instant::now();
                stream.current_step = step;
                stream.reasoning.clear();
                stream.text.clear();
                stream.throughput = Throughput::default();
                stream.current_tps = 0.0;
            }
            EngineEvent::ReasoningDelta(delta) => {
                stream.reasoning.push_str(&delta);
            }
            EngineEvent::TextDelta(delta) => {
                stream.text.push_str(&delta);
                stream.throughput.record_text(&stream.text);
                stream.current_tps = stream.throughput.current_tokens_per_second();
            }
            EngineEvent::ToolStarted(call) => {
                let step = stream.current_step;
                stream.tools.push(ToolView {
                    call,
                    output: None,
                    is_error: false,
                    step,
                });
            }
            EngineEvent::ToolFinished {
                call,
                output,
                is_error,
            } => {
                if let Some(tool) = stream
                    .tools
                    .iter_mut()
                    .rev()
                    .find(|tool| tool.call.id == call.id)
                {
                    tool.output = Some(output);
                    tool.is_error = is_error;
                }
            }
            EngineEvent::StepFinished { message, usage } => {
                let duration_ms = stream.step_started.elapsed().as_millis().max(1) as u64;
                stream.throughput.finish(Some(usage.completion_tokens));
                stream.completed_steps.push(StepView {
                    message,
                    output_tokens: usage.completion_tokens,
                    context_usage: usage,
                    duration_ms,
                });
                stream.context_usage = usage;
                if let Some(snapshot) = stream.context_history.last_mut() {
                    snapshot.set_usage(usage);
                }
                stream.reasoning.clear();
                stream.text.clear();
                stream.throughput = Throughput::default();
                stream.current_tps = 0.0;
                stream.step_started = Instant::now();
            }
            EngineEvent::Usage(usage) => stream.latest_usage = usage,
            EngineEvent::Finished { messages, usage } => {
                stream.final_messages = Some(messages);
                stream.final_usage = Some(usage);
                stream.latest_usage = usage;
            }
        }
        self.scroll_handle.scroll_to_bottom();
        cx.notify();
    }

    fn complete_stream(
        &mut self,
        session_id: Uuid,
        generation: Uuid,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if !self.streaming.as_ref().is_some_and(|stream| {
            stream.session_id == session_id && stream.generation == generation
        }) {
            return;
        }
        let mut stream = self.streaming.take().expect("stream was checked above");
        let plan_mode = stream
            .plan_state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .active();
        if let Some(session) = self
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
        {
            session.plan_mode = plan_mode;
        }
        let pricing = self
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .and_then(|session| self.pricing_for_session(session, stream.pricing));
        if let Some(snapshot) = stream.context_history.last_mut()
            && let Some(messages) = stream.final_messages.as_ref()
        {
            snapshot.refresh_messages(messages);
        }
        let finished = match (stream.final_messages, stream.final_usage) {
            (Some(messages), Some(usage)) => Some((messages, usage)),
            _ => None,
        };
        let mut goal_continuation = None;
        if let Some((messages, usage)) = finished {
            if let Some(session) = self
                .sessions
                .iter_mut()
                .find(|session| session.id == session_id)
            {
                let previous_assistant_count = session
                    .messages
                    .iter()
                    .filter(|message| message.role == Role::Assistant)
                    .count();
                let assistant_indices: Vec<usize> = messages
                    .iter()
                    .enumerate()
                    .filter_map(|(index, message)| (message.role == Role::Assistant).then_some(index))
                    .collect();
                let context_usage = stream
                    .completed_steps
                    .last()
                    .map(|step| step.context_usage)
                    .unwrap_or_default();
                session.messages = messages;
                let interaction = stream
                    .interaction_state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if let Some(todos) = interaction.todos() {
                    session.todos = todos;
                }
                for presented in interaction.presentations() {
                    if !session
                        .presentations
                        .iter()
                        .any(|existing| existing.path == presented.path)
                    {
                        session.presentations.push(presented);
                    }
                }
                if interaction.goal_touched() {
                    session.goal = interaction.goal();
                }
                let authority = interaction.authority();
                let continue_goal = interaction.continue_goal();
                drop(interaction);
                if authority == TurnAuthority::AutomaticGoal {
                    if let Some(goal) = session.goal.as_mut() {
                        goal.record_round();
                    }
                }
                if continue_goal {
                    goal_continuation = session.goal.as_ref().and_then(|goal| {
                        (goal.status == GoalStatus::Active && goal.rounds < goal.max_goal_rounds)
                            .then(|| goal.objective.clone())
                    });
                }
                session.usage = session.usage.merged(usage);
                session.context_usage = context_usage;
                session.record_context_history(stream.context_history);
                session.record_cost(stream.provider, pricing, usage);
                for (step, metric) in stream.completed_steps.iter().enumerate() {
                    if let Some(message_index) =
                        assistant_indices.get(previous_assistant_count + step).copied()
                    {
                        session.answer_metrics.push(AnswerMetric {
                            message_index,
                            output_tokens: metric.output_tokens,
                            duration_ms: metric.duration_ms,
                        });
                    }
                }
                session.touch();
            }
        } else {
            if let Some(session) = self
                .sessions
                .iter_mut()
                .find(|session| session.id == session_id)
            {
                session.messages.truncate(stream.user_message_index);
                session.title = stream.previous_title.clone();
                session.usage = session.usage.merged(stream.latest_usage);
                session.record_cost(stream.provider, pricing, stream.latest_usage);
                session.touch();
            }
            if stream.restore_draft
                && let Some(window) = window.as_deref_mut()
            {
                self.draft.update(cx, |input, cx| {
                    input.set_value(stream.draft_text.clone(), window, cx);
                });
            }
            if self.error.is_none() {
                self.status = Some(
                    "Antwort nicht abgeschlossen; der unvollständige Turn wurde verworfen.".into(),
                );
            }
        }
        self.persist_session(session_id);
        self.close_approval();
        self.render_pending_charts(cx);
        if let Some(objective) = goal_continuation
            && let Some(window) = window.as_deref_mut()
        {
            let prompt = format!(
                "[MICA-GOAL-CONTINUATION]\nArbeite in dieser automatischen Runde weiter am aktiven Ziel. Prüfe den bisherigen Stand und nutze get_goal/update_goal mit der aktuellen Revision.\n\nObjective:\n{objective}"
            );
            self.send_text_with_authority(
                window,
                cx,
                session_id,
                prompt,
                TurnAuthority::AutomaticGoal,
                false,
            );
        }
        cx.notify();
    }

    fn save_credential(&mut self, environment: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.credential_inputs.get(environment).cloned() else {
            return;
        };
        let value = input.read(cx).value().trim().to_string();
        match self.credentials.set(environment, &value) {
            Ok(()) => {
                self.credential_configured.insert(environment.to_string());
                input.update(cx, |input, cx| input.set_value("", window, cx));
                self.status = Some(format!("{environment} wurde sicher gespeichert."));
                self.error = None;
                for kind in ProviderKind::ALL {
                    if kind.credential_env() == environment {
                        self.providers.remove(&kind);
                        if self.config.selected_provider == kind {
                            self.models.clear();
                            self.refresh_models(cx);
                        }
                    }
                }
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn delete_credential(
        &mut self,
        environment: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.credentials.delete(environment) {
            Ok(()) => {
                self.credential_configured.remove(environment);
                if let Some(input) = self.credential_inputs.get(environment).cloned() {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
                self.status = Some(format!("{environment} wurde entfernt."));
                self.error = None;
                for kind in ProviderKind::ALL {
                    if kind.credential_env() == environment {
                        self.providers.remove(&kind);
                        if self.config.selected_provider == kind {
                            self.models.clear();
                            self.refresh_models(cx);
                        }
                    }
                }
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn toggle_mcp(&mut self, index: usize, enabled: bool, cx: &mut Context<Self>) {
        if self.stream_change_blocked(cx) {
            return;
        }
        if let Some(server) = self.config.mcp_servers.get_mut(index) {
            server.enabled = enabled;
        }
        self.persist_config();
        cx.notify();
    }

    fn reset_lm_studio_cache(&mut self, cx: &mut Context<Self>) {
        match self.provider(ProviderKind::LmStudio) {
            Ok(provider) => {
                provider.reset_cache();
                self.status = Some("Lokaler LM-Studio-Cache-Verlauf wurde zurückgesetzt.".into());
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn render_pending_charts(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.active_session() else {
            return;
        };
        let requests = collect_chart_requests(session);
        if requests.is_empty() {
            return;
        }
        if self.chart_renderer.is_none() {
            if let Some(error) = self.chart_renderer_error.clone() {
                for (key, _, _) in requests {
                    self.charts.entry(key).or_insert(ChartViewState::Error(error.clone()));
                }
            } else {
                self.ensure_chart_renderer(cx);
            }
            return;
        }
        let renderer = self.chart_renderer.as_ref().expect("checked above").clone();
        for (key, kind, source) in requests {
            if self.charts.contains_key(&key) {
                continue;
            }
            self.charts.insert(key, ChartViewState::Loading);
            let renderer = Arc::clone(&renderer);
            cx.spawn(async move |this, cx| {
                let result = mica_backend::runtime()
                    .spawn(async move { renderer.render(kind, &source).await })
                    .await;
                this.update(cx, |app, cx| {
                    let state = match result {
                        Ok(Ok(chart)) => ChartViewState::Ready(Arc::new(chart)),
                        Ok(Err(error)) => ChartViewState::Error(error.to_string()),
                        Err(error) => ChartViewState::Error(error.to_string()),
                    };
                    app.charts.insert(key, state);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    fn ensure_chart_renderer(&mut self, cx: &mut Context<Self>) {
        if self.chart_renderer_loading || self.chart_renderer.is_some() {
            return;
        }
        self.chart_renderer_loading = true;
        let settings = self.config.charts.clone();
        cx.spawn(async move |this, cx| {
            let result = mica_backend::runtime()
                .spawn(async move { ChartRenderer::new(settings) })
                .await;
            this.update(cx, |app, cx| {
                app.chart_renderer_loading = false;
                match result {
                    Ok(Ok(renderer)) => {
                        app.chart_renderer = Some(Arc::new(renderer));
                        app.chart_renderer_error = None;
                    }
                    Ok(Err(error)) => app.chart_renderer_error = Some(error.to_string()),
                    Err(error) => app.chart_renderer_error = Some(error.to_string()),
                }
                app.render_pending_charts(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn export_chart(&mut self, key: ChartKey, cx: &mut Context<Self>) {
        let Some(ChartViewState::Ready(chart)) = self.charts.get(&key).cloned() else {
            return;
        };
        let Some(renderer) = self.chart_renderer.clone() else {
            self.error = Some("Der Chart-Renderer ist nicht verfügbar.".into());
            return;
        };
        let short_id = key.session_id.simple().to_string();
        let export_id = Uuid::new_v4().simple().to_string();
        let file_name = format!(
            "chart-{}-{}-{}-{}.svg",
            key.message_index,
            key.block_index,
            &short_id[..8],
            &export_id[..8]
        );
        match renderer.export_svg(&self.workspace, &chart, &file_name) {
            Ok(path) => {
                self.status = Some(format!("Diagramm exportiert: {}", path.display()));
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn pricing_for_session(
        &self,
        session: &Session,
        captured: Option<Pricing>,
    ) -> Option<Pricing> {
        captured.or_else(|| {
            self.models
                .iter()
                .find(|model| model.id == session.model)
                .and_then(|model| model.pricing)
        })
    }

    fn current_cost(&self) -> (f64, bool) {
        let Some(session) = self.active_session() else {
            return (0.0, false);
        };
        let mut cost = session.estimated_cost_usd;
        let mut complete = session.cost_is_complete;
        if let Some(stream) = &self.streaming
            && stream.session_id == session.id
            && stream.provider != ProviderKind::LmStudio
            && stream.latest_usage.normalized_total() > 0
        {
            if let Some(pricing) = self.pricing_for_session(session, stream.pricing) {
                cost += pricing.estimate_cost(stream.latest_usage);
            } else {
                complete = false;
            }
        }
        (cost, complete)
    }

    fn current_cost_label(&self) -> Option<String> {
        let session = self.active_session().cloned()?;
        let model = self.current_model();
        let usage = self.current_usage();
        let (estimated_cost, cost_complete) = self.current_cost();
        let has_usage = usage.normalized_total() > 0;
        let known_free = model
            .as_ref()
            .and_then(|model| model.pricing)
            .is_some_and(|pricing| pricing.is_free());
        if estimated_cost <= 0.0 && known_free {
            return None;
        }
        let cost_available = has_usage
            || session.provider == ProviderKind::LmStudio
            || model.as_ref().and_then(|model| model.pricing).is_some();
        if !cost_available || (has_usage && !cost_complete && estimated_cost <= 0.0) {
            return Some("—".into());
        }
        let formatted = format_usd(estimated_cost);
        Some(if has_usage && !cost_complete {
            format!("ab {formatted}")
        } else {
            formatted
        })
    }

    fn current_usage(&self) -> Usage {
        let Some(session) = self.active_session() else {
            return Usage::default();
        };
        if let Some(stream) = &self.streaming
            && stream.session_id == session.id
        {
            session.usage.merged(stream.latest_usage)
        } else {
            session.usage
        }
    }

    fn current_context_usage(&self) -> Usage {
        let Some(session) = self.active_session() else {
            return Usage::default();
        };
        if let Some(stream) = &self.streaming
            && stream.session_id == session.id
            && stream.context_usage.prompt_tokens > 0
        {
            stream.context_usage
        } else {
            session.context_usage
        }
    }

    fn current_context_snapshot(&self) -> ContextSnapshot {
        let Some(session) = self.active_session() else {
            return ContextSnapshot::from_messages(0, &[]);
        };
        if let Some(stream) = &self.streaming
            && stream.session_id == session.id
            && let Some(snapshot) = stream.context_history.last()
        {
            return snapshot.clone();
        }
        let mut snapshot = session
            .context_history
            .last()
            .cloned()
            .unwrap_or_else(|| {
                ContextSnapshot::from_messages(session.context_history.len(), &session.messages)
            });
        snapshot.refresh_conversation_messages(&session.messages);
        snapshot.set_usage(self.current_context_usage());
        snapshot
    }

    fn current_context_history(&self) -> Vec<ContextSnapshot> {
        let Some(session) = self.active_session() else {
            return vec![ContextSnapshot::from_messages(0, &[])];
        };
        let mut history = session.context_history.clone();
        if let Some(stream) = &self.streaming
            && stream.session_id == session.id
        {
            history.extend(stream.context_history.clone());
        }
        let current = self.current_context_snapshot();
        if let Some(last) = history.last_mut() {
            *last = current;
        } else {
            history.push(current);
        }
        let excess = history.len().saturating_sub(MAX_CONTEXT_HISTORY);
        if excess > 0 {
            drop(history.drain(..excess));
        }
        history
    }

    fn current_context_raw(
        &self,
        snapshot: &ContextSnapshot,
        history: &[ContextSnapshot],
    ) -> serde_json::Value {
        let session = self.active_session();
        let context_length = self.current_model().and_then(|model| {
            model.loaded_context_length.or(model.context_window)
        });
        serde_json::json!({
            "session_id": session.map(|session| session.id),
            "provider": session.map(|session| session.provider),
            "model": session.map(|session| session.model.clone()),
            "context_length": context_length,
            "total_tokens": snapshot.total_tokens(),
            "total_estimated": snapshot.total_estimated(),
            "current": snapshot,
            "history": history,
            "notes": [
                "Kategorie- und Nachrichtentoken sind lokale Schaetzwerte aus sichtbaren Request-Bestandteilen.",
                "Provider-Usage und Cache-Werte werden getrennt vom lokalen Total gespeichert.",
                "Diese Rohdaten enthalten keine Nachrichteninhalte oder Zugangsdaten."
            ]
        })
    }

    fn export_context_raw(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.current_context_snapshot();
        let history = self.current_context_history();
        let raw = self.current_context_raw(&snapshot, &history);
        let session_id = self
            .active_session_id
            .unwrap_or_else(Uuid::new_v4)
            .simple()
            .to_string();
        let export_id = Uuid::new_v4().simple().to_string();
        let directory = self.workspace.join("context");
        let path = directory.join(format!(
            "context-{}-{}.json",
            &session_id[..8],
            &export_id[..8]
        ));
        let result = (|| -> Result<(), String> {
            std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|error| error.to_string())?;
            serde_json::to_writer_pretty(&mut file, &raw).map_err(|error| error.to_string())?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.status = Some(format!("Kontext-Rohdaten exportiert: {}", path.display()));
                self.error = None;
            }
            Err(error) => self.error = Some(format!("Kontext-Export fehlgeschlagen: {error}")),
        }
        cx.notify();
    }

    fn current_model(&self) -> Option<ModelInfo> {
        let session = self.active_session()?;
        self.models
            .iter()
            .find(|model| model.id == session.model)
            .cloned()
    }
}

fn collect_chart_requests(session: &Session) -> Vec<(ChartKey, ChartKind, String)> {
    let mut requests = Vec::new();
    for (message_index, message) in session.messages.iter().enumerate() {
        if message.role != Role::Assistant {
            continue;
        }
        for block in parse_markdown(&message.content) {
            let MarkdownBlock::Code(code) = block else {
                continue;
            };
            if !code.closed {
                continue;
            }
            if let Some(kind) = code.chart_kind {
                requests.push((
                    ChartKey {
                        session_id: session.id,
                        message_index,
                        block_index: code.index,
                    },
                    kind,
                    code.code,
                ));
            }
        }
    }
    requests
}
