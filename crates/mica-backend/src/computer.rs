use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use mica_domain::chat::{MessageAttachment, ToolCall, ToolDefinition, ToolOutput};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::approval::{ApprovalBroker, ApprovalKind};
use crate::engine::{ToolError, ToolExecutor};
use crate::native::NativeTools;

#[cfg(windows)]
mod windows;

const COMPUTER_TOOLS: &[&str] = &[
    "computer_screenshot",
    "computer_windows",
    "computer_click",
    "computer_type",
    "computer_key",
    "computer_scroll",
];
const MAX_TARGET_BYTES: usize = 512;
const MAX_TEXT_BYTES: usize = 4_096;
const MAX_SCREENSHOT_BYTES: usize = 6 * 1024 * 1024;
const MAX_ATTACHMENT_ENCODED_BYTES: usize = 8 * 1024 * 1024;
const KEY_NAMES: &[&str] = &[
    "enter",
    "escape",
    "tab",
    "backspace",
    "delete",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pageup",
    "pagedown",
    "ctrl+c",
    "ctrl+v",
    "ctrl+x",
    "ctrl+z",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopTarget {
    /// Exact visible window title. None means the virtual screen for pointer
    /// actions and the currently focused window for keyboard actions.
    pub window: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NormalizedPoint {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopWindow {
    pub id: usize,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone)]
pub struct DesktopScreenshot {
    pub width: u32,
    pub height: u32,
    /// Encoded PNG bytes.
    pub png: Vec<u8>,
}

/// Synchronous native desktop operations. ComputerTools invokes them on a
/// blocking worker only after the per-turn approval has succeeded.
pub trait DesktopBackend: Send + Sync + 'static {
    fn screenshot(&self, target: &DesktopTarget) -> Result<DesktopScreenshot, ToolError>;
    fn windows(&self) -> Result<Vec<DesktopWindow>, ToolError>;
    fn click(
        &self,
        target: &DesktopTarget,
        point: NormalizedPoint,
        button: MouseButton,
    ) -> Result<(), ToolError>;
    fn type_text(&self, target: &DesktopTarget, text: &str) -> Result<(), ToolError>;
    fn key(&self, target: &DesktopTarget, key: &str) -> Result<(), ToolError>;
    fn scroll(
        &self,
        target: &DesktopTarget,
        point: NormalizedPoint,
        delta_x: i32,
        delta_y: i32,
    ) -> Result<(), ToolError>;
}

#[derive(Clone)]
pub struct ComputerTools {
    native: NativeTools,
    broker: Arc<ApprovalBroker>,
    session_id: Uuid,
    generation: Uuid,
    backend: Arc<dyn DesktopBackend>,
}

impl ComputerTools {
    pub fn new(
        native: NativeTools,
        broker: Arc<ApprovalBroker>,
        session_id: Uuid,
        generation: Uuid,
    ) -> Self {
        Self::with_backend(
            native,
            broker,
            session_id,
            generation,
            native_backend(),
        )
    }

    pub fn with_backend(
        native: NativeTools,
        broker: Arc<ApprovalBroker>,
        session_id: Uuid,
        generation: Uuid,
        backend: Arc<dyn DesktopBackend>,
    ) -> Self {
        Self {
            native,
            broker,
            session_id,
            generation,
            backend,
        }
    }

    async fn approve(
        &self,
        kind: ApprovalKind,
        title: &str,
        detail: String,
    ) -> Result<(), ToolError> {
        self.broker
            .request(
                self.session_id,
                self.generation,
                kind,
                title.to_string(),
                detail,
            )
            .await
    }

    async fn screenshot(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let arguments = object_arguments(call)?;
        let target = target(&arguments)?;
        let output = arguments
            .get("output")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("computer-screenshot-{}.png", Uuid::new_v4()));
        if !is_png(&output) {
            return Err(ToolError::new("computer_screenshot output must use .png"));
        }
        let overwrite = arguments
            .get("overwrite")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let destination = self.native.resolve_output(&output)?;
        if destination.exists() && !overwrite {
            return Err(ToolError::new(format!(
                "screenshot output '{}' already exists; set overwrite=true to replace it",
                destination.display()
            )));
        }
        self.approve(
            ApprovalKind::Screenshot,
            "Screenshot freigeben",
            format!(
                "Mica-code möchte {} aufnehmen. Das Bild wird im Mica-Workspace gespeichert.\nZiel: {}",
                if target.window.is_some() { "ein Fenster" } else { "den virtuellen Bildschirm" },
                target_description(&target, false)
            ),
        )
        .await?;
        let backend = self.backend.clone();
        let backend_target = target.clone();
        let captured = tokio::task::spawn_blocking(move || backend.screenshot(&backend_target))
            .await
            .map_err(|error| ToolError::new(format!("screenshot worker failed: {error}")))??;
        if !captured.png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(ToolError::new("desktop backend returned invalid PNG bytes"));
        }
        if captured.png.len() > MAX_SCREENSHOT_BYTES {
            return Err(ToolError::new(format!(
                "screenshot exceeds the {MAX_SCREENSHOT_BYTES} byte limit"
            )));
        }
        let encoded = BASE64.encode(&captured.png);
        if encoded.len() > MAX_ATTACHMENT_ENCODED_BYTES {
            return Err(ToolError::new("screenshot exceeds the attachment limit"));
        }
        let written = self.native.write_bytes(&output, &captured.png)?;
        Ok(ToolOutput::text(format!(
            "Screenshot saved to {} ({}x{}, {} bytes)",
            written.display(),
            captured.width,
            captured.height,
            captured.png.len()
        ))
        .with_attachment(MessageAttachment::new(
            "image/png",
            encoded,
            written
                .file_name()
                .map(|name| name.to_string_lossy().into_owned()),
        )))
    }

    async fn windows(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let _ = object_arguments(call)?;
        self.approve(
            ApprovalKind::WindowList,
            "Fensterliste freigeben",
            "Mica-code möchte die Titel und Positionen sichtbarer Fenster lesen. Es werden keine Eingaben gesendet.".into(),
        )
        .await?;
        let backend = self.backend.clone();
        let windows = tokio::task::spawn_blocking(move || backend.windows())
            .await
            .map_err(|error| ToolError::new(format!("window-list worker failed: {error}")))??;
        if windows.len() > 256 {
            return Err(ToolError::new("desktop returned too many windows"));
        }
        let value = Value::Array(
            windows
                .iter()
                .map(|window| {
                    json!({
                        "id": window.id,
                        "title": window.title,
                        "x": window.x,
                        "y": window.y,
                        "width": window.width,
                        "height": window.height,
                    })
                })
                .collect(),
        );
        Ok(ToolOutput::text(limit_text(value.to_string())))
    }

    async fn click(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let arguments = object_arguments(call)?;
        let target = target(&arguments)?;
        let point = point(&arguments)?;
        let button = match arguments
            .get("button")
            .and_then(Value::as_str)
            .unwrap_or("left")
        {
            "left" => MouseButton::Left,
            "right" => MouseButton::Right,
            "middle" => MouseButton::Middle,
            _ => return Err(ToolError::new("button must be left, right or middle")),
        };
        self.approve(
            ApprovalKind::Mouse,
            "Mausaktion freigeben",
            format!(
                "Mica-code möchte einen {:?}-Klick bei normalisierten Koordinaten {},{} ausführen.\nZiel: {}",
                button,
                point.x,
                point.y,
                target_description(&target, false)
            ),
        )
        .await?;
        let backend = self.backend.clone();
        let backend_target = target.clone();
        tokio::task::spawn_blocking(move || backend.click(&backend_target, point, button))
            .await
            .map_err(|error| ToolError::new(format!("mouse worker failed: {error}")))??;
        Ok(ToolOutput::text(format!(
            "Approved {:?} click executed at normalized {},{}.",
            button, point.x, point.y
        )))
    }

    async fn type_text(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let arguments = object_arguments(call)?;
        let target = target(&arguments)?;
        let text = arguments
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::new("missing string argument 'text'"))?;
        if text.is_empty()
            || text.len() > MAX_TEXT_BYTES
            || text.chars().any(|character| {
                character.is_control() && !matches!(character, '\n' | '\r' | '\t')
            })
        {
            return Err(ToolError::new(format!(
                "text must contain 1 to {MAX_TEXT_BYTES} bytes and only newline/tab controls"
            )));
        }
        let text = text.to_string();
        self.approve(
            ApprovalKind::Keyboard,
            "Tastatureingabe freigeben",
            format!(
                "Mica-code möchte {} Zeichen in das Ziel eingeben.\nZiel: {}\nText:\n{}",
                text.chars().count(),
                target_description(&target, true),
                text
            ),
        )
        .await?;
        let backend = self.backend.clone();
        let backend_target = target.clone();
        let backend_text = text.clone();
        tokio::task::spawn_blocking(move || backend.type_text(&backend_target, &backend_text))
            .await
            .map_err(|error| ToolError::new(format!("keyboard worker failed: {error}")))??;
        Ok(ToolOutput::text(format!(
            "Approved text input executed ({} characters).",
            text.chars().count()
        )))
    }

    async fn key(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let arguments = object_arguments(call)?;
        let target = target(&arguments)?;
        let key = arguments
            .get("key")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::new("missing string argument 'key'"))?;
        if !KEY_NAMES.contains(&key) {
            return Err(ToolError::new(format!(
                "unsupported key '{key}'; use one of {}",
                KEY_NAMES.join(", ")
            )));
        }
        let key = key.to_string();
        self.approve(
            ApprovalKind::Keyboard,
            "Tastenkürzel freigeben",
            format!(
                "Mica-code möchte die Taste '{}' ausführen.\nZiel: {}",
                key,
                target_description(&target, true)
            ),
        )
        .await?;
        let backend = self.backend.clone();
        let backend_target = target.clone();
        let backend_key = key.clone();
        tokio::task::spawn_blocking(move || backend.key(&backend_target, &backend_key))
            .await
            .map_err(|error| ToolError::new(format!("keyboard worker failed: {error}")))??;
        Ok(ToolOutput::text(format!("Approved key '{key}' executed.")))
    }

    async fn scroll(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let arguments = object_arguments(call)?;
        let target = target(&arguments)?;
        let point = point(&arguments)?;
        let delta_x = scroll_delta(&arguments, "delta_x")?;
        let delta_y = scroll_delta(&arguments, "delta_y")?;
        if delta_x == 0 && delta_y == 0 {
            return Err(ToolError::new("at least one scroll delta must be non-zero"));
        }
        self.approve(
            ApprovalKind::Scroll,
            "Scrollaktion freigeben",
            format!(
                "Mica-code möchte bei normalisierten Koordinaten {},{} um {},{} scrollen.\nZiel: {}",
                point.x,
                point.y,
                delta_x,
                delta_y,
                target_description(&target, false)
            ),
        )
        .await?;
        let backend = self.backend.clone();
        let backend_target = target.clone();
        tokio::task::spawn_blocking(move || {
            backend.scroll(&backend_target, point, delta_x, delta_y)
        })
        .await
        .map_err(|error| ToolError::new(format!("scroll worker failed: {error}")))??;
        Ok(ToolOutput::text(format!(
            "Approved scroll executed at normalized {},{} with delta {},{}.",
            point.x, point.y, delta_x, delta_y
        )))
    }
}

