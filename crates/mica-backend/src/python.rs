use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use mica_domain::chat::{ToolCall, ToolCatalog, ToolDefinition, ToolOutput};
use serde_json::{Value, json};
use tokio::io::BufReader;
use tokio::process::{Child, Command};
use tempfile::TempDir;
use uuid::Uuid;

use crate::code::{
    DEFAULT_TIMEOUT_MS, MAX_CODE_BYTES, MAX_DESCRIPTION_BYTES, MAX_MESSAGE_BYTES, MAX_TIMEOUT_MS,
    OutputBuilder, parse_object, read_frame, read_stderr, required_text, write_frame,
};
use crate::engine::{ToolError, ToolExecutor};
use crate::native::NativeTools;

pub const PYODIDE_VERSION: &str = "314.0.0";
const MAX_INPUT_FILES: usize = 8;
const MAX_OUTPUT_FILES: usize = 4;
const MAX_FILE_BYTES: usize = 6 * 1024 * 1024;
const MAX_TOTAL_FILE_BYTES: usize = 6 * 1024 * 1024;
const RUNNER_SOURCE: &str = include_str!("python_runner.ts");

#[derive(Clone)]
pub struct PythonTools {
    native: NativeTools,
    deno_path: PathBuf,
    pyodide_path: PathBuf,
}

impl PythonTools {
    pub fn new(
        native: NativeTools,
        deno_path: PathBuf,
        pyodide_path: PathBuf,
    ) -> Result<Self, ToolError> {
        if !deno_path.is_file() {
            return Err(ToolError::new("Deno executable does not exist"));
        }
        for required in ["pyodide.mjs", "pyodide.asm.wasm", "python_stdlib.zip"] {
            if !pyodide_path.join(required).is_file() {
                return Err(ToolError::new(format!(
                    "Pyodide runtime is missing {required}: {}",
                    pyodide_path.display()
                )));
            }
        }
        if !pyodide_path.join("wheelhouse").is_dir() {
            return Err(ToolError::new("Pyodide wheelhouse is missing"));
        }
        Ok(Self {
            native,
            deno_path: dunce::canonicalize(deno_path)
                .map_err(|error| ToolError::new(format!("could not resolve Deno: {error}")))?,
            pyodide_path: dunce::canonicalize(pyodide_path)
                .map_err(|error| ToolError::new(format!("could not resolve Pyodide: {error}")))?,
        })
    }

    pub fn discover(
        native: NativeTools,
        tools_dir: &Path,
        deno_path: PathBuf,
    ) -> Result<Option<Self>, ToolError> {
        let pyodide = tools_dir.join(format!("pyodide-{PYODIDE_VERSION}"));
        if !pyodide.join("pyodide.mjs").is_file() {
            return Ok(None);
        }
        Self::new(native, deno_path, pyodide).map(Some)
    }

    async fn run_python(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let arguments = parse_object(&call.arguments)?;
        let code = required_text(&arguments, "code", MAX_CODE_BYTES)?;
        let _description = required_text(&arguments, "description", MAX_DESCRIPTION_BYTES)?;
        let timeout_ms = parse_timeout(&arguments)?;
        let inputs = self.read_inputs(&arguments)?;
        self.execute(code, timeout_ms, inputs).await
    }

