use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use serde_json::json;

use super::{arguments, NativeTools, ToolError, MAX_FILE_BYTES};

const MAX_PATCH_BYTES: usize = 262_144;
const MAX_OPERATIONS: usize = 64;

pub(super) fn owns_tool(name: &str) -> bool {
    name == "apply_patch"
}

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![ToolDefinition {
        name: "apply_patch".into(),
        description: "Create, update, delete, or move UTF-8 workspace text files with one atomic-preflight patch. Starts with *** Begin Patch and ends with *** End Patch. Update hunks use @@ with space-prefixed context, + additions, and - removals; *** End of File anchors a hunk to EOF. Delete and move operations require explicit user approval. No operation is committed if parsing, matching, validation, or approval fails.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "input": {
                    "type": "string",
                    "description": "Patch text using *** Add File:, *** Update File:, optional *** Move to:, and *** Delete File:. Paths are workspace-relative or canonical paths inside the workspace."
                }
            },
            "required": ["input"],
            "additionalProperties": false
        }),
    }]
}

pub(super) async fn call(tools: NativeTools, call: &ToolCall) -> Result<ToolOutput, ToolError> {
    let value = arguments(call)?;
    let input = value
        .get("input")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| ToolError::new("missing string argument 'input'"))?;
    if input.len() > MAX_PATCH_BYTES {
        return Err(ToolError::new(format!(
            "patch input exceeds the {MAX_PATCH_BYTES} byte limit"
        )));
    }
    let parsed = parse_patch(input)?;
    let plan = preflight(&tools, &parsed)?;
    let approval_paths: Vec<PathBuf> = plan
        .operations
        .iter()
        .filter(|operation| operation.requires_approval)
        .map(|operation| operation.source_path.clone())
        .collect();
    tools.approve_file_deletions(&approval_paths).await?;
    let message = commit(&tools, &plan)?;
    Ok(ToolOutput::text(message))
}

#[derive(Debug)]
struct ParsedOperation {
    path: String,
    kind: ParsedKind,
}

#[derive(Debug)]
enum ParsedKind {
    Add(Vec<String>),
    Update {
        move_to: Option<String>,
        hunks: Vec<Hunk>,
    },
    Delete,
}

#[derive(Debug)]
struct Hunk {
    header_context: String,
    lines: Vec<HunkLine>,
    end_of_file: bool,
}

#[derive(Debug)]
enum HunkLine {
    Context(String),
    Add(String),
    Remove(String),
}

#[derive(Debug)]
struct Plan {
    operations: Vec<PlannedOperation>,
}

#[derive(Debug, Clone, Copy)]
enum CommitKind {
    Add,
    Update,
    Delete,
    Move,
}

#[derive(Debug)]
struct PlannedOperation {
    kind: CommitKind,
    source: String,
    source_path: PathBuf,
    destination: Option<String>,
    content: Vec<u8>,
    permissions: Option<fs::Permissions>,
    requires_approval: bool,
    description: String,
}