#[async_trait]
impl ToolExecutor for ComputerTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(definitions())
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        match call.name.as_str() {
            "computer_screenshot" => self.screenshot(call).await,
            "computer_windows" => self.windows(call).await,
            "computer_click" => self.click(call).await,
            "computer_type" => self.type_text(call).await,
            "computer_key" => self.key(call).await,
            "computer_scroll" => self.scroll(call).await,
            _ => Err(ToolError::new(format!(
                "unknown computer tool '{}'",
                call.name
            ))),
        }
    }

    fn owns_tool(&self, name: &str) -> bool {
        COMPUTER_TOOLS.contains(&name)
    }
}

fn definitions() -> Vec<ToolDefinition> {
    let target = || {
        json!({
            "window": {"type": "string", "maxLength": MAX_TARGET_BYTES, "description": "Exact visible window title; omit for the virtual screen (pointer/screenshot) or focused window (keyboard)."}
        })
    };
    let point = || {
        json!({
            "x": {"type": "integer", "minimum": 0, "maximum": 999},
            "y": {"type": "integer", "minimum": 0, "maximum": 999}
        })
    };
    vec![
        ToolDefinition {
            name: "computer_screenshot".into(),
            description: "Capture the virtual screen or an exact visible window as PNG. Requires explicit per-action user approval.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "window": target()["window"],
                    "output": {"type": "string", "description": "Optional workspace PNG path; a unique name is generated by default."},
                    "overwrite": {"type": "boolean", "default": false}
                },
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "computer_windows".into(),
            description: "List visible window titles and bounds after explicit user approval. Read-only.".into(),
            parameters: json!({"type": "object", "additionalProperties": false}),
        },
        ToolDefinition {
            name: "computer_click".into(),
            description: "Click at normalized integer coordinates 0-999 after explicit user approval.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "window": target()["window"],
                    "x": point()["x"],
                    "y": point()["y"],
                    "button": {"type": "string", "enum": ["left", "right", "middle"], "default": "left"}
                },
                "required": ["x", "y"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "computer_type".into(),
            description: "Type bounded text into the focused or exact named window after explicit user approval.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "window": target()["window"],
                    "text": {"type": "string", "minLength": 1, "maxLength": MAX_TEXT_BYTES}
                },
                "required": ["text"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "computer_key".into(),
            description: "Send an allowlisted key or shortcut after explicit user approval.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "window": target()["window"],
                    "key": {"type": "string", "enum": KEY_NAMES}
                },
                "required": ["key"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "computer_scroll".into(),
            description: "Scroll at normalized integer coordinates 0-999 with wheel deltas -120..120 after explicit user approval.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "window": target()["window"],
                    "x": point()["x"],
                    "y": point()["y"],
                    "delta_x": {"type": "integer", "minimum": -120, "maximum": 120, "default": 0},
                    "delta_y": {"type": "integer", "minimum": -120, "maximum": 120, "default": 0}
                },
                "required": ["x", "y"],
                "additionalProperties": false
            }),
        },
    ]
}

