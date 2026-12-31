mod fallbacks;
mod filesystem;
mod office;
mod office_package;
mod patch;
mod pdf;
mod pdf_edit;
mod pdf_form;
mod str_replace_editor;

use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Datelike, Local, Timelike};
use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use uuid::Uuid;

use crate::approval::{ApprovalBroker, ApprovalKind};
use crate::engine::{ToolError, ToolExecutor};

pub(crate) const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
pub(crate) const MAX_OUTPUT_BYTES: usize = 100_000;
pub(crate) const MAX_ATTACHMENTS: usize = 4;
pub(crate) const MAX_ATTACHMENT_ENCODED_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
struct NativeApproval {
    broker: Arc<ApprovalBroker>,
    session_id: Uuid,
    generation: Uuid,
}

#[derive(Clone, Debug)]
pub struct NativeTools {
    workspace: PathBuf,
    approval: Option<NativeApproval>,
}

impl NativeTools {
    pub fn new(workspace: PathBuf) -> Result<Self, ToolError> {
        fs::create_dir_all(&workspace).map_err(|error| {
            ToolError::new(format!(
                "could not create native workspace {}: {error}",
                workspace.display()
            ))
        })?;
        let workspace = fs::canonicalize(&workspace).map_err(|error| {
            ToolError::new(format!(
                "could not resolve native workspace {}: {error}",
                workspace.display()
            ))
        })?;
        Ok(Self {
            workspace,
            approval: None,
        })
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    pub fn with_approval(
        mut self,
        broker: Arc<ApprovalBroker>,
        session_id: Uuid,
        generation: Uuid,
    ) -> Self {
        self.approval = Some(NativeApproval {
            broker,
            session_id,
            generation,
        });
        self
    }

    pub(crate) async fn approve_file_deletions(
        &self,
        paths: &[PathBuf],
    ) -> Result<(), ToolError> {
        if paths.is_empty() {
            return Ok(());
        }
        let approval = self.approval.as_ref().ok_or_else(|| {
            ToolError::new(
                "file deletion or move requires explicit user approval; no files were changed",
            )
        })?;
        let mut detail = String::from(
            "Mica-code hat alle Dateiänderungen geprüft und möchte jetzt löschen oder verschieben:\n",
        );
        for path in paths {
            detail.push_str(&format!("- {}\n", path.display()));
        }
        detail.push_str("Ohne Freigabe werden keine Dateien geändert.");
        approval
            .broker
            .request(
                approval.session_id,
                approval.generation,
                ApprovalKind::FileMutation,
                "Dateiänderungen freigeben".into(),
                detail,
            )
            .await
    }

    pub(crate) fn resolve_existing(&self, source: &str) -> Result<PathBuf, ToolError> {
        let candidate = self.resolve_lexical(source)?;
        let canonical = fs::canonicalize(&candidate).map_err(|error| {
            ToolError::new(format!("could not read '{}': {error}", candidate.display()))
        })?;
        self.ensure_within_workspace(&canonical)?;
        Ok(canonical)
    }

    pub(crate) fn resolve_regular_file(&self, source: &str) -> Result<PathBuf, ToolError> {
        let candidate = self.resolve_lexical(source)?;
        let metadata = fs::symlink_metadata(&candidate).map_err(|error| {
            ToolError::new(format!("could not inspect '{}': {error}", candidate.display()))
        })?;
        if metadata.file_type().is_symlink() {
            return Err(ToolError::new(format!(
                "'{}' is a symlink; file mutation targets must be regular files",
                candidate.display()
            )));
        }
        if !metadata.is_file() {
            return Err(ToolError::new(format!(
                "'{}' is not a regular file",
                candidate.display()
            )));
        }
        let canonical = fs::canonicalize(&candidate).map_err(|error| {
            ToolError::new(format!("could not read '{}': {error}", candidate.display()))
        })?;
        self.ensure_within_workspace(&canonical)?;
        Ok(canonical)
    }

    pub(crate) fn delete_file(&self, source: &str) -> Result<PathBuf, ToolError> {
        let path = self.resolve_regular_file(source)?;
        fs::remove_file(&path).map_err(|error| {
            ToolError::new(format!("could not delete '{}': {error}", path.display()))
        })?;
        Ok(path)
    }

    pub(crate) fn resolve_output(&self, source: &str) -> Result<PathBuf, ToolError> {
        let candidate = self.resolve_lexical(source)?;
        if candidate == self.workspace {
            return Err(ToolError::new("the workspace root is not a file output"));
        }
        if candidate.exists() {
            let canonical = fs::canonicalize(&candidate).map_err(|error| {
                ToolError::new(format!("could not resolve '{}': {error}", candidate.display()))
            })?;
            self.ensure_within_workspace(&canonical)?;
            return Ok(canonical);
        }
        let parent = candidate.parent().ok_or_else(|| {
            ToolError::new(format!("'{}' has no parent directory", candidate.display()))
        })?;
        let mut ancestor = parent;
        while !ancestor.exists() {
            ancestor = ancestor.parent().ok_or_else(|| {
                ToolError::new("could not find an existing parent directory")
            })?;
        }
        let canonical_ancestor = fs::canonicalize(ancestor).map_err(|error| {
            ToolError::new(format!("could not resolve parent directory: {error}"))
        })?;
        self.ensure_within_workspace(&canonical_ancestor)?;
        fs::create_dir_all(parent).map_err(|error| {
            ToolError::new(format!("could not create output directory: {error}"))
        })?;
        let canonical_parent = fs::canonicalize(parent).map_err(|error| {
            ToolError::new(format!("could not resolve output directory: {error}"))
        })?;
        self.ensure_within_workspace(&canonical_parent)?;
        let name = candidate.file_name().ok_or_else(|| {
            ToolError::new(format!("'{}' is not a file path", candidate.display()))
        })?;
        Ok(canonical_parent.join(name))
    }

    pub(crate) fn read_bytes(&self, source: &str) -> Result<Vec<u8>, ToolError> {
        let path = self.resolve_existing(source)?;
        let metadata = fs::metadata(&path)
            .map_err(|error| ToolError::new(format!("could not stat file: {error}")))?;
        if !metadata.is_file() {
            return Err(ToolError::new(format!(
                "'{}' is not a regular file",
                path.display()
            )));
        }
        if metadata.len() > MAX_FILE_BYTES {
            return Err(ToolError::new(format!(
                "file exceeds the {} byte native-tool limit",
                MAX_FILE_BYTES
            )));
        }
        let bytes = fs::read(&path)
            .map_err(|error| ToolError::new(format!("could not read file: {error}")))?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(ToolError::new("file grew beyond the native-tool limit"));
        }
        Ok(bytes)
    }