fn parse_patch(input: &str) -> Result<Vec<ParsedOperation>, ToolError> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    if lines.first() != Some(&"*** Begin Patch") {
        return Err(ToolError::new("patch must start with '*** Begin Patch'"));
    }
    let mut operations = Vec::new();
    let mut index = 1;
    let mut ended = false;
    while index < lines.len() {
        let line = lines[index];
        if line == "*** End Patch" {
            ended = true;
            index += 1;
            break;
        }
        if line.is_empty() {
            index += 1;
            continue;
        }
        if let Some(path) = marker_path(line, "*** Add File:")? {
            index += 1;
            let mut added = Vec::new();
            while index < lines.len()
                && lines[index] != "*** End Patch"
                && !is_operation_marker(lines[index])
            {
                let content = lines[index].strip_prefix('+').ok_or_else(|| {
                    ToolError::new(format!(
                        "Add File lines must start with '+'; got '{}'",
                        lines[index]
                    ))
                })?;
                added.push(content.to_string());
                index += 1;
            }
            operations.push(ParsedOperation {
                path,
                kind: ParsedKind::Add(added),
            });
        } else if let Some(path) = marker_path(line, "*** Delete File:")? {
            index += 1;
            operations.push(ParsedOperation {
                path,
                kind: ParsedKind::Delete,
            });
        } else if let Some(path) = marker_path(line, "*** Update File:")? {
            index += 1;
            let mut move_to = None;
            if index < lines.len() {
                if let Some(destination) = marker_path(lines[index], "*** Move to:")? {
                    move_to = Some(destination);
                    index += 1;
                }
            }
            let mut hunks = Vec::new();
            while index < lines.len()
                && lines[index] != "*** End Patch"
                && !is_operation_marker(lines[index])
            {
                if !lines[index].starts_with("@@") {
                    return Err(ToolError::new(format!(
                        "expected an @@ hunk in Update File '{}'; got '{}'",
                        path, lines[index]
                    )));
                }
                let header_context = lines[index].trim_start_matches('@').trim().to_string();
                index += 1;
                let mut hunk_lines = Vec::new();
                let mut end_of_file = false;
                while index < lines.len()
                    && lines[index] != "*** End Patch"
                    && !is_operation_marker(lines[index])
                    && !lines[index].starts_with("@@")
                {
                    if lines[index] == "*** End of File" {
                        end_of_file = true;
                        index += 1;
                        break;
                    }
                    let hunk_line = lines[index];
                    if let Some(content) = hunk_line.strip_prefix(' ') {
                        hunk_lines.push(HunkLine::Context(content.to_string()));
                    } else if let Some(content) = hunk_line.strip_prefix('+') {
                        hunk_lines.push(HunkLine::Add(content.to_string()));
                    } else if let Some(content) = hunk_line.strip_prefix('-') {
                        hunk_lines.push(HunkLine::Remove(content.to_string()));
                    } else {
                        return Err(ToolError::new(format!(
                            "invalid hunk line '{}'; expected space, '+', or '-' prefix",
                            hunk_line
                        )));
                    }
                    index += 1;
                }
                if hunk_lines.is_empty() {
                    return Err(ToolError::new("empty @@ hunks are not supported"));
                }
                hunks.push(Hunk {
                    header_context,
                    lines: hunk_lines,
                    end_of_file,
                });
            }
            if hunks.is_empty() && move_to.is_none() {
                return Err(ToolError::new(format!(
                    "Update File '{}' needs at least one hunk or a move destination",
                    path
                )));
            }
            operations.push(ParsedOperation {
                path,
                kind: ParsedKind::Update { move_to, hunks },
            });
        } else {
            return Err(ToolError::new(format!(
                "unsupported or misplaced patch line '{}'",
                line
            )));
        }
        if operations.len() > MAX_OPERATIONS {
            return Err(ToolError::new(format!(
                "patch exceeds the {MAX_OPERATIONS} operation limit"
            )));
        }
    }
    if !ended {
        return Err(ToolError::new("patch must end with '*** End Patch'"));
    }
    if lines[index..].iter().any(|line| !line.is_empty()) {
        return Err(ToolError::new("unexpected content after '*** End Patch'"));
    }
    if operations.is_empty() {
        return Err(ToolError::new("patch contains no file operations"));
    }
    Ok(operations)
}

fn marker_path(line: &str, marker: &str) -> Result<Option<String>, ToolError> {
    let Some(remainder) = line.strip_prefix(marker) else {
        return Ok(None);
    };
    let path = remainder.trim();
    if path.is_empty() {
        return Err(ToolError::new(format!("'{marker}' requires a path")));
    }
    Ok(Some(path.to_string()))
}

fn is_operation_marker(line: &str) -> bool {
    line.starts_with("*** Add File:")
        || line.starts_with("*** Update File:")
        || line.starts_with("*** Delete File:")
}