fn object_arguments(call: &ToolCall) -> Result<serde_json::Map<String, Value>, ToolError> {
    let value: Value = serde_json::from_str(&call.arguments)
        .map_err(|error| ToolError::new(format!("computer arguments are not valid JSON: {error}")))?;
    value
        .as_object()
        .cloned()
        .ok_or_else(|| ToolError::new("computer arguments must be a JSON object"))
}

fn target(arguments: &serde_json::Map<String, Value>) -> Result<DesktopTarget, ToolError> {
    match arguments.get("window") {
        None | Some(Value::Null) => Ok(DesktopTarget::default()),
        Some(Value::String(window))
            if !window.trim().is_empty()
                && window.len() <= MAX_TARGET_BYTES
                && !window.chars().any(|character| character.is_control()) =>
        {
            Ok(DesktopTarget {
                window: Some(window.clone()),
            })
        }
        Some(_) => Err(ToolError::new(format!(
            "window must be a non-empty exact title of at most {MAX_TARGET_BYTES} bytes without controls"
        ))),
    }
}

fn target_description(target: &DesktopTarget, keyboard: bool) -> String {
    target.window.clone().unwrap_or_else(|| {
        if keyboard {
            "aktuelles Fenster".into()
        } else {
            "virtueller Bildschirm".into()
        }
    })
}

