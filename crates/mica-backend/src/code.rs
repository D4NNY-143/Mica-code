use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use mica_domain::chat::{
    McpServerInstructions, MessageAttachment, ToolCall, ToolCatalog, ToolDefinition, ToolOutput,
};
use serde_json::{Value, json};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader,
};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::RwLock;
use tempfile::TempDir;

use crate::engine::{ToolError, ToolExecutor};

pub const DENO_VERSION: &str = "2.9.0";
pub const DEFAULT_TIMEOUT_MS: u64 = 120_000;
pub const MAX_TIMEOUT_MS: u64 = 600_000;
pub(crate) const MAX_CODE_BYTES: usize = 100_000;
pub(crate) const MAX_DESCRIPTION_BYTES: usize = 500;
pub(crate) const MAX_MESSAGE_BYTES: usize = 12 * 1024 * 1024;
const MAX_OUTPUT_BYTES: usize = 100_000;
const MAX_SUBCALLS: usize = 1024;
const MAX_SUBCALLS_PER_MINUTE: u64 = 120;
const MAX_PARALLEL_SUBCALLS: usize = 1;
const MAX_ATTACHMENTS: usize = 4;
const MAX_ATTACHMENT_ENCODED_BYTES: usize = 8 * 1024 * 1024;
const TRUNCATED_MARKER: &str = "\n[code runtime output truncated]";
const RUNNER_SOURCE: &str = include_str!("code_runner.ts");

#[derive(Clone)]
pub struct CodeTools {
    inner: Arc<dyn ToolExecutor>,
    deno_path: PathBuf,
    workspace: PathBuf,
    catalog: Arc<RwLock<Option<Arc<ToolCatalog>>>>,
}

pub fn discover_deno(tools_dir: &Path) -> Option<PathBuf> {
    let executable = if cfg!(windows) { "deno.exe" } else { "deno" };
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let versioned = tools_dir.join(format!("deno-{DENO_VERSION}"));
    let candidates = [
        versioned.join(platform).join(executable),
        // Compatibility with the previous AppData layout. Unversioned
        // tools/deno executables are deliberately never accepted.
        versioned.join(executable),
    ];
    candidates.into_iter().find(|candidate| candidate.is_file())
}

fn executable_tools_candidates(executable: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let Some(executable_dir) = executable.parent() else {
        return candidates;
    };
    // Staged layout: dist/<platform>/mica-code beside dist/<platform>/tools.
    candidates.push(executable_dir.join("tools"));

    // Cargo layout: <root>/target/<triple>/<profile>/mica-code. Do not walk
    // arbitrary ancestors, where an unrelated tools/deno could be planted.
    if executable_dir
        .file_name()
        .is_some_and(|name| name == "release" || name == "debug")
    {
        if let Some(target_dir) = executable_dir.parent().and_then(Path::parent) {
            if target_dir.file_name().is_some_and(|name| name == "target") {
                if let Some(bundle_root) = target_dir.parent() {
                    candidates.push(bundle_root.join("tools"));
                }
            }
        }
    }
    candidates
}

fn discover_tools_dir_with(
    tools_dir: &Path,
    override_dir: Option<&Path>,
    executable: Option<&Path>,
) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(override_dir) = override_dir.filter(|path| path.is_absolute()) {
        candidates.push(override_dir.to_path_buf());
    }
    if let Some(executable) = executable {
        candidates.extend(executable_tools_candidates(executable));
    }
    candidates.push(tools_dir.to_path_buf());
    candidates
        .into_iter()
        .find(|candidate| discover_deno(candidate).is_some())
}

/// Finds version-pinned runtimes in explicit, staged or known Cargo layouts
/// before falling back to AppData. PATH and unversioned executables are unused.
/// `MICA_TOOLS_DIR` is accepted only as an absolute explicit override.
pub fn discover_tools_dir(tools_dir: &Path) -> Option<PathBuf> {
    let override_dir = std::env::var_os("MICA_TOOLS_DIR").map(PathBuf::from);
    let executable = std::env::current_exe().ok();
    discover_tools_dir_with(tools_dir, override_dir.as_deref(), executable.as_deref())
}

fn subcall_limit(timeout_ms: u64) -> usize {
    let scaled = (MAX_SUBCALLS_PER_MINUTE as u128 * timeout_ms as u128).div_ceil(60_000);
    scaled.clamp(1, MAX_SUBCALLS as u128) as usize
}