fn preflight(tools: &NativeTools, parsed: &[ParsedOperation]) -> Result<Plan, ToolError> {
    let mut declared = HashSet::<String>::new();
    for operation in parsed {
        if !declared.insert(operation.path.clone()) {
            return Err(ToolError::new(format!(
                "path '{}' is used by more than one operation",
                operation.path
            )));
        }
        if let ParsedKind::Update {
            move_to: Some(destination),
            ..
        } = &operation.kind
        {
            if !declared.insert(destination.clone()) {
                return Err(ToolError::new(format!(
                    "path '{}' is used by more than one operation",
                    destination
                )));
            }
        }
    }
    let mut operations = Vec::with_capacity(parsed.len());
    let mut touched = HashSet::<PathBuf>::new();
    for operation in parsed {
        match &operation.kind {
            ParsedKind::Add(added) => {
                let path = destination_path(tools, &operation.path)?;
                claim_path(&mut touched, &path)?;
                let mut content = added.join("\n");
                if !added.is_empty() {
                    content.push('\n');
                }
                operations.push(PlannedOperation {
                    kind: CommitKind::Add,
                    source: operation.path.clone(),
                    source_path: path,
                    destination: None,
                    content: content.into_bytes(),
                    permissions: None,
                    requires_approval: false,
                    description: format!("add '{}'", operation.path),
                });
            }
            ParsedKind::Delete => {
                let path = tools.resolve_regular_file(&operation.path)?;
                claim_path(&mut touched, &path)?;
                operations.push(PlannedOperation {
                    kind: CommitKind::Delete,
                    source: operation.path.clone(),
                    source_path: path,
                    destination: None,
                    content: Vec::new(),
                    permissions: None,
                    requires_approval: true,
                    description: format!("delete '{}'", operation.path),
                });
            }
            ParsedKind::Update { move_to, hunks } => {
                let source_path = tools.resolve_regular_file(&operation.path)?;
                claim_path(&mut touched, &source_path)?;
                let destination_path = move_to
                    .as_deref()
                    .map(|destination| destination_path(tools, destination))
                    .transpose()?;
                if let Some(destination) = &destination_path {
                    claim_path(&mut touched, destination)?;
                }
                let bytes = fs::read(&source_path).map_err(|error| {
                    ToolError::new(format!("could not read '{}': {error}", source_path.display()))
                })?;
                if bytes.len() as u64 > MAX_FILE_BYTES {
                    return Err(ToolError::new("file exceeds the native-tool limit"));
                }
                let text = String::from_utf8(bytes.clone()).map_err(|_| {
                    ToolError::new(format!("'{}' is not valid UTF-8 text", operation.path))
                })?;
                let content = if hunks.is_empty() {
                    bytes
                } else {
                    update_text(&text, hunks)?.into_bytes()
                };
                let permissions = if move_to.is_some() {
                    Some(
                        fs::metadata(&source_path)
                            .map_err(|error| ToolError::new(format!("could not inspect file permissions: {error}")))?
                            .permissions(),
                    )
                } else {
                    None
                };
                operations.push(PlannedOperation {
                    kind: if move_to.is_some() {
                        CommitKind::Move
                    } else {
                        CommitKind::Update
                    },
                    source: operation.path.clone(),
                    source_path,
                    destination: move_to.clone(),
                    content,
                    permissions,
                    requires_approval: move_to.is_some(),
                    description: if let Some(destination) = move_to {
                        format!("update and move '{}' to '{}'", operation.path, destination)
                    } else {
                        format!("update '{}'", operation.path)
                    },
                });
            }
        }
    }
    Ok(Plan { operations })
}

fn claim_path(touched: &mut HashSet<PathBuf>, path: &Path) -> Result<(), ToolError> {
    if !touched.insert(path.to_path_buf()) {
        return Err(ToolError::new(format!(
            "path '{}' is used by more than one operation; duplicate sources and destinations are rejected",
            path.display()
        )));
    }
    Ok(())
}