fn point(arguments: &serde_json::Map<String, Value>) -> Result<NormalizedPoint, ToolError> {
    Ok(NormalizedPoint {
        x: normalized_coordinate(arguments, "x")?,
        y: normalized_coordinate(arguments, "y")?,
    })
}

fn normalized_coordinate(
    arguments: &serde_json::Map<String, Value>,
    name: &str,
) -> Result<u16, ToolError> {
    let value = arguments
        .get(name)
        .and_then(Value::as_u64)
        .ok_or_else(|| ToolError::new(format!("'{name}' must be an integer from 0 to 999")))?;
    if value > 999 {
        return Err(ToolError::new(format!(
            "'{name}' must be an integer from 0 to 999"
        )));
    }
    Ok(value as u16)
}

fn scroll_delta(
    arguments: &serde_json::Map<String, Value>,
    name: &str,
) -> Result<i32, ToolError> {
    match arguments.get(name) {
        None | Some(Value::Null) => Ok(0),
        Some(value) => {
            let value = value
                .as_i64()
                .ok_or_else(|| ToolError::new(format!("'{name}' must be an integer from -120 to 120")))?;
            if !(-120..=120).contains(&value) {
                return Err(ToolError::new(format!(
                    "'{name}' must be an integer from -120 to 120"
                )));
            }
            Ok(value as i32)
        }
    }
}