impl CodeTools {
    pub fn new(
        inner: Arc<dyn ToolExecutor>,
        deno_path: PathBuf,
        workspace: PathBuf,
    ) -> Result<Self, ToolError> {
        if !deno_path.is_file() {
            return Err(ToolError::new(format!(
                "Deno executable does not exist: {}",
                deno_path.display()
            )));
        }
        std::fs::create_dir_all(&workspace).map_err(|error| {
            ToolError::new(format!("could not create code workspace: {error}"))
        })?;
        let workspace = std::fs::canonicalize(&workspace).map_err(|error| {
            ToolError::new(format!("could not resolve code workspace: {error}"))
        })?;
        let deno_path = std::fs::canonicalize(&deno_path).map_err(|error| {
            ToolError::new(format!("could not resolve Deno executable: {error}"))
        })?;
        Ok(Self {
            inner,
            deno_path,
            workspace,
            catalog: Arc::new(RwLock::new(None)),
        })
    }

    /// Discovers only versioned Mica runtimes; PATH and unversioned executables are not used.
    pub fn discover(
        inner: Arc<dyn ToolExecutor>,
        tools_dir: &Path,
        workspace: PathBuf,
    ) -> Result<Option<Self>, ToolError> {
        let Some(candidate) = discover_deno(tools_dir) else {
            return Ok(None);
        };
        Self::new(inner, candidate, workspace).map(Some)
    }

    async fn catalog(&self) -> Result<Arc<ToolCatalog>, ToolError> {
        if let Some(catalog) = self.catalog.read().await.clone() {
            return Ok(catalog);
        }
        let loaded = Arc::new(self.inner.list_tool_catalog().await?);
        let mut slot = self.catalog.write().await;
        if let Some(catalog) = slot.clone() {
            return Ok(catalog);
        }
        *slot = Some(loaded.clone());
        Ok(loaded)
    }

    async fn run_code(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let arguments = parse_object(&call.arguments)?;
        let code = required_text(&arguments, "code", MAX_CODE_BYTES)?;
        let _description = required_text(&arguments, "description", MAX_DESCRIPTION_BYTES)?;
        let timeout_ms = match arguments.get("timeoutMs") {
            None | Some(Value::Null) => DEFAULT_TIMEOUT_MS,
            Some(value) => {
                let value = value.as_u64().ok_or_else(|| {
                    ToolError::new("timeoutMs must be an integer between 1 and 600000")
                })?;
                if value == 0 || value > MAX_TIMEOUT_MS {
                    return Err(ToolError::new(
                        "timeoutMs must be between 1 and 600000 milliseconds",
                    ));
                }
                value
            }
        };
        let catalog = self.catalog().await?;
        self.execute(&call.id, code, timeout_ms, catalog).await
    }

    async fn execute(
        &self,
        call_id: &str,
        code: String,
        timeout_ms: u64,
        catalog: Arc<ToolCatalog>,
    ) -> Result<ToolOutput, ToolError> {
        let temporary = TempDir::new_in(&self.workspace).map_err(|error| {
            ToolError::new(format!("could not create code-run directory: {error}"))
        })?;
        let runner_path = temporary.path().join("runner.ts");
        tokio::fs::write(&runner_path, RUNNER_SOURCE)
            .await
            .map_err(|error| ToolError::new(format!("could not write code runner: {error}")))?;

        let mut command = Command::new(&self.deno_path);
        command
            .current_dir(&self.workspace)
            .arg("run")
            .arg("--no-prompt")
            .arg("--allow-read=.")
            .arg("--allow-write=.")
            .arg("--deny-net")
            .arg("--deny-env")
            .arg("--deny-sys")
            .arg("--deny-run")
            .arg("--deny-ffi")
            .arg(&runner_path)
            .env("NO_COLOR", "true")
            .env("DENO_DIR", temporary.path().join("deno-cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn().map_err(|error| {
            ToolError::new(format!("could not start Mica Deno runtime: {error}"))
        })?;
        let stderr = child.stderr.take().ok_or_else(|| {
            ToolError::new("could not capture Deno stderr")
        })?;
        let stderr_task = tokio::spawn(read_stderr(stderr));

        let drive = drive_child(
            &mut child,
            call_id,
            code,
            self.inner.clone(),
            catalog,
            subcall_limit(timeout_ms),
        );
        let result = match tokio::time::timeout(Duration::from_millis(timeout_ms), drive).await {
            Ok(result) => result,
            Err(_) => Err(ToolError::new(format!(
                "run_code timed out after {timeout_ms} ms; the program was terminated"
            ))),
        };
        if result.is_err() {
            let _ = child.start_kill();
        }
        let status = child.wait().await.map_err(|error| {
            ToolError::new(format!("could not wait for Deno runtime: {error}"))
        })?;
        let (stderr, stderr_truncated) = stderr_task
            .await
            .map_err(|error| ToolError::new(format!("Deno stderr reader failed: {error}")))??;
        let stderr = String::from_utf8_lossy(&stderr).into_owned();

        match result {
            Ok(output) if status.success() => Ok(output),
            Ok(_) => Err(ToolError::new(format!(
                "Deno runtime exited with {status}{}{}",
                if stderr.trim().is_empty() { "" } else { ": " },
                stderr.trim()
            ))),
            Err(error) => {
                let mut message = error.to_string();
                if !stderr.trim().is_empty() {
                    message.push_str("\nDeno stderr: ");
                    message.push_str(stderr.trim());
                }
                if stderr_truncated {
                    message.push_str("\n[Deno stderr truncated]");
                }
                Err(ToolError::new(message))
            }
        }
    }
}