fn destination_path(tools: &NativeTools, source: &str) -> Result<PathBuf, ToolError> {
    let candidate = tools.resolve_lexical(source)?;
    if candidate == tools.workspace() {
        return Err(ToolError::new("the workspace root is not a file destination"));
    }
    match fs::symlink_metadata(&candidate) {
        Ok(_) => {
            return Err(ToolError::new(format!(
                "destination already exists: '{}'",
                candidate.display()
            )))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => {
            return Err(ToolError::new(format!(
                "could not inspect destination '{}': {error}",
                candidate.display()
            )))
        }
    }
    let parent = candidate.parent().ok_or_else(|| {
        ToolError::new(format!("'{}' has no parent directory", candidate.display()))
    })?;
    let mut ancestor = parent;
    while !ancestor.exists() {
        ancestor = ancestor.parent().ok_or_else(|| {
            ToolError::new("could not find an existing destination parent")
        })?;
    }
    let metadata = fs::metadata(ancestor).map_err(|error| {
        ToolError::new(format!("could not inspect destination parent: {error}"))
    })?;
    if !metadata.is_dir() {
        return Err(ToolError::new("destination parent is not a directory"));
    }
    let canonical = fs::canonicalize(ancestor).map_err(|error| {
        ToolError::new(format!("could not resolve destination parent: {error}"))
    })?;
    tools.ensure_within_workspace(&canonical)?;
    Ok(candidate)
}

fn update_text(text: &str, hunks: &[Hunk]) -> Result<String, ToolError> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let (mut lines, trailing_newline) = split_lines(&normalized);
    for (hunk_index, hunk) in hunks.iter().enumerate() {
        let old: Vec<&str> = hunk
            .lines
            .iter()
            .filter_map(|line| match line {
                HunkLine::Context(content) | HunkLine::Remove(content) => Some(content.as_str()),
                HunkLine::Add(_) => None,
            })
            .collect();
        let new: Vec<String> = hunk
            .lines
            .iter()
            .filter_map(|line| match line {
                HunkLine::Context(content) | HunkLine::Add(content) => Some(content.clone()),
                HunkLine::Remove(_) => None,
            })
            .collect();
        let mut candidates = Vec::new();
        if old.is_empty() {
            if hunk.end_of_file {
                candidates.push(lines.len());
            } else if lines.is_empty() {
                candidates.push(0);
            } else {
                return Err(ToolError::new(format!(
                    "hunk {} adds lines without context; use context or *** End of File",
                    hunk_index + 1
                )));
            }
        } else if old.len() <= lines.len() {
            for start in 0..=lines.len() - old.len() {
                if lines[start..start + old.len()]
                    .iter()
                    .map(String::as_str)
                    .eq(old.iter().copied())
                {
                    if !hunk.end_of_file || start + old.len() == lines.len() {
                        candidates.push(start);
                    }
                }
            }
        }
        if candidates.len() != 1 {
            return Err(ToolError::new(format!(
                "hunk {} must match exactly once{}; found {} matches",
                hunk_index + 1,
                if hunk.end_of_file { " at EOF" } else { "" },
                candidates.len()
            )));
        }
        let start = candidates[0];
        if !hunk.header_context.is_empty()
            && !lines[..start]
                .iter()
                .any(|line| line == &hunk.header_context)
        {
            return Err(ToolError::new(format!(
                "hunk {} header context '{}' does not occur before its match",
                hunk_index + 1,
                hunk.header_context
            )));
        }
        lines.splice(start..start + old.len(), new);
    }
    let crlf_count = text.matches("\r\n").count();
    let lf_count = text.matches('\n').count().saturating_sub(crlf_count);
    let newline = if crlf_count > lf_count { "\r\n" } else { "\n" };
    Ok(join_lines(&lines, trailing_newline, newline))
}

fn split_lines(normalized: &str) -> (Vec<String>, bool) {
    if normalized.is_empty() {
        return (Vec::new(), false);
    }
    let trailing_newline = normalized.ends_with('\n');
    let body = normalized.strip_suffix('\n').unwrap_or(normalized);
    (
        body.split('\n').map(str::to_string).collect(),
        trailing_newline,
    )
}

fn join_lines(lines: &[String], trailing_newline: bool, newline: &str) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut output = lines.join(newline);
    if trailing_newline {
        output.push_str(newline);
    }
    output
}