fn is_png(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
}

fn limit_text(text: String) -> String {
    const MAXIMUM: usize = 100_000;
    if text.len() <= MAXIMUM {
        return text;
    }
    let mut end = MAXIMUM;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n[tool output truncated]", &text[..end])
}

#[cfg(not(windows))]
fn native_backend() -> Arc<dyn DesktopBackend> {
    Arc::new(UnavailableDesktop)
}

#[cfg(windows)]
fn native_backend() -> Arc<dyn DesktopBackend> {
    Arc::new(windows::WindowsDesktop)
}

#[cfg(not(windows))]
struct UnavailableDesktop;

#[cfg(not(windows))]
impl DesktopBackend for UnavailableDesktop {
    fn screenshot(&self, _target: &DesktopTarget) -> Result<DesktopScreenshot, ToolError> {
        Err(ToolError::new("native computer-use is currently supported on Windows only"))
    }

    fn windows(&self) -> Result<Vec<DesktopWindow>, ToolError> {
        Err(ToolError::new("native computer-use is currently supported on Windows only"))
    }

    fn click(
        &self,
        _target: &DesktopTarget,
        _point: NormalizedPoint,
        _button: MouseButton,
    ) -> Result<(), ToolError> {
        Err(ToolError::new("native computer-use is currently supported on Windows only"))
    }

    fn type_text(&self, _target: &DesktopTarget, _text: &str) -> Result<(), ToolError> {
        Err(ToolError::new("native computer-use is currently supported on Windows only"))
    }

    fn key(&self, _target: &DesktopTarget, _key: &str) -> Result<(), ToolError> {
        Err(ToolError::new("native computer-use is currently supported on Windows only"))
    }