#[async_trait]
impl ToolExecutor for CodeTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(self.list_tool_catalog().await?.tools)
    }

    async fn list_tool_catalog(&self) -> Result<ToolCatalog, ToolError> {
        let inner = self.catalog().await?;
        let mut instructions = inner.instructions.clone();
        instructions.insert(
            0,
            McpServerInstructions {
                server: "run_code".into(),
                instructions: render_sdk(&inner.tools),
            },
        );
        Ok(ToolCatalog {
            tools: vec![run_code_definition()],
            instructions,
        })
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        if call.name != "run_code" {
            return Err(ToolError::new(format!(
                "tool '{}' is not exposed by the code runtime; call the direct tool or use run_code",
                call.name
            )));
        }
        self.run_code(call).await
    }

    fn owns_tool(&self, name: &str) -> bool {
        name == "run_code"
    }
}

async fn drive_child(
    child: &mut Child,
    call_id: &str,
    code: String,
    inner: Arc<dyn ToolExecutor>,
    catalog: Arc<ToolCatalog>,
    subcall_limit: usize,
) -> Result<ToolOutput, ToolError> {
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| ToolError::new("could not open Deno stdin"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ToolError::new("could not open Deno stdout"))?;
    let mut stdout = BufReader::new(stdout);
    write_frame(
        &mut stdin,
        &json!({"type": "start", "code": code}),
    )
    .await?;

    let names = catalog
        .tools
        .iter()
        .map(|tool| tool.name.as_str())
        .collect::<HashSet<_>>();
    let mut output = OutputBuilder::default();
    let mut subcalls = 0usize;
    loop {
        let Some(frame) = read_frame(&mut stdout, MAX_MESSAGE_BYTES).await? else {
            return Err(ToolError::new(
                "Deno runtime closed stdout before completing run_code",
            ));
        };
        let message: Value = serde_json::from_slice(&frame)
            .map_err(|error| ToolError::new(format!("invalid runner protocol JSON: {error}")))?;
        match message.get("type").and_then(Value::as_str) {
            Some("call") => {
                subcalls += 1;
                if subcalls > subcall_limit {
                    return Err(ToolError::new(format!(
                        "run_code exceeded its timeout-scaled limit of {subcall_limit} tool call attempts"
                    )));
                }
                let id = message
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ToolError::new("runner call has no integer id"))?;
                let name = message
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ToolError::new("runner call has no tool name"))?;
                let arguments = message
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let dispatch_id = format!("{call_id}:ptc:{subcalls}");
                output.push_diagnostic(&format!(
                    "[ptc-dispatch-start] id={dispatch_id} name={name}"
                ));
                let response = if !names.contains(name) {
                    json!({
                        "type": "result",
                        "id": id,
                        "ok": false,
                        "error": {"message": format!("UNKNOWN_TOOL: {name}"), "toolName": name}
                    })
                } else if !arguments.is_object() {
                    json!({
                        "type": "result",
                        "id": id,
                        "ok": false,
                        "error": {"message": "tool arguments must be a JSON object", "toolName": name}
                    })
                } else {
                    let nested = ToolCall {
                        id: dispatch_id.clone(),
                        name: name.to_string(),
                        arguments: serde_json::to_string(&arguments).map_err(|error| {
                            ToolError::new(format!("could not encode nested arguments: {error}"))
                        })?,
                    };
                    match inner.call_tool(&nested).await {
                        Ok(nested_output) => json!({
                            "type": "result",
                            "id": id,
                            "ok": true,
                            "value": {
                                "content": nested_output.content,
                                "attachments": nested_output.attachments,
                                "programmaticContent": nested_output.programmatic_content,
                            }
                        }),
                        Err(error) => json!({
                            "type": "result",
                            "id": id,
                            "ok": false,
                            "error": {"message": error.to_string(), "toolName": name}
                        }),
                    }
                };
                let outcome = response
                    .get("ok")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                output.push_diagnostic(&format!(
                    "[ptc-dispatch] id={dispatch_id} name={name} ok={outcome}"
                ));
                write_frame(&mut stdin, &response).await?;
            }
            Some("inspect") => {
                output.push_inspected(message.get("value").unwrap_or(&Value::Null))?;
            }
            Some("stderr") => {
                let text = message
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("runner diagnostic");
                output.push_diagnostic(text);
            }
            Some("done") => return Ok(output.finish()),
            Some("error") => {
                let name = message
                    .get("error")
                    .and_then(|error| error.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("Error");
                let text = message
                    .get("error")
                    .and_then(|error| error.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("run_code program failed");
                output.push_diagnostic(&format!("{name}: {text}"));
                return Err(ToolError::new(output.finish().content));
            }
            _ => {
                return Err(ToolError::new(
                    "Deno runtime sent an unknown protocol message",
                ));
            }
        }
    }
}

