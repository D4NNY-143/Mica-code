//! Mica-code backend services.

#[cfg(feature = "charts")]
pub mod charts;
pub mod approval;
pub mod ask_user;
#[cfg(feature = "native-tools")]
pub mod code;
pub mod composite;
#[cfg(feature = "native-tools")]
pub mod computer;
pub mod engine;
pub mod mcp;
pub mod plan;
#[cfg(feature = "native-tools")]
pub mod native;
#[cfg(feature = "native-tools")]
pub mod python;
pub mod providers;
pub mod runtime;
pub mod schedule;
#[cfg(feature = "native-tools")]
pub mod session_tools;
pub mod session_query;
pub mod skill;

#[cfg(feature = "charts")]
pub use charts::{ChartRenderer, RenderedChart};
pub use approval::{
    ApprovalBroker, ApprovalKind, ApprovalRequest, ApprovalResponse, QuestionAnswer,
    QuestionOption, UserQuestion, APPROVAL_TIMEOUT,
};
pub use ask_user::AskUserQuestionTools;
#[cfg(feature = "native-tools")]
pub use code::{
    CodeTools, DEFAULT_TIMEOUT_MS, DENO_VERSION, MAX_TIMEOUT_MS, discover_deno, discover_tools_dir,
};
pub use composite::CompositeTools;
#[cfg(feature = "native-tools")]
pub use computer::ComputerTools;
#[cfg(feature = "native-tools")]
pub use python::{PYODIDE_VERSION, PythonTools};
pub use engine::{ChatEngine, EngineError, EngineEvent, EngineStream, ToolError, ToolExecutor};
pub use mcp::McpRegistry;
pub use plan::{PlanModeState, PlanModeTools};
#[cfg(feature = "native-tools")]
pub use native::NativeTools;
pub use providers::{ModelProvider, ProviderError, ProviderStream, provider_from_settings};
pub use runtime::runtime;
pub use schedule::ScheduleTools;
#[cfg(feature = "native-tools")]
pub use session_tools::{SessionTools, TurnAuthority, TurnToolState};
pub use session_query::SessionQueryTools;
pub use skill::SkillTools;