fn commit(tools: &NativeTools, plan: &Plan) -> Result<String, ToolError> {
    let mut completed = Vec::new();
    for operation in &plan.operations {
        let result = match operation.kind {
            CommitKind::Add => tools.create_bytes(&operation.source, &operation.content),
            CommitKind::Update => tools.write_bytes(&operation.source, &operation.content),
            CommitKind::Delete => tools.delete_file(&operation.source),
            CommitKind::Move => {
                let destination = operation.destination.as_deref().expect("checked destination");
                tools
                    .create_bytes(destination, &operation.content)
                    .and_then(|path| {
                        if let Some(permissions) = &operation.permissions {
                            fs::set_permissions(&path, permissions.clone()).map_err(|error| {
                                ToolError::new(format!("could not preserve file permissions: {error}"))
                            })?;
                        }
                        tools.delete_file(&operation.source)
                    })
            }
        };
        if let Err(error) = result {
            return Err(ToolError::new(format!(
                "patch commit stopped at '{}': {}. Completed operations: {}. Later operations were not attempted; no automatic rollback was attempted.",
                operation.description,
                error,
                if completed.is_empty() {
                    "none".to_string()
                } else {
                    completed.join(", ")
                }
            )));
        }
        completed.push(operation.description.clone());
    }
    Ok(format!(
        "Applied patch completely: {}.",
        completed.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use uuid::Uuid;

    use crate::approval::{ApprovalBroker, ApprovalKind};

    use super::*;

    fn invocation(input: &str) -> ToolCall {
        ToolCall {
            id: "patch-test".into(),
            name: "apply_patch".into(),
            arguments: json!({ "input": input }).to_string(),
        }
    }

    #[tokio::test]
    async fn add_and_update_need_no_file_mutation_approval() {
        let temp = tempfile::tempdir().unwrap();
        let tools = NativeTools::new(temp.path().to_path_buf()).unwrap();
        let output = call(
            tools.clone(),
            &invocation(
                "*** Begin Patch\n*** Add File: note.txt\n+alpha\n+beta\n*** Update File: note.txt\n@@\n-alpha\n+gamma\n*** End Patch",
            ),
        )
        .await;
        // Duplicate source paths are rejected before the add can commit.
        assert!(output.unwrap_err().to_string().contains("more than one operation"));
        assert!(!temp.path().join("note.txt").exists());

        let output = call(
            tools.clone(),
            &invocation(
                "*** Begin Patch\n*** Add File: note.txt\n+alpha\n+beta\n*** End Patch",
            ),
        )
        .await
        .unwrap();
        assert!(output.content.contains("Applied patch completely"));
        call(
            tools.clone(),
            &invocation(
                "*** Begin Patch\n*** Update File: note.txt\n@@\n-alpha\n+gamma\n*** End Patch",
            ),
        )
        .await
        .unwrap();
        assert_eq!(fs::read_to_string(temp.path().join("note.txt")).unwrap(), "gamma\nbeta\n");
    }

    #[tokio::test]
    async fn validation_and_missing_approval_leave_every_file_untouched() {
        let temp = tempfile::tempdir().unwrap();
        let tools = NativeTools::new(temp.path().to_path_buf()).unwrap();
        fs::write(temp.path().join("delete.txt"), "keep").unwrap();
        let error = call(
            tools.clone(),
            &invocation(
                "*** Begin Patch\n*** Add File: new.txt\n+new\n*** Delete File: delete.txt\n*** End Patch",
            ),
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("explicit user approval"));
        assert!(!temp.path().join("new.txt").exists());
        assert_eq!(fs::read_to_string(temp.path().join("delete.txt")).unwrap(), "keep");

        let error = call(
            tools.clone(),
            &invocation(
                "*** Begin Patch\n*** Add File: other.txt\n+other\n*** Update File: delete.txt\n@@\n-not-present\n+changed\n*** End Patch",
            ),
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("found 0 matches"));
        assert!(!temp.path().join("other.txt").exists());
        assert_eq!(fs::read_to_string(temp.path().join("delete.txt")).unwrap(), "keep");
    }

    #[tokio::test]
    async fn move_and_delete_use_one_explicit_approval() {
        let temp = tempfile::tempdir().unwrap();
        let tools = NativeTools::new(temp.path().to_path_buf()).unwrap();
        fs::write(temp.path().join("source.txt"), "alpha\nbeta\n").unwrap();
        fs::write(temp.path().join("delete.txt"), "delete").unwrap();
        let broker = Arc::new(ApprovalBroker::new());
        let tools = tools.with_approval(broker.clone(), Uuid::new_v4(), Uuid::new_v4());
        let waiter = {
            let tools = tools.clone();
            tokio::spawn(async move {
                call(
                    tools,
                    &invocation(
                        "*** Begin Patch\n*** Update File: source.txt\n*** Move to: moved.txt\n@@\n-alpha\n+gamma\n*** Delete File: delete.txt\n*** End Patch",
                    ),
                )
                .await
            })
        };
        let request = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Some(request) = broker.try_recv() {
                    break request;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(request.kind(), ApprovalKind::FileMutation);
        assert!(request.detail().contains("source.txt"));
        assert!(request.detail().contains("delete.txt"));
        assert!(request.respond(true));
        waiter.await.unwrap().unwrap();
        assert!(!temp.path().join("source.txt").exists());
        assert!(!temp.path().join("delete.txt").exists());
        assert_eq!(fs::read_to_string(temp.path().join("moved.txt")).unwrap(), "gamma\nbeta\n");
    }

    #[test]
    fn eof_anchor_crlf_and_operation_limits_are_enforced() {
        let hunk = Hunk {
            header_context: String::new(),
            lines: vec![HunkLine::Remove("beta".into()), HunkLine::Add("gamma".into())],
            end_of_file: true,
        };
        assert_eq!(update_text("alpha\r\nbeta\r\n", &[hunk]).unwrap(), "alpha\r\ngamma\r\n");
        let eof = Hunk {
            header_context: String::new(),
            lines: vec![HunkLine::Remove("alpha".into())],
            end_of_file: true,
        };
        assert!(update_text("alpha\nbeta\n", &[eof]).unwrap_err().to_string().contains("at EOF"));

        let mut input = String::from("*** Begin Patch\n");
        for index in 0..65 {
            input.push_str(&format!("*** Add File: f{index}.txt\n+x\n"));
        }
        input.push_str("*** End Patch");
        assert!(parse_patch(&input).unwrap_err().to_string().contains("operation limit"));
    }
}