pub(crate) async fn write_frame(stdin: &mut ChildStdin, value: &Value) -> Result<(), ToolError> {
    let mut bytes = serde_json::to_vec(value)
        .map_err(|error| ToolError::new(format!("could not encode runner message: {error}")))?;
    bytes.push(b'\n');
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(ToolError::new("runner protocol message is too large"));
    }
    stdin
        .write_all(&bytes)
        .await
        .map_err(|error| ToolError::new(format!("could not write runner message: {error}")))?;
    stdin
        .flush()
        .await
        .map_err(|error| ToolError::new(format!("could not flush runner message: {error}")))
}

pub(crate) async fn read_frame<R>(reader: &mut R, maximum: usize) -> Result<Option<Vec<u8>>, ToolError>
where
    R: AsyncBufRead + Unpin,
{
    let mut output = Vec::new();
    loop {
        let available = reader
            .fill_buf()
            .await
            .map_err(|error| ToolError::new(format!("could not read runner message: {error}")))?;
        if available.is_empty() {
            return if output.is_empty() {
                Ok(None)
            } else {
                Ok(Some(output))
            };
        }
        if let Some(newline) = available.iter().position(|byte| *byte == b'\n') {
            if output.len() + newline > maximum {
                return Err(ToolError::new("runner protocol frame exceeds its byte limit"));
            }
            output.extend_from_slice(&available[..newline]);
            reader.consume(newline + 1);
            return Ok(Some(output));
        }
        if output.len() + available.len() > maximum {
            return Err(ToolError::new("runner protocol frame exceeds its byte limit"));
        }
        let length = available.len();
        output.extend_from_slice(available);
        reader.consume(length);
    }
}

pub(crate) async fn read_stderr<R>(reader: R) -> Result<(Vec<u8>, bool), ToolError>
where
    R: AsyncRead + Unpin,
{
    let mut bytes = Vec::new();
    reader
        .take((MAX_OUTPUT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .await
        .map_err(|error| ToolError::new(format!("could not read Deno stderr: {error}")))?;
    let truncated = bytes.len() > MAX_OUTPUT_BYTES;
    bytes.truncate(MAX_OUTPUT_BYTES);
    Ok((bytes, truncated))
}

#[derive(Default)]
pub(crate) struct OutputBuilder {
    content: String,
    diagnostics: String,
    attachments: Vec<MessageAttachment>,
    text_bytes: usize,
    attachment_bytes: usize,
    truncated: bool,
}

impl OutputBuilder {
    pub(crate) fn push_inspected(&mut self, value: &Value) -> Result<(), ToolError> {
        if let Some(object) = value.as_object()
            && object.contains_key("attachments")
        {
            if let Some(content) = object.get("content").and_then(Value::as_str) {
                self.push_content(content);
            }
            let attachments = object
                .get("attachments")
                .and_then(Value::as_array)
                .ok_or_else(|| ToolError::new("inspected attachments must be an array"))?;
            for value in attachments {
                let attachment: MessageAttachment = serde_json::from_value(value.clone())
                    .map_err(|error| ToolError::new(format!("invalid inspected attachment: {error}")))?;
                if self.attachments.len() >= MAX_ATTACHMENTS
                    || self.attachment_bytes + attachment.data.len() > MAX_ATTACHMENT_ENCODED_BYTES
                    || !attachment.mime_type.starts_with("image/")
                {
                    self.truncated = true;
                    continue;
                }
                self.attachment_bytes += attachment.data.len();
                self.attachments.push(attachment);
            }
            return Ok(());
        }
        match value {
            Value::String(text) => self.push_content(text),
            _ => {
                let text = serde_json::to_string(value)
                    .map_err(|error| ToolError::new(format!("could not format inspected value: {error}")))?;
                self.push_content(&text);
            }
        }
        Ok(())
    }

    fn push_content(&mut self, text: &str) {
        self.push_text(text, false);
        if !text.is_empty() && !text.ends_with('\n') {
            self.push_text("\n", false);
        }
    }

    pub(crate) fn push_diagnostic(&mut self, text: &str) {
        self.push_text(text, true);
        if !text.is_empty() && !text.ends_with('\n') {
            self.push_text("\n", true);
        }
    }

    fn push_text(&mut self, text: &str, diagnostic: bool) {
        let budget = MAX_OUTPUT_BYTES.saturating_sub(TRUNCATED_MARKER.len());
        let remaining = budget.saturating_sub(self.text_bytes);
        if remaining == 0 {
            self.truncated |= !text.is_empty();
            return;
        }
        let mut end = text.len().min(remaining);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let slice = &text[..end];
        if diagnostic {
            self.diagnostics.push_str(slice);
        } else {
            self.content.push_str(slice);
        }
        self.text_bytes += slice.len();
        self.truncated |= end < text.len();
    }

    fn finish(self) -> ToolOutput {
        self.finish_with_empty("(run_code completed with no output)")
    }

    pub(crate) fn finish_with_empty(mut self, empty_message: &str) -> ToolOutput {
        if self.truncated {
            self.content.push_str(TRUNCATED_MARKER);
        }
        if !self.diagnostics.is_empty() {
            if !self.content.is_empty() && !self.content.ends_with('\n') {
                self.content.push('\n');
            }
            self.content.push_str("Diagnostics:\n");
            self.content.push_str(&self.diagnostics);
        }
        if self.content.trim().is_empty() {
            self.content = empty_message.into();
        }
        ToolOutput {
            content: self.content,
            attachments: self.attachments,
            programmatic_content: None,
            conclude_turn: false,
        }
    }
}

pub(crate) fn parse_object(source: &str) -> Result<serde_json::Map<String, Value>, ToolError> {
    let value: Value = serde_json::from_str(source)
        .map_err(|error| ToolError::new(format!("code runtime arguments are not valid JSON: {error}")))?;
    value
        .as_object()
        .cloned()
        .ok_or_else(|| ToolError::new("code runtime arguments must be a JSON object"))
}

pub(crate) fn required_text(
    arguments: &serde_json::Map<String, Value>,
    name: &str,
    maximum_bytes: usize,
) -> Result<String, ToolError> {
    let value = arguments
        .get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| ToolError::new(format!("missing string argument '{name}'")))?;
    if value.len() > maximum_bytes {
        return Err(ToolError::new(format!(
            "'{name}' exceeds the {maximum_bytes} byte limit"
        )));
    }
    Ok(value.to_string())
}

fn run_code_definition() -> ToolDefinition {
    ToolDefinition {
        name: "run_code".into(),
        description: "Execute an async TypeScript function body against Mica tools. Call tools as `await tools.name(args)` and show selected values with `inspect(...values)`. Network, environment, system information, subprocesses and FFI are denied; filesystem access is confined to the Mica workspace.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "code": {"type": "string", "minLength": 1, "maxLength": MAX_CODE_BYTES},
                "description": {"type": "string", "minLength": 1, "maxLength": MAX_DESCRIPTION_BYTES},
                "timeoutMs": {"type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT_MS, "default": DEFAULT_TIMEOUT_MS}
            },
            "required": ["code", "description"]
        }),
    }
}