    fn read_inputs(
        &self,
        arguments: &serde_json::Map<String, Value>,
    ) -> Result<Vec<Value>, ToolError> {
        let Some(value) = arguments.get("inputs") else {
            return Ok(Vec::new());
        };
        let entries = value
            .as_array()
            .ok_or_else(|| ToolError::new("inputs must be an array"))?;
        if entries.len() > MAX_INPUT_FILES {
            return Err(ToolError::new(format!(
                "at most {MAX_INPUT_FILES} input files are allowed"
            )));
        }
        let mut inputs = Vec::new();
        let mut names = std::collections::HashSet::new();
        let mut total_bytes = 0usize;
        for entry in entries {
            let object = entry
                .as_object()
                .ok_or_else(|| ToolError::new("each input must be an object"))?;
            let path = required_text(object, "path", 4096)?;
            let name = match object.get("name") {
                Some(Value::String(name)) => name.clone(),
                Some(_) => return Err(ToolError::new("input name must be a string")),
                None => Path::new(&path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .ok_or_else(|| ToolError::new("input path has no file name"))?,
            };
            let name = validate_relative_path(&name)?;
            if !names.insert(name.clone()) {
                return Err(ToolError::new(format!("duplicate input path '{name}'")));
            }
            let bytes = self.native.read_bytes(&path)?;
            total_bytes += bytes.len();
            if bytes.len() > MAX_FILE_BYTES || total_bytes > MAX_TOTAL_FILE_BYTES {
                return Err(ToolError::new("input files exceed their byte quota"));
            }
            inputs.push(json!({"name": name, "data": BASE64.encode(bytes)}));
        }
        Ok(inputs)
    }

    async fn execute(
        &self,
        code: String,
        timeout_ms: u64,
        inputs: Vec<Value>,
    ) -> Result<ToolOutput, ToolError> {
        let temporary = TempDir::new_in(self.native.workspace())
            .map_err(|error| ToolError::new(format!("could not create Python run directory: {error}")))?;
        let runner_path = temporary.path().join("python_runner.ts");
        tokio::fs::write(&runner_path, RUNNER_SOURCE)
            .await
            .map_err(|error| ToolError::new(format!("could not write Python runner: {error}")))?;
        let pyodide_path = self.pyodide_path.to_string_lossy().replace('\\', "/");
        let mut command = Command::new(&self.deno_path);
        command
            .current_dir(self.native.workspace())
            .arg("run")
            .arg("--no-prompt")
            .arg("--allow-read=.")
            .arg(format!("--allow-read={pyodide_path}"))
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
        let mut child = command
            .spawn()
            .map_err(|error| ToolError::new(format!("could not start Python runtime: {error}")))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| ToolError::new("could not capture Python stderr"))?;
        let stderr_task = tokio::spawn(read_stderr(stderr));
        let start = json!({
            "type": "start",
            "code": code,
            "pyodidePath": pyodide_path,
            "inputs": inputs,
        });
        let drive = drive_python(&mut child, start, self.native.clone());
        let result = match tokio::time::timeout(Duration::from_millis(timeout_ms), drive).await {
            Ok(result) => result,
            Err(_) => Err(ToolError::new(format!(
                "run_python timed out after {timeout_ms} ms; the runtime was terminated"
            ))),
        };
        if result.is_err() {
            let _ = child.start_kill();
        }
        let status = child
            .wait()
            .await
            .map_err(|error| ToolError::new(format!("could not wait for Python runtime: {error}")))?;
        let (stderr, stderr_truncated) = stderr_task
            .await
            .map_err(|error| ToolError::new(format!("Python stderr reader failed: {error}")))??;
        let stderr = String::from_utf8_lossy(&stderr).into_owned();
        match result {
            Ok(output) if status.success() => Ok(output),
            Ok(_) => Err(ToolError::new(format!(
                "Python runtime exited with {status}: {}",
                stderr.trim()
            ))),
            Err(error) => {
                let mut message = error.to_string();
                if !stderr.trim().is_empty() {
                    message.push_str("\nPython stderr: ");
                    message.push_str(stderr.trim());
                }
                if stderr_truncated {
                    message.push_str("\n[Python stderr truncated]");
                }
                Err(ToolError::new(message))
            }
        }
    }
}

#[async_trait]
impl ToolExecutor for PythonTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(vec![run_python_definition()])
    }

    async fn list_tool_catalog(&self) -> Result<ToolCatalog, ToolError> {
        Ok(ToolCatalog {
            tools: self.list_tools().await?,
            instructions: Vec::new(),
        })
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        if call.name != "run_python" {
            return Err(ToolError::new(format!(
                "tool '{}' is not available in the Python runtime",
                call.name
            )));
        }
        self.run_python(call).await
    }

    fn owns_tool(&self, name: &str) -> bool {
        name == "run_python"
    }
}

#[derive(Debug)]
struct PendingFile {
    name: String,
    mime_type: String,
    bytes: Vec<u8>,
}

impl PendingFile {
    fn parse(message: &Value, total_bytes: &mut usize, count: usize) -> Result<Self, ToolError> {
        if count >= MAX_OUTPUT_FILES {
            return Err(ToolError::new("too many Python output files"));
        }
        let name = message
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::new("output file has no name"))?;
        let name = validate_relative_path(name)?;
        let mime_type = message
            .get("mime_type")
            .and_then(Value::as_str)
            .unwrap_or("application/octet-stream")
            .to_string();
        if mime_type.len() > 128 {
            return Err(ToolError::new("output MIME type is too long"));
        }
        let encoded = message
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::new("output file has no data"))?;
        let bytes = BASE64
            .decode(encoded)
            .map_err(|error| ToolError::new(format!("invalid output base64: {error}")))?;
        *total_bytes += bytes.len();
        if bytes.len() > MAX_FILE_BYTES || *total_bytes > MAX_TOTAL_FILE_BYTES {
            return Err(ToolError::new("Python output files exceed their byte quota"));
        }
        if let Some(expected) = message.get("size").and_then(Value::as_u64)
            && expected != bytes.len() as u64
        {
            return Err(ToolError::new("output file size does not match its payload"));
        }
        Ok(Self {
            name,
            mime_type,
            bytes,
        })
    }
}