    pub(crate) fn write_bytes(&self, source: &str, bytes: &[u8]) -> Result<PathBuf, ToolError> {
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(ToolError::new(format!(
                "output exceeds the {} byte native-tool limit",
                MAX_FILE_BYTES
            )));
        }
        let path = self.resolve_output(source)?;
        let parent = path.parent().ok_or_else(|| {
            ToolError::new(format!("'{}' has no parent directory", path.display()))
        })?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)
            .map_err(|error| ToolError::new(format!("could not create temporary output: {error}")))?;
        temporary
            .write_all(bytes)
            .and_then(|()| temporary.as_file().sync_all())
            .map_err(|error| ToolError::new(format!("could not write temporary output: {error}")))?;
        temporary.persist(&path).map_err(|error| {
            ToolError::new(format!("could not atomically persist output: {}", error.error))
        })?;
        Ok(path)
    }

    pub(crate) fn create_bytes(&self, source: &str, bytes: &[u8]) -> Result<PathBuf, ToolError> {
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(ToolError::new(format!(
                "output exceeds the {} byte native-tool limit",
                MAX_FILE_BYTES
            )));
        }
        let path = self.resolve_output(source)?;
        if path.exists() {
            return Err(ToolError::new(format!(
                "file already exists: '{}'",
                path.display()
            )));
        }
        let parent = path.parent().ok_or_else(|| {
            ToolError::new(format!("'{}' has no parent directory", path.display()))
        })?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)
            .map_err(|error| ToolError::new(format!("could not create temporary output: {error}")))?;
        temporary
            .write_all(bytes)
            .and_then(|()| temporary.as_file().sync_all())
            .map_err(|error| ToolError::new(format!("could not write temporary output: {error}")))?;
        temporary.persist_noclobber(&path).map_err(|error| {
            ToolError::new(format!("could not create output without overwriting: {}", error.error))
        })?;
        Ok(path)
    }

    fn resolve_lexical(&self, source: &str) -> Result<PathBuf, ToolError> {
        if source.trim().is_empty() || source.contains('\0') {
            return Err(ToolError::new("path must be non-empty and contain no NUL bytes"));
        }
        let path = PathBuf::from(source);
        let joined = if path.is_absolute() {
            path
        } else {
            self.workspace.join(source.replace('\\', "/"))
        };
        let normalized = normalize_lexical(&joined)?;
        self.ensure_within_workspace(&normalized)?;
        Ok(normalized)
    }

    fn ensure_within_workspace(&self, path: &Path) -> Result<(), ToolError> {
        if path.starts_with(&self.workspace) {
            Ok(())
        } else {
            Err(ToolError::new(format!(
                "path '{}' is outside the Mica workspace '{}'",
                path.display(),
                self.workspace.display()
            )))
        }
    }
}