fn render_sdk(tools: &[ToolDefinition]) -> String {
    let mut sdk = format!(
        "## Writing code for run_code\n\nDirect tools are available alongside `run_code`. The `code` argument of `run_code` is the body of an async TypeScript function. Call bindings as `await tools.name(args)` and show selected values with `inspect(...values)`. Nested calls are serialized with at most {MAX_PARALLEL_SUBCALLS} overlapping call. The attempt allowance is {MAX_SUBCALLS_PER_MINUTE} per minute of the resolved timeout, capped at {MAX_SUBCALLS}; failed attempts count. Dispatch start/result diagnostics contain IDs, names, and outcomes but no arguments. Each call uses a fresh Deno process and fresh top-level variables; retained state across calls is not available. A failed binding rejects with `ToolCallError`; catch it explicitly if the program should continue. Final return values are ignored unless inspected. Programs are never replayed automatically. Default timeout: {DEFAULT_TIMEOUT_MS} ms; maximum: {MAX_TIMEOUT_MS} ms. At most {MAX_OUTPUT_BYTES} output bytes are allowed. Network, environment, system information, subprocesses and FFI are denied. Filesystem access is limited to the Mica workspace.\n\n```typescript\ndeclare function inspect(...values: unknown[]): void;\n"
    );
    sdk.push_str("declare const tools: {\n");
    for tool in tools {
        let arguments = schema_to_ts(&tool.parameters, 0);
        sdk.push_str(&format!(
            "  {}: (args: {}) => Promise<any>; // {}\n",
            serde_json::to_string(&tool.name).unwrap_or_else(|_| "\"tool\"".into()),
            arguments,
            tool.description.replace('\n', " ")
        ));
    }
    sdk.push_str("}\n```\n");
    sdk
}