async fn drive_python(
    child: &mut Child,
    start: Value,
    native: NativeTools,
) -> Result<ToolOutput, ToolError> {
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| ToolError::new("could not open Python stdin"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ToolError::new("could not open Python stdout"))?;
    let mut stdout = BufReader::new(stdout);
    write_frame(&mut stdin, &start).await?;
    let mut output = OutputBuilder::default();
    let mut files = Vec::new();
    let mut total_bytes = 0usize;
    loop {
        let Some(frame) = read_frame(&mut stdout, MAX_MESSAGE_BYTES).await? else {
            return Err(ToolError::new(
                "Python runtime closed stdout before completing run_python",
            ));
        };
        let message: Value = serde_json::from_slice(&frame)
            .map_err(|error| ToolError::new(format!("invalid Python protocol JSON: {error}")))?;
        match message.get("type").and_then(Value::as_str) {
            Some("inspect") => {
                output.push_inspected(message.get("value").unwrap_or(&Value::Null))?;
            }
            Some("stderr") => {
                output.push_diagnostic(
                    message
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("Python diagnostic"),
                );
            }
            Some("file") => {
                files.push(PendingFile::parse(&message, &mut total_bytes, files.len())?);
            }
            Some("done") => {
                let output_directory = format!("run-outputs/{}", Uuid::new_v4());
                for file in files {
                    let relative = format!("{output_directory}/{}", file.name);
                    let written = native.write_bytes(&relative, &file.bytes)?;
                    if file.mime_type.starts_with("image/") {
                        output.push_inspected(&json!({
                            "content": "",
                            "attachments": [{
                                "mime_type": file.mime_type,
                                "data": BASE64.encode(&file.bytes),
                                "name": file.name,
                            }]
                        }))?;
                    }
                    output.push_inspected(&Value::String(format!(
                        "Output: {}",
                        written.display()
                    )))?;
                }
                return Ok(output.finish_with_empty("(run_python completed with no output)"));
            }
            Some("error") => {
                let name = message
                    .get("error")
                    .and_then(|error| error.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("PythonError");
                let text = message
                    .get("error")
                    .and_then(|error| error.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("run_python program failed");
                output.push_diagnostic(&format!("{name}: {text}"));
                return Err(ToolError::new(
                    output.finish_with_empty("run_python failed").content,
                ));
            }
            _ => return Err(ToolError::new("unknown Python protocol message")),
        }
    }
}

fn parse_timeout(arguments: &serde_json::Map<String, Value>) -> Result<u64, ToolError> {
    match arguments.get("timeoutMs") {
        None | Some(Value::Null) => Ok(DEFAULT_TIMEOUT_MS),
        Some(value) => {
            let value = value.as_u64().ok_or_else(|| {
                ToolError::new("timeoutMs must be an integer between 1 and 600000")
            })?;
            if value == 0 || value > MAX_TIMEOUT_MS {
                Err(ToolError::new(
                    "timeoutMs must be between 1 and 600000 milliseconds",
                ))
            } else {
                Ok(value)
            }
        }
    }
}

fn validate_relative_path(source: &str) -> Result<String, ToolError> {
    if source.trim().is_empty() || source.contains('\0') {
        return Err(ToolError::new("path must be non-empty and contain no NUL bytes"));
    }
    let normalized = source.replace('\\', "/");
    let mut parts = Vec::new();
    for component in Path::new(&normalized).components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ToolError::new(format!(
                    "path '{source}' escapes its allowed root"
                )));
            }
        }
    }
    if parts.is_empty() {
        return Err(ToolError::new("path does not name a file"));
    }
    Ok(parts.join("/"))
}