fn normalize_lexical(path: &Path) -> Result<PathBuf, ToolError> {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Path::new("/")),
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return Err(ToolError::new("path escapes its filesystem root"));
                }
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    Ok(normalized)
}

#[async_trait]
impl ToolExecutor for NativeTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        let mut tools = office::definitions()?;
        tools.extend(office_package::definitions());
        tools.extend(patch::definitions());
        tools.extend(pdf::definitions());
        tools.extend(pdf_edit::definitions());
        tools.extend(pdf_form::definitions());
        tools.extend(fallbacks::definitions());
        tools.extend(filesystem::definitions());
        tools.extend(str_replace_editor::definitions());
        Ok(tools)
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let output = if office::owns_tool(&call.name) {
            office::call(self.clone(), call).await?
        } else if office_package::owns_tool(&call.name) {
            office_package::call(self.clone(), call).await?
        } else if patch::owns_tool(&call.name) {
            patch::call(self.clone(), call).await?
        } else if pdf::owns_tool(&call.name) {
            pdf::call(self.clone(), call).await?
        } else if pdf_edit::owns_tool(&call.name) {
            pdf_edit::call(self.clone(), call).await?
        } else if pdf_form::owns_tool(&call.name) {
            pdf_form::call(self.clone(), call).await?
        } else if fallbacks::owns_tool(&call.name) {
            fallbacks::call(self.clone(), call).await?
        } else if filesystem::owns_tool(&call.name) {
            filesystem::call(self.clone(), call).await?
        } else if str_replace_editor::owns_tool(&call.name) {
            str_replace_editor::call(self.clone(), call).await?
        } else {
            return Err(ToolError::new(format!(
                "native tool '{}' is not available",
                call.name
            )));
        };
        finish_output(output)
    }

    fn owns_tool(&self, name: &str) -> bool {
        office::owns_tool(name)
            || office_package::owns_tool(name)
            || patch::owns_tool(name)
            || pdf::owns_tool(name)
            || pdf_edit::owns_tool(name)
            || pdf_form::owns_tool(name)
            || fallbacks::owns_tool(name)
            || filesystem::owns_tool(name)
            || str_replace_editor::owns_tool(name)
    }
}

impl tinyoffice::app::Host for NativeTools {
    fn read(&self, path: &str) -> tinyoffice::Result<Vec<u8>> {
        self.read_bytes(path).map_err(|error| tinyoffice::Error::new(error.0))
    }