fn schema_to_ts(schema: &Value, depth: usize) -> String {
    if depth >= 8 {
        return "unknown".into();
    }
    if let Some(options) = schema.get("anyOf").or_else(|| schema.get("oneOf")).and_then(Value::as_array) {
        return options
            .iter()
            .map(|option| schema_to_ts(option, depth + 1))
            .collect::<Vec<_>>()
            .join(" | ");
    }
    if let Some(options) = schema.get("allOf").and_then(Value::as_array) {
        return options
            .iter()
            .map(|option| schema_to_ts(option, depth + 1))
            .collect::<Vec<_>>()
            .join(" & ");
    }
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        return values
            .iter()
            .map(|value| serde_json::to_string(value).unwrap_or_else(|_| "unknown".into()))
            .collect::<Vec<_>>()
            .join(" | ");
    }
    if let Some(value) = schema.get("const") {
        return serde_json::to_string(value).unwrap_or_else(|_| "unknown".into());
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("object") => {
            let properties = schema.get("properties").and_then(Value::as_object);
            let required = schema
                .get("required")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<HashSet<_>>()
                })
                .unwrap_or_default();
            if let Some(properties) = properties {
                let fields = properties
                    .iter()
                    .map(|(name, value)| {
                        let optional = if required.contains(name.as_str()) { "" } else { "?" };
                        format!(
                            "  {}{}: {};",
                            serde_json::to_string(name).unwrap_or_else(|_| "\"field\"".into()),
                            optional,
                            schema_to_ts(value, depth + 1)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                format!("{{\n{fields}\n}}")
            } else {
                "Record<string, unknown>".into()
            }
        }
        Some("array") => format!(
            "Array<{}>",
            schema
                .get("items")
                .map(|items| schema_to_ts(items, depth + 1))
                .unwrap_or_else(|| "unknown".into())
        ),
        Some("string") => "string".into(),
        Some("number") | Some("integer") => "number".into(),
        Some("boolean") => "boolean".into(),
        Some("null") => "null".into(),
        _ => "unknown".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct FakeTools {
        calls: Mutex<Vec<ToolCall>>,
    }

    #[async_trait]
    impl ToolExecutor for FakeTools {
        async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
            Ok(vec![ToolDefinition {
                name: "echo".into(),
                description: "Echo text".into(),
                parameters: json!({
                    "type": "object",
                    "properties": {"text": {"type": "string"}},
                    "required": ["text"]
                }),
            }])
        }

        async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
            self.calls.lock().unwrap().push(call.clone());
            let arguments: Value = serde_json::from_str(&call.arguments).unwrap();
            let text = arguments["text"].as_str().unwrap_or("");
            let output = ToolOutput::text(format!("echo:{text}"));
            if text == "image" {
                Ok(output.with_attachment(MessageAttachment::new(
                    "image/png",
                    "aGVsbG8=",
                    Some("pixel.png".into()),
                )))
            } else {
                Ok(output)
            }
        }

        fn owns_tool(&self, name: &str) -> bool {
            name == "echo"
        }
    }

    fn tools(workspace: PathBuf) -> (Arc<FakeTools>, CodeTools) {
        let fake = Arc::new(FakeTools::default());
        let code = CodeTools::new(
            fake.clone(),
            std::env::current_exe().unwrap(),
            workspace,
        )
        .unwrap();
        (fake, code)
    }

    fn workspace() -> TempDir {
        tempfile::tempdir().unwrap()
    }

    fn fake_deno(tools_dir: &Path) -> PathBuf {
        let executable = if cfg!(windows) { "deno.exe" } else { "deno" };
        let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        let path = tools_dir
            .join(format!("deno-{DENO_VERSION}"))
            .join(platform)
            .join(executable);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"").unwrap();
        path
    }

    #[test]
    fn deno_discovery_prefers_the_current_platform_directory() {
        let directory = workspace();
        let bundled = fake_deno(directory.path());
        let executable = if cfg!(windows) { "deno.exe" } else { "deno" };
        let legacy = directory
            .path()
            .join(format!("deno-{DENO_VERSION}"))
            .join(executable);
        std::fs::write(&legacy, b"").unwrap();
        assert_eq!(discover_deno(directory.path()), Some(bundled));
    }

    #[test]
    fn deno_discovery_rejects_an_unversioned_executable() {
        let directory = workspace();
        let executable = if cfg!(windows) { "deno.exe" } else { "deno" };
        std::fs::write(directory.path().join(executable), b"").unwrap();
        assert_eq!(discover_deno(directory.path()), None);
    }

    #[test]
    fn tools_discovery_honors_absolute_override_and_known_bundle_layouts() {
        let directory = workspace();
        let app_data = directory.path().join("app-data");
        fake_deno(&app_data);
        let override_dir = directory.path().join("override");
        fake_deno(&override_dir);
        assert_eq!(
            discover_tools_dir_with(&app_data, Some(&override_dir), None),
            Some(override_dir)
        );

        let unversioned_override = directory.path().join("unversioned-override");
        std::fs::create_dir_all(&unversioned_override).unwrap();
        let executable_name = if cfg!(windows) { "deno.exe" } else { "deno" };
        std::fs::write(unversioned_override.join(executable_name), b"").unwrap();
        assert_eq!(
            discover_tools_dir_with(&app_data, Some(&unversioned_override), None),
            Some(app_data.clone())
        );

        let bundle = directory.path().join("tools");
        fake_deno(&bundle);
        let executable = directory
            .path()
            .join("target")
            .join("test-triple")
            .join("release")
            .join("mica-code");
        assert_eq!(
            discover_tools_dir_with(&app_data, None, Some(&executable)),
            Some(bundle)
        );

        let staged = directory.path().join("dist").join("test-platform");
        let staged_tools = staged.join("tools");
        fake_deno(&staged_tools);
        let staged_executable = staged.join("mica-code");
        assert_eq!(
            discover_tools_dir_with(&app_data, None, Some(&staged_executable)),
            Some(staged_tools)
        );

        let arbitrary = directory.path().join("arbitrary");
        fake_deno(&arbitrary.join("tools"));
        let nested_executable = arbitrary.join("nested").join("mica-code");
        assert_eq!(
            discover_tools_dir_with(&app_data, None, Some(&nested_executable)),
            Some(app_data.clone())
        );

        let missing = directory.path().join("missing");
        assert_eq!(discover_tools_dir_with(&missing, None, None), None);
    }

    #[tokio::test]
    async fn catalog_exposes_only_run_code_and_a_generated_sdk() {
        let directory = workspace();
        let (_fake, code) = tools(directory.path().to_path_buf());
        let catalog = code.list_tool_catalog().await.unwrap();
        assert_eq!(catalog.tools.len(), 1);
        assert_eq!(catalog.tools[0].name, "run_code");
        let instructions = &catalog.instructions[0].instructions;
        assert!(instructions.contains("await tools.name(args)"));
        assert!(instructions.contains("\"echo\": (args:"));
        assert!(instructions.contains("\"text\": string"));
        assert!(instructions.contains("fresh Deno process"));
        assert!(instructions.contains("120 per minute"));
        assert!(!catalog.tools.iter().any(|tool| tool.name == "echo"));
    }

    #[test]
    fn schemas_cover_nested_objects_arrays_and_enums() {
        let schema = json!({
            "type": "object",
            "properties": {
                "mode": {"enum": ["fast", "safe"]},
                "items": {"type": "array", "items": {"type": "integer"}}
            },
            "required": ["mode"]
        });
        let rendered = schema_to_ts(&schema, 0);
        assert!(rendered.contains("\"fast\" | \"safe\""));
        assert!(rendered.contains("Array<number>"));
        assert!(rendered.contains("\"items\"?:"));
    }

    #[tokio::test]
    async fn protocol_frames_are_bounded() {
        let mut input = &b"12345\n"[..];
        let error = read_frame(&mut input, 4).await.unwrap_err();
        assert!(error.to_string().contains("byte limit"));
        let mut input = &b"{\"ok\":true}\n"[..];
        let frame = read_frame(&mut input, 100).await.unwrap().unwrap();
        assert_eq!(frame, b"{\"ok\":true}");
    }

    #[test]
    fn subcall_budget_scales_with_timeout_and_is_capped() {
        assert_eq!(subcall_limit(1), 1);
        assert_eq!(subcall_limit(1_000), 2);
        assert_eq!(subcall_limit(30_000), 60);
        assert_eq!(subcall_limit(60_000), 120);
        assert_eq!(subcall_limit(MAX_TIMEOUT_MS), MAX_SUBCALLS);
        assert_eq!(MAX_PARALLEL_SUBCALLS, 1);
    }

    #[test]
    fn output_is_utf8_bounded_and_attachments_are_capped() {
        let mut output = OutputBuilder::default();
        output.push_content(&"ä".repeat(MAX_OUTPUT_BYTES));
        for _ in 0..MAX_ATTACHMENTS + 1 {
            output
                .push_inspected(&json!({
                    "content": "image",
                    "attachments": [{"mime_type": "image/png", "data": "aGVsbG8="}]
                }))
                .unwrap();
        }
        let output = output.finish();
        assert!(output.content.len() <= MAX_OUTPUT_BYTES);
        assert!(output.content.contains("truncated"));
        assert_eq!(output.attachments.len(), MAX_ATTACHMENTS);
    }

    fn deno_from_environment(workspace: PathBuf) -> (Arc<FakeTools>, CodeTools) {
        let deno = std::env::var("MICA_DENO_PATH").expect("MICA_DENO_PATH must name deno.exe");
        let fake = Arc::new(FakeTools::default());
        let code = CodeTools::new(fake.clone(), PathBuf::from(deno), workspace).unwrap();
        (fake, code)
    }

    fn run_call(code: &str, timeout_ms: u64) -> ToolCall {
        ToolCall {
            id: "test-run".into(),
            name: "run_code".into(),
            arguments: json!({
                "code": code,
                "description": "Test native runtime",
                "timeoutMs": timeout_ms,
            })
            .to_string(),
        }
    }

    #[tokio::test]
    #[ignore = "requires MICA_DENO_PATH and the installed Deno runtime"]
    async fn deno_executes_host_bindings_and_returns_inspected_images() {
        let directory = workspace();
        let (fake, code) = deno_from_environment(directory.path().to_path_buf());
        let output = code
            .call_tool(&run_call(
                "const result = await tools.echo({text: 'image'}); inspect(result); inspect({answer: 42});",
                10_000,
            ))
            .await
            .unwrap();
        assert!(output.content.contains("echo:image"), "{}", output.content);
        assert!(output.content.contains("{\"answer\":42}"), "{}", output.content);
        assert!(!output.content.contains("aGVsbG8="));
        assert_eq!(output.attachments.len(), 1);
        assert!(output.content.contains("[ptc-dispatch-start] id=test-run:ptc:1 name=echo"));
        assert!(output.content.contains("[ptc-dispatch] id=test-run:ptc:1 name=echo ok=true"));
        let calls = fake.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "test-run:ptc:1");
    }

    #[tokio::test]
    #[ignore = "requires MICA_DENO_PATH and the installed Deno runtime"]
    async fn deno_denies_network_and_workspace_escape() {
        let directory = workspace();
        std::fs::write(directory.path().parent().unwrap().join("outside-mica-test.txt"), "secret").unwrap();
        let (_fake, code) = deno_from_environment(directory.path().to_path_buf());
        let output = code
            .call_tool(&run_call(
                "try { await fetch('http://127.0.0.1:9/'); inspect('NETWORK_NOT_DENIED'); } catch { inspect('NETWORK_DENIED'); } try { await Deno.readTextFile('../outside-mica-test.txt'); inspect('ESCAPE_NOT_DENIED'); } catch { inspect('READ_DENIED'); }",
                10_000,
            ))
            .await
            .unwrap();
        assert!(output.content.contains("NETWORK_DENIED"), "{}", output.content);
        assert!(output.content.contains("READ_DENIED"), "{}", output.content);
        assert!(!output.content.contains("NOT_DENIED\n"));
    }

    #[tokio::test]
    #[ignore = "requires MICA_DENO_PATH and the installed Deno runtime"]
    async fn deno_timeout_terminates_and_cleans_the_run_directory() {
        let directory = workspace();
        let (_fake, code) = deno_from_environment(directory.path().to_path_buf());
        let error = code
            .call_tool(&run_call(
                "await new Promise(resolve => setTimeout(resolve, 10000));",
                100,
            ))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("timed out"), "{error}");
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    #[ignore = "requires MICA_DENO_PATH and the installed Deno runtime"]
    async fn deno_abort_terminates_and_cleans_the_run_directory() {
        let directory = workspace();
        let (_fake, code) = deno_from_environment(directory.path().to_path_buf());
        let (abort, registration) = futures::future::AbortHandle::new_pair();
        let task = tokio::spawn(futures::future::Abortable::new(
            async move {
                code.call_tool(&run_call(
                    "await new Promise(resolve => setTimeout(resolve, 10000));",
                    10_000,
                ))
                .await
            },
            registration,
        ));
        tokio::time::sleep(Duration::from_millis(200)).await;
        abort.abort();
        assert!(task.await.unwrap().is_err());
        for _ in 0..100 {
            if std::fs::read_dir(directory.path()).unwrap().count() == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    #[ignore = "requires MICA_DENO_PATH and MICA_MCP_MOCK_URL pointing to the local resource mock"]
    async fn deno_receives_raw_mcp_resources_only_through_programmatic_content() {
        let directory = workspace();
        let deno = std::env::var("MICA_DENO_PATH").expect("MICA_DENO_PATH must name deno.exe");
        let mock = mica_domain::config::McpServerConfig {
            id: "mock".into(),
            name: "Mock".into(),
            url: std::env::var("MICA_MCP_MOCK_URL")
                .expect("MICA_MCP_MOCK_URL must point to the local resource mock"),
            enabled: true,
            auth: mica_domain::config::McpAuth::None,
        };
        let registry = Arc::new(crate::mcp::McpRegistry::new(
            vec![mock],
            mica_domain::config::CredentialStore::default(),
        ));
        let code = CodeTools::new(registry, PathBuf::from(deno), directory.path().to_path_buf())
            .unwrap();
        let output = code
            .call_tool(&run_call(
                "const result = await tools.read_mcp_resource({server: 'mock', uri: 'test://resource/one'}); inspect(result.content); inspect({rawLength: result.programmaticContent.contents[1].blob.length});",
                10_000,
            ))
            .await
            .unwrap();
        assert!(output.content.contains("binary resource: 8 base64 characters"), "{}", output.content);
        assert!(output.content.contains("{\"rawLength\":8}"), "{}", output.content);
        assert!(!output.content.contains("AAEC/w=="), "{}", output.content);
    }
}