fn run_python_definition() -> ToolDefinition {
    ToolDefinition {
        name: "run_python".into(),
        description: "Execute Python in an app-local Pyodide WASM runtime with bundled Office/PDF libraries. Inputs are copied from the Mica workspace into /inputs; write outputs only to /outputs. Network, environment, system information, subprocesses and FFI are denied.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "code": {"type": "string", "minLength": 1, "maxLength": MAX_CODE_BYTES},
                "description": {"type": "string", "minLength": 1, "maxLength": MAX_DESCRIPTION_BYTES},
                "timeoutMs": {"type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT_MS, "default": DEFAULT_TIMEOUT_MS},
                "inputs": {
                    "type": "array",
                    "maxItems": MAX_INPUT_FILES,
                    "items": {
                        "type": "object",
                        "properties": {
                            "path": {"type": "string", "description": "Input file inside the Mica workspace"},
                            "name": {"type": "string", "description": "Optional relative path below /inputs"}
                        },
                        "required": ["path"]
                    }
                }
            },
            "required": ["code", "description"]
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_paths_reject_absolute_and_parent_components() {
        assert_eq!(validate_relative_path("nested\\file.txt").unwrap(), "nested/file.txt");
        assert!(validate_relative_path("../outside.txt").is_err());
        assert!(validate_relative_path("/absolute.txt").is_err());
        assert!(validate_relative_path("C:/outside.txt").is_err());
    }

    #[test]
    fn catalog_contains_bounded_python_inputs() {
        let definition = run_python_definition();
        assert_eq!(definition.name, "run_python");
        assert_eq!(definition.parameters["properties"]["inputs"]["maxItems"], MAX_INPUT_FILES);
        assert!(definition.parameters["required"].as_array().unwrap().contains(&json!("code")));
    }

    fn native(workspace: &Path) -> NativeTools {
        NativeTools::new(workspace.to_path_buf()).unwrap()
    }

    fn runtimes(workspace: &Path) -> (NativeTools, PathBuf, PathBuf) {
        let native = native(workspace);
        let deno = PathBuf::from(std::env::var("MICA_DENO_PATH").expect("MICA_DENO_PATH"));
        let pyodide = PathBuf::from(std::env::var("MICA_PYODIDE_PATH").expect("MICA_PYODIDE_PATH"));
        (native, deno, pyodide)
    }

    fn call(code: &str, timeout_ms: u64) -> ToolCall {
        ToolCall {
            id: "python-test".into(),
            name: "run_python".into(),
            arguments: json!({
                "code": code,
                "description": "Test Pyodide runtime",
                "timeoutMs": timeout_ms,
                "inputs": [{"path": "hello.txt"}],
            })
            .to_string(),
        }
    }

    #[tokio::test]
    #[ignore = "requires MICA_DENO_PATH and MICA_PYODIDE_PATH"]
    async fn pyodide_executes_office_imports_and_returns_files_and_images() {
        let directory = tempfile::tempdir().unwrap();
        let (native, deno, pyodide) = runtimes(directory.path());
        native.write_bytes("hello.txt", b"Mica").unwrap();
        let tools = PythonTools::new(native.clone(), deno, pyodide).unwrap();
        let output = tools
            .call_tool(&call(
                "from pathlib import Path\nimport pypdf, docx, pptx, openpyxl, xlsxwriter, reportlab\nfrom PIL import Image\ntext = Path('/inputs/hello.txt').read_text()\nprint('PYTHON_OK', text)\nPath('/outputs/result.txt').write_text(text.upper())\nImage.new('RGB', (2, 2), 'red').save('/outputs/pixel.png')",
                30_000,
            ))
            .await
            .unwrap();
        assert!(output.content.contains("PYTHON_OK Mica"), "{}", output.content);
        assert_eq!(output.attachments.len(), 1);
        assert_eq!(output.attachments[0].mime_type, "image/png");
        let outputs = directory.path().join("run-outputs");
        let mut files = std::fs::read_dir(outputs)
            .unwrap()
            .flat_map(|entry| std::fs::read_dir(entry.unwrap().path()).unwrap())
            .map(|entry| entry.unwrap().path())
            .collect::<Vec<_>>();
        files.sort();
        assert_eq!(files.len(), 2);
        assert!(files.iter().any(|path| path.file_name().unwrap() == "result.txt" && std::fs::read(path).unwrap() == b"MICA"));
        assert!(files.iter().any(|path| path.file_name().unwrap() == "pixel.png" && std::fs::read(path).unwrap().starts_with(b"\x89PNG")));
    }

    #[tokio::test]
    #[ignore = "requires MICA_DENO_PATH and MICA_PYODIDE_PATH"]
    async fn pyodide_timeout_terminates_the_runtime() {
        let directory = tempfile::tempdir().unwrap();
        let (native, deno, pyodide) = runtimes(directory.path());
        native.write_bytes("hello.txt", b"Mica").unwrap();
        let tools = PythonTools::new(native, deno, pyodide).unwrap();
        let error = tools
            .call_tool(&call("import time\ntime.sleep(30)", 5_000))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("timed out"), "{error}");
    }
}