    fn write(&self, path: &str, data: &[u8]) -> tinyoffice::Result<()> {
        self.write_bytes(path, data)
            .map(|_| ())
            .map_err(|error| tinyoffice::Error::new(error.0))
    }

    fn exists(&self, path: &str) -> bool {
        self.resolve_existing(path).is_ok()
    }

    fn print(&self, _text: &str) {}

    fn eprint(&self, _text: &str) {}

    fn now(&self) -> Option<f64> {
        let now = Local::now();
        let date = tinyoffice::sheet::dates::to_serial(
            i64::from(now.year()),
            now.month(),
            now.day(),
            false,
        )?;
        let seconds = now.hour() * 3600 + now.minute() * 60 + now.second();
        Some(date + f64::from(seconds) / 86_400.0)
    }

    fn font_files(&self) -> Vec<String> {
        Vec::new()
    }

    fn font_dirs(&self) -> Vec<String> {
        Vec::new()
    }
}

pub(crate) fn arguments(call: &ToolCall) -> Result<serde_json::Value, ToolError> {
    let value: serde_json::Value = serde_json::from_str(&call.arguments)
        .map_err(|error| ToolError::new(format!("tool arguments are not valid JSON: {error}")))?;
    if !value.is_object() {
        return Err(ToolError::new("tool arguments must be a JSON object"));
    }
    Ok(value)
}

pub(crate) fn required_string(
    arguments: &serde_json::Value,
    name: &str,
) -> Result<String, ToolError> {
    arguments
        .get(name)
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
        .ok_or_else(|| ToolError::new(format!("missing string argument '{name}'")))
}

pub(crate) fn optional_u32(
    arguments: &serde_json::Value,
    name: &str,
    default: u32,
    maximum: u32,
) -> Result<u32, ToolError> {
    match arguments.get(name) {
        None | Some(serde_json::Value::Null) => Ok(default),
        Some(value) => {
            let parsed = value
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
                .ok_or_else(|| ToolError::new(format!("'{name}' must be an integer")))?;
            if parsed == 0 || parsed > maximum {
                return Err(ToolError::new(format!(
                    "'{name}' must be between 1 and {maximum}"
                )));
            }
            Ok(parsed)
        }
    }
}

pub(crate) fn limit_text(text: String) -> String {
    if text.len() <= MAX_OUTPUT_BYTES {
        return text;
    }
    let mut end = MAX_OUTPUT_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n[tool output truncated]", &text[..end])
}