    fn scroll(
        &self,
        _target: &DesktopTarget,
        _point: NormalizedPoint,
        _delta_x: i32,
        _delta_y: i32,
    ) -> Result<(), ToolError> {
        Err(ToolError::new("native computer-use is currently supported on Windows only"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::approval::ApprovalRequest;

    #[derive(Default)]
    struct MockDesktop {
        calls: Mutex<Vec<String>>,
    }

    impl MockDesktop {
        fn record(&self, name: &str) {
            self.calls.lock().unwrap().push(name.into());
        }
    }

    impl DesktopBackend for MockDesktop {
        fn screenshot(&self, _target: &DesktopTarget) -> Result<DesktopScreenshot, ToolError> {
            self.record("screenshot");
            Ok(DesktopScreenshot {
                width: 1,
                height: 1,
                png: BASE64.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap(),
            })
        }

        fn windows(&self) -> Result<Vec<DesktopWindow>, ToolError> {
            self.record("windows");
            Ok(vec![DesktopWindow {
                id: 1,
                title: "Mica-code".into(),
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            }])
        }

        fn click(
            &self,
            _target: &DesktopTarget,
            _point: NormalizedPoint,
            _button: MouseButton,
        ) -> Result<(), ToolError> {
            self.record("click");
            Ok(())
        }

        fn type_text(&self, _target: &DesktopTarget, _text: &str) -> Result<(), ToolError> {
            self.record("type");
            Ok(())
        }

        fn key(&self, _target: &DesktopTarget, _key: &str) -> Result<(), ToolError> {
            self.record("key");
            Ok(())
        }

        fn scroll(
            &self,
            _target: &DesktopTarget,
            _point: NormalizedPoint,
            _delta_x: i32,
            _delta_y: i32,
        ) -> Result<(), ToolError> {
            self.record("scroll");
            Ok(())
        }
    }

    fn fixture() -> (tempfile::TempDir, Arc<ApprovalBroker>, Arc<MockDesktop>, ComputerTools) {
        let directory = tempfile::tempdir().unwrap();
        let native = NativeTools::new(directory.path().to_path_buf()).unwrap();
        let broker = Arc::new(ApprovalBroker::new());
        let backend = Arc::new(MockDesktop::default());
        let tools = ComputerTools::with_backend(
            native,
            broker.clone(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            backend.clone(),
        );
        (directory, broker, backend, tools)
    }

    fn call(name: &str, arguments: Value) -> ToolCall {
        ToolCall {
            id: format!("test-{name}"),
            name: name.into(),
            arguments: arguments.to_string(),
        }
    }

    async fn next_request(broker: &ApprovalBroker) -> ApprovalRequest {
        for _ in 0..100 {
            if let Some(request) = broker.try_recv() {
                return request;
            }
            tokio::task::yield_now().await;
        }
        panic!("approval request was not delivered");
    }

    #[tokio::test]
    async fn allow_is_required_before_the_backend_and_screenshot_is_attached() {
        let (_directory, broker, backend, tools) = fixture();
        let waiter = {
            let tools = tools.clone();
            tokio::spawn(async move {
                tools
                    .call_tool(&call("computer_screenshot", json!({"output": "screen.png"})))
                    .await
            })
        };
        let request = next_request(&broker).await;
        assert_eq!(backend.calls.lock().unwrap().len(), 0);
        assert!(request.respond(true));
        let output = waiter.await.unwrap().unwrap();
        assert_eq!(output.attachments.len(), 1);
        assert_eq!(backend.calls.lock().unwrap().as_slice(), ["screenshot"]);
        assert!(tools.native.resolve_existing("screen.png").is_ok());
    }

    #[tokio::test]
    async fn deny_drop_and_abort_never_reach_the_backend() {
        let (_directory, broker, backend, tools) = fixture();
        let waiter = {
            let tools = tools.clone();
            tokio::spawn(async move {
                tools
                    .call_tool(&call("computer_click", json!({"x": 1, "y": 2})))
                    .await
            })
        };
        let request = next_request(&broker).await;
        assert!(request.respond(false));
        assert!(waiter.await.unwrap().unwrap_err().to_string().contains("denied"));
        assert!(backend.calls.lock().unwrap().is_empty());

        let waiter = {
            let tools = tools.clone();
            tokio::spawn(async move {
                tools
                    .call_tool(&call("computer_key", json!({"key": "enter"})))
                    .await
            })
        };
        let request = next_request(&broker).await;
        drop(request);
        assert!(waiter.await.unwrap().unwrap_err().to_string().contains("dropped"));
        assert!(backend.calls.lock().unwrap().is_empty());

        let waiter = {
            let tools = tools.clone();
            tokio::spawn(async move {
                tools
                    .call_tool(&call("computer_scroll", json!({"x": 1, "y": 2, "delta_y": 120})))
                    .await
            })
        };
        let request = next_request(&broker).await;
        broker.close();
        assert!(!request.respond(true));
        assert!(waiter.await.unwrap().is_err());
        assert!(backend.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn invalid_coordinates_are_rejected_before_approval() {
        let (_directory, broker, backend, tools) = fixture();
        for value in [json!(1000), json!(-1), json!(0.5)] {
            let error = tools
                .call_tool(&call("computer_click", json!({"x": value, "y": 0})))
                .await
                .unwrap_err();
            assert!(error.to_string().contains("0 to 999"));
        }
        assert!(broker.try_recv().is_none());
        assert!(backend.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn every_desktop_operation_has_a_catalog_entry() {
        let (_directory, _broker, _backend, tools) = fixture();
        let definitions = tools.list_tools().await.unwrap();
        for name in COMPUTER_TOOLS {
            assert!(definitions.iter().any(|definition| definition.name == *name));
            assert!(tools.owns_tool(name));
        }
    }
}