fn finish_output(output: ToolOutput) -> Result<ToolOutput, ToolError> {
    if output.attachments.len() > MAX_ATTACHMENTS {
        return Err(ToolError::new(format!(
            "tool returned more than {MAX_ATTACHMENTS} attachments"
        )));
    }
    let encoded_bytes = output
        .attachments
        .iter()
        .map(|attachment| attachment.data.len())
        .sum::<usize>();
    if encoded_bytes > MAX_ATTACHMENT_ENCODED_BYTES {
        return Err(ToolError::new(format!(
            "tool attachments exceed the {MAX_ATTACHMENT_ENCODED_BYTES} byte limit"
        )));
    }
    if output
        .attachments
        .iter()
        .any(|attachment| !attachment.mime_type.starts_with("image/"))
    {
        return Err(ToolError::new("native attachments must be images"));
    }
    Ok(ToolOutput {
        content: limit_text(output.content),
        attachments: output.attachments,
        programmatic_content: output.programmatic_content,
        conclude_turn: output.conclude_turn,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> (PathBuf, NativeTools) {
        let root = std::env::temp_dir().join(format!("mica-native-{}", uuid::Uuid::new_v4()));
        let tools = NativeTools::new(root.clone()).unwrap();
        (root, tools)
    }

    #[test]
    fn workspace_rejects_traversal_and_absolute_external_paths() {
        let (root, tools) = tools();
        assert!(tools.resolve_existing("../outside.txt").is_err());
        assert!(tools.resolve_output("../../outside.txt").is_err());
        assert!(tools.resolve_output("/outside.txt").is_err());
        let inside = tools.resolve_output("nested/file.txt").unwrap();
        assert!(inside.starts_with(tools.workspace()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn atomic_writes_and_reads_stay_inside_the_workspace() {
        let (root, tools) = tools();
        let path = tools.write_bytes("nested/file.txt", b"hello").unwrap();
        assert_eq!(fs::read(path).unwrap(), b"hello");
        tools.write_bytes("nested/file.txt", b"replaced").unwrap();
        assert_eq!(tools.read_bytes("nested/file.txt").unwrap(), b"replaced");
        fs::remove_dir_all(root).unwrap();
    }

    async fn answer_file_mutation(
        tools: &NativeTools,
        broker: &Arc<ApprovalBroker>,
        allow: bool,
    ) -> Result<(), ToolError> {
        let path = tools.resolve_existing("file.txt").unwrap();
        let waiter = {
            let tools = tools.clone();
            tokio::spawn(async move { tools.approve_file_deletions(&[path]).await })
        };
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let request = broker.try_recv().expect("file mutation approval request");
        assert_eq!(request.kind(), ApprovalKind::FileMutation);
        assert!(request.respond(allow));
        waiter.await.unwrap()
    }

    #[tokio::test]
    async fn file_mutation_is_fail_closed_and_one_shot() {
        let (root, tools) = tools();
        tools.write_bytes("file.txt", b"content").unwrap();
        let path = tools.resolve_existing("file.txt").unwrap();
        let error = tools
            .approve_file_deletions(&[path])
            .await
            .unwrap_err();
        assert!(error.to_string().contains("explicit user approval"));
        assert_eq!(tools.read_bytes("file.txt").unwrap(), b"content");

        let broker = Arc::new(ApprovalBroker::new());
        let tools = tools.with_approval(broker.clone(), Uuid::new_v4(), Uuid::new_v4());
        let error = answer_file_mutation(&tools, &broker, false)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("denied"));
        assert_eq!(tools.read_bytes("file.txt").unwrap(), b"content");

        answer_file_mutation(&tools, &broker, true)
            .await
            .unwrap();
        tools.delete_file("file.txt").unwrap();
        assert!(!root.join("file.txt").exists());
        assert!(tools.resolve_regular_file(".").is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn canonical_absolute_paths_inside_the_workspace_are_accepted() {
        let (root, tools) = tools();
        let path = tools.write_bytes("absolute.txt", b"absolute").unwrap();
        let canonical = fs::canonicalize(path).unwrap();
        assert_eq!(
            tools
                .read_bytes(&canonical.to_string_lossy())
                .unwrap(),
            b"absolute"
        );
        fs::remove_dir_all(root).unwrap();
    }

    async fn invoke(
        tools: &NativeTools,
        name: &str,
        arguments: serde_json::Value,
    ) -> ToolOutput {
        tools
            .call_tool(&ToolCall {
                id: format!("test-{name}"),
                name: name.into(),
                arguments: arguments.to_string(),
            })
            .await
            .unwrap_or_else(|error| panic!("{name} failed: {error}"))
    }

    #[tokio::test]
    async fn workbook_recalculation_and_pdf_round_trip_use_native_rust() {
        let (root, tools) = tools();
        let specification = serde_json::json!({
            "sheets": [{
                "name": "Model",
                "rows": [
                    ["Item", "Qty", "Price", "Total"],
                    ["Pens", 3, 1.5, "=B2*C2"]
                ]
            }]
        })
        .to_string();
        invoke(
            &tools,
            "office_convert",
            serde_json::json!({
                "content": specification,
                "from": "json",
                "output": "model.xlsx"
            }),
        )
        .await;
        assert!(tools.resolve_existing("model.xlsx").is_ok());

        let calculated = invoke(
            &tools,
            "office_calc",
            serde_json::json!({"formula": "=D2*10", "path": "model.xlsx"}),
        )
        .await;
        assert!(calculated.content.contains("45"), "{}", calculated.content);

        invoke(
            &tools,
            "document_convert",
            serde_json::json!({"input": "model.xlsx", "format": "pdf"}),
        )
        .await;
        assert!(tools.read_bytes("model.pdf").unwrap().starts_with(b"%PDF"));
        let text = invoke(
            &tools,
            "pdf_read",
            serde_json::json!({"path": "model.pdf", "pages": "1"}),
        )
        .await;
        assert!(text.content.contains("Pens"), "{}", text.content);
        for format in ["markdown", "html"] {
            let structured = invoke(
                &tools,
                "pdf_read",
                serde_json::json!({"path": "model.pdf", "pages": "1", "format": format}),
            )
            .await;
            assert!(structured.content.contains("Pens"), "{format}: {}", structured.content);
            assert!(structured.content.contains("Engine: pdf_oxide"));
        }
        let roundtrip = invoke(
            &tools,
            "office_roundtrip",
            serde_json::json!({"input": "model.xlsx", "output": "model-roundtrip.xlsx"}),
        )
        .await;
        assert!(roundtrip.content.contains("Typed package parts:"), "{}", roundtrip.content);
        let recalculated = invoke(
            &tools,
            "office_calc",
            serde_json::json!({"formula": "=D2*10", "path": "model-roundtrip.xlsx"}),
        )
        .await;
        assert!(recalculated.content.contains("45"), "{}", recalculated.content);

        let rendered = invoke(
            &tools,
            "pdf_render",
            serde_json::json!({
                "path": "model.pdf",
                "output": "model.png",
                "pages": "1",
                "dpi": 72
            }),
        )
        .await;
        assert_eq!(rendered.attachments.len(), 1);
        assert!(rendered.attachments[0].data.starts_with("iVBORw0KGgo"));
        assert!(tools.read_bytes("model.png").unwrap().starts_with(b"\x89PNG\r\n\x1a\n"));
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn docx_and_pptx_read_render_and_convert_round_trip() {
        let (root, tools) = tools();
        invoke(
            &tools,
            "office_convert",
            serde_json::json!({
                "content": "# Report\n\nHello native Rust.",
                "from": "md",
                "output": "report.docx"
            }),
        )
        .await;
        let document = invoke(
            &tools,
            "office_read",
            serde_json::json!({"path": "report.docx", "format": "text"}),
        )
        .await;
        assert!(document.content.contains("Hello native Rust."));
        invoke(
            &tools,
            "office_roundtrip",
            serde_json::json!({"input": "report.docx", "output": "report-roundtrip.docx"}),
        )
        .await;
        let roundtrip = invoke(
            &tools,
            "office_read",
            serde_json::json!({"path": "report-roundtrip.docx", "format": "text"}),
        )
        .await;
        assert!(roundtrip.content.contains("Hello native Rust."), "{}", roundtrip.content);
        let rendered = invoke(
            &tools,
            "document_render",
            serde_json::json!({"input": "report.docx", "output": "report.png", "dpi": 72}),
        )
        .await;
        assert_eq!(rendered.attachments.len(), 1);

        invoke(
            &tools,
            "office_convert",
            serde_json::json!({
                "content": "# First\n\n- Alpha\n\n---\n\n# Second\n\n- Beta",
                "from": "md",
                "output": "deck.pptx"
            }),
        )
        .await;
        let deck = invoke(
            &tools,
            "office_read",
            serde_json::json!({"path": "deck.pptx", "format": "text"}),
        )
        .await;
        assert!(deck.content.contains("Alpha"), "{}", deck.content);
        assert!(deck.content.contains("Beta"), "{}", deck.content);
        invoke(
            &tools,
            "office_roundtrip",
            serde_json::json!({"input": "deck.pptx", "output": "deck-roundtrip.pptx"}),
        )
        .await;
        let deck_roundtrip = invoke(
            &tools,
            "office_read",
            serde_json::json!({"path": "deck-roundtrip.pptx", "format": "text"}),
        )
        .await;
        assert!(deck_roundtrip.content.contains("Alpha"), "{}", deck_roundtrip.content);
        assert!(deck_roundtrip.content.contains("Beta"), "{}", deck_roundtrip.content);
        invoke(
            &tools,
            "document_convert",
            serde_json::json!({"input": "deck.pptx", "format": "pdf"}),
        )
        .await;
        assert!(tools.read_bytes("deck.pdf").unwrap().starts_with(b"%PDF"));
        fs::remove_dir_all(root).unwrap();
    }

    fn make_form(tools: &NativeTools) {
        use pdf_extract::{Dictionary, Document, Object, StringFormat};

        fn add_widget(
            document: &mut Document,
            page_id: (u32, u16),
            name: &str,
            kind: &[u8],
            value: Object,
            rect: [f32; 4],
            options: Vec<Object>,
        ) -> (u32, u16) {
            let id = (document.max_id + 1, 0);
            document.max_id = id.0;
            let mut field = Dictionary::new();
            field.set(
                "T",
                Object::String(name.as_bytes().to_vec(), StringFormat::Literal),
            );
            field.set("FT", Object::Name(kind.to_vec()));
            field.set("V", value.clone());
            field.set("AS", value);
            field.set("Subtype", Object::Name(b"Widget".to_vec()));
            field.set("P", Object::Reference(page_id));
            field.set(
                "Rect",
                Object::Array(rect.into_iter().map(Object::Real).collect()),
            );
            if !options.is_empty() {
                field.set("Opt", Object::Array(options));
            }
            document.objects.insert(id, Object::Dictionary(field));
            id
        }

        let bytes = tools.read_bytes("first.pdf").unwrap();
        let mut document = Document::load_mem(&bytes).unwrap();
        let page_id = document.get_pages()[&1];
        let name = add_widget(
            &mut document,
            page_id,
            "name",
            b"Tx",
            Object::String(Vec::new(), StringFormat::Literal),
            [72.0, 720.0, 288.0, 740.0],
            Vec::new(),
        );
        let agree = add_widget(
            &mut document,
            page_id,
            "agree",
            b"Btn",
            Object::Name(b"Off".to_vec()),
            [72.0, 690.0, 82.0, 700.0],
            Vec::new(),
        );
        let country = add_widget(
            &mut document,
            page_id,
            "country",
            b"Ch",
            Object::String(b"de".to_vec(), StringFormat::Literal),
            [72.0, 660.0, 288.0, 680.0],
            vec![
                Object::Array(vec![
                    Object::Name(b"de".to_vec()),
                    Object::String(b"Germany".to_vec(), StringFormat::Literal),
                ]),
                Object::Array(vec![
                    Object::Name(b"us".to_vec()),
                    Object::String(b"USA".to_vec(), StringFormat::Literal),
                ]),
            ],
        );
        let field_ids = vec![name, agree, country];
        {
            let page = document.get_dictionary_mut(page_id).unwrap();
            if page.get(b"Annots").is_err() {
                page.set("Annots", Object::Array(Vec::new()));
            }
            page.get_mut(b"Annots")
                .and_then(Object::as_array_mut)
                .unwrap()
                .extend(field_ids.iter().copied().map(Object::Reference));
        }
        let mut acroform = Dictionary::new();
        acroform.set(
            "Fields",
            Object::Array(field_ids.into_iter().map(Object::Reference).collect()),
        );
        acroform.set("NeedAppearances", Object::Boolean(true));
        document
            .catalog_mut()
            .unwrap()
            .set("AcroForm", Object::Dictionary(acroform));
        let bytes = pdf_edit::save(&mut document).unwrap();
        tools.write_bytes("form.pdf", &bytes).unwrap();
    }

    #[tokio::test]
    async fn pdf_page_operations_and_acroform_round_trip() {
        let (root, tools) = tools();
        for (path, title) in [("first.pdf", "First"), ("second.pdf", "Second")] {
            invoke(
                &tools,
                "office_convert",
                serde_json::json!({
                    "content": format!("# {title}"),
                    "from": "md",
                    "output": path
                }),
            )
            .await;
        }
        invoke(
            &tools,
            "pdf_edit",
            serde_json::json!({
                "operation": "merge",
                "inputs": ["first.pdf", "second.pdf"],
                "output": "merged.pdf"
            }),
        )
        .await;
        let merged = pdf_extract::Document::load_mem(&tools.read_bytes("merged.pdf").unwrap()).unwrap();
        assert_eq!(merged.get_pages().len(), 2);

        invoke(
            &tools,
            "pdf_edit",
            serde_json::json!({
                "operation": "extract",
                "input": "merged.pdf",
                "pages": "2",
                "output": "extracted.pdf"
            }),
        )
        .await;
        let extracted = pdf_extract::Document::load_mem(&tools.read_bytes("extracted.pdf").unwrap()).unwrap();
        assert_eq!(extracted.get_pages().len(), 1);

        invoke(
            &tools,
            "pdf_edit",
            serde_json::json!({
                "operation": "rotate",
                "input": "merged.pdf",
                "pages": "1",
                "angle": 90,
                "output": "rotated.pdf"
            }),
        )
        .await;
        let rotated = pdf_extract::Document::load_mem(&tools.read_bytes("rotated.pdf").unwrap()).unwrap();
        let page_id = rotated.get_pages()[&1];
        assert_eq!(
            rotated
                .get_dictionary(page_id)
                .unwrap()
                .get(b"Rotate")
                .and_then(pdf_extract::Object::as_i64)
                .unwrap(),
            90
        );

        invoke(
            &tools,
            "pdf_edit",
            serde_json::json!({
                "operation": "delete",
                "input": "merged.pdf",
                "pages": "1",
                "output": "deleted.pdf"
            }),
        )
        .await;
        let deleted = pdf_extract::Document::load_mem(&tools.read_bytes("deleted.pdf").unwrap()).unwrap();
        assert_eq!(deleted.get_pages().len(), 1);

        make_form(&tools);
        let listed = invoke(
            &tools,
            "pdf_form",
            serde_json::json!({"operation": "list", "path": "form.pdf"}),
        )
        .await;
        assert!(listed.content.contains("\"field_id\": \"name\""), "{}", listed.content);
        assert!(listed.content.contains("\"type\": \"checkbox\""), "{}", listed.content);
        assert!(listed.content.contains("\"type\": \"choice\""), "{}", listed.content);

        invoke(
            &tools,
            "pdf_form",
            serde_json::json!({
                "operation": "fill",
                "path": "form.pdf",
                "output": "filled.pdf",
                "values": {"name": "Ada", "agree": true, "country": "us"}
            }),
        )
        .await;
        let filled = invoke(
            &tools,
            "pdf_form",
            serde_json::json!({"operation": "list", "path": "filled.pdf"}),
        )
        .await;
        assert!(filled.content.contains("\"value\": \"Ada\""), "{}", filled.content);
        assert!(filled.content.contains("\"value\": \"On\""), "{}", filled.content);
        assert!(filled.content.contains("\"value\": \"us\""), "{}", filled.content);
        let rendered = invoke(
            &tools,
            "pdf_render",
            serde_json::json!({"path": "filled.pdf", "output": "filled.png", "dpi": 72}),
        )
        .await;
        assert_eq!(rendered.attachments.len(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires Windows SeCreateSymbolicLinkPrivilege"]
    fn workspace_rejects_symlink_escape() {
        let (root, tools) = tools();
        let outside = root.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.txt"), b"secret").unwrap();
        let link = tools.workspace().join("link");
        std::os::windows::fs::symlink_dir(&outside, &link).unwrap();
        assert!(tools.resolve_existing("link/secret.txt").is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
