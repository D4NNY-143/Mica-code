use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use mica_domain::chat::{MessageAttachment, ToolCall, ToolDefinition, ToolOutput};
use regex::{Regex, RegexBuilder};
use serde_json::{Value, json};

use super::{NativeTools, ToolError, arguments, limit_text, required_string};

const FILE_TOOLS: &[&str] = &["read", "write", "edit", "read_image", "glob", "grep"];
const MAX_WALK_ENTRIES: usize = 20_000;
const MAX_SEARCH_FILES: usize = 5_000;

pub(super) fn owns_tool(name: &str) -> bool {
    FILE_TOOLS.contains(&name)
}

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "read".into(),
            description: "[native Rust] Read a UTF-8 text file inside the Mica workspace with zero-based line offset and bounded line limit.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "offset": {"type": "integer", "minimum": 0, "default": 0},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 2000, "default": 400}
                },
                "required": ["path"]
            }),
        },
        ToolDefinition {
            name: "write".into(),
            description: "[native Rust] Atomically create a new UTF-8 file inside the Mica workspace. Existing files require overwrite=true; prefer edit for changes.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "content": {"type": "string"},
                    "overwrite": {"type": "boolean", "default": false}
                },
                "required": ["path", "content"]
            }),
        },
        ToolDefinition {
            name: "edit".into(),
            description: "[native Rust] Replace an exact unique string in a workspace file after reading it. Set replace_all=true only for intentional repeated replacements.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "old_string": {"type": "string"},
                    "new_string": {"type": "string"},
                    "replace_all": {"type": "boolean", "default": false}
                },
                "required": ["path", "old_string", "new_string"]
            }),
        },
        ToolDefinition {
            name: "read_image".into(),
            description: "[native Rust] Read a PNG, JPEG, GIF or WebP image from the Mica workspace and return it as a multimodal attachment.".into(),
            parameters: json!({
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "required": ["path"]
            }),
        },
        ToolDefinition {
            name: "glob".into(),
            description: "[native Rust] Find workspace files with *, ** and ? patterns. Symlinks and .git are skipped; results are bounded.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string"},
                    "path": {"type": "string", "description": "Optional workspace subdirectory"}
                },
                "required": ["pattern"]
            }),
        },
        ToolDefinition {
            name: "grep".into(),
            description: "[native Rust] Search UTF-8 workspace files with a Rust regular expression. Symlinks, binary files and .git are skipped.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string"},
                    "path": {"type": "string"},
                    "glob": {"type": "string", "description": "Optional file-name filter such as '*.rs'"},
                    "case_sensitive": {"type": "boolean", "default": true},
                    "max_results": {"type": "integer", "minimum": 1, "maximum": 500, "default": 100}
                },
                "required": ["pattern"]
            }),
        },
    ]
}

pub(super) async fn call(
    tools: NativeTools,
    call: &ToolCall,
) -> Result<ToolOutput, ToolError> {
    let arguments = arguments(call)?;
    match call.name.as_str() {
        "read" => read_file(&tools, &arguments),
        "write" => write_file(&tools, &arguments),
        "edit" => edit_file(&tools, &arguments),
        "read_image" => read_image(&tools, &arguments),
        "glob" => {
            let worker = tools.clone();
            tokio::task::spawn_blocking(move || glob_files(&worker, &arguments))
                .await
                .map_err(|error| ToolError::new(format!("native glob worker failed: {error}")))?
        }
        "grep" => {
            let worker = tools.clone();
            tokio::task::spawn_blocking(move || grep_files(&worker, &arguments))
                .await
                .map_err(|error| ToolError::new(format!("native grep worker failed: {error}")))?
        }
        _ => Err(ToolError::new(format!("unknown file tool '{}'", call.name))),
    }
}

fn read_file(tools: &NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let path = required_string(arguments, "path")?;
    let offset = optional_usize(arguments, "offset", 0, 1_000_000)?;
    let limit = optional_usize(arguments, "limit", 400, 2_000)?;
    if limit == 0 {
        return Err(ToolError::new("'limit' must be at least 1"));
    }
    let bytes = tools.read_bytes(&path)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| ToolError::new(format!("'{path}' is not UTF-8; use read_image for images")))?;
    let lines = text.lines().collect::<Vec<_>>();
    let mut output = String::new();
    for (index, line) in lines
        .iter()
        .enumerate()
        .skip(offset)
        .take(limit)
    {
        output.push_str(&format!("{:>6} | {}\n", index + 1, line));
    }
    if offset >= lines.len() {
        output.push_str("[offset is past end of file]\n");
    }
    if offset + limit < lines.len() {
        output.push_str(&format!("[{} more lines]\n", lines.len() - offset - limit));
    }
    Ok(ToolOutput::text(limit_text(output)))
}

fn write_file(tools: &NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let path = required_string(arguments, "path")?;
    let content = arguments
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::new("missing string argument 'content'"))?;
    let overwrite = arguments
        .get("overwrite")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if tools.resolve_existing(&path).is_ok() && !overwrite {
        return Err(ToolError::new(format!(
            "'{path}' already exists; use edit or set overwrite=true"
        )));
    }
    let written = tools.write_bytes(&path, content.as_bytes())?;
    Ok(ToolOutput::text(format!(
        "Wrote {} bytes to {}",
        content.len(),
        written.display()
    )))
}

fn edit_file(tools: &NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let path = required_string(arguments, "path")?;
    let old = required_string(arguments, "old_string")?;
    let new = arguments
        .get("new_string")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::new("missing string argument 'new_string'"))?;
    let replace_all = arguments
        .get("replace_all")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let bytes = tools.read_bytes(&path)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| ToolError::new(format!("'{path}' is not UTF-8")))?;
    let occurrences = text.match_indices(&old).count();
    if occurrences == 0 {
        return Err(ToolError::new(format!("old_string was not found in '{path}'")));
    }
    if occurrences > 1 && !replace_all {
        return Err(ToolError::new(format!(
            "old_string occurs {occurrences} times; provide more context or set replace_all=true"
        )));
    }
    let updated = if replace_all {
        text.replace(&old, new)
    } else {
        text.replacen(&old, new, 1)
    };
    tools.write_bytes(&path, updated.as_bytes())?;
    Ok(ToolOutput::text(format!(
        "Replaced {occurrences} occurrence(s) in {}",
        tools.resolve_existing(&path)?.display()
    )))
}

fn read_image(tools: &NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let path = required_string(arguments, "path")?;
    let bytes = tools.read_bytes(&path)?;
    let mime_type = image_mime(&bytes).ok_or_else(|| {
        ToolError::new("unsupported image; expected PNG, JPEG, GIF or WebP bytes")
    })?;
    let encoded = BASE64.encode(&bytes);
    if encoded.len() > super::MAX_ATTACHMENT_ENCODED_BYTES {
        return Err(ToolError::new(format!(
            "image exceeds the {} byte attachment limit",
            super::MAX_ATTACHMENT_ENCODED_BYTES
        )));
    }
    let resolved = tools.resolve_existing(&path)?;
    Ok(ToolOutput::text(format!(
        "Image: {} ({} bytes, {mime_type})",
        resolved.display(),
        bytes.len()
    ))
    .with_attachment(MessageAttachment::new(
        mime_type,
        encoded,
        resolved
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
    )))
}

fn glob_files(tools: &NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let pattern = required_string(arguments, "pattern")?;
    let root = search_root(tools, arguments)?;
    let matcher = glob_matcher(&pattern)?;
    let files = walk_files(&root)?;
    let mut matches = files
        .iter()
        .filter(|path| {
            path.strip_prefix(&root)
                .ok()
                .map(|relative| matcher.is_match(&relative.to_string_lossy().replace('\\', "/")))
                .unwrap_or(false)
        })
        .take(200)
        .map(|path| {
            path.strip_prefix(tools.workspace())
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect::<Vec<_>>();
    matches.sort();
    Ok(ToolOutput::text(if matches.is_empty() {
        "No matching files.".into()
    } else {
        format!("{}\n{}", matches.len(), matches.join("\n"))
    }))
}

fn grep_files(tools: &NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let pattern = required_string(arguments, "pattern")?;
    let root = search_root(tools, arguments)?;
    let case_sensitive = arguments
        .get("case_sensitive")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let max_results = optional_usize(arguments, "max_results", 100, 500)?;
    if max_results == 0 {
        return Err(ToolError::new("'max_results' must be at least 1"));
    }
    let expression = RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .size_limit(1024 * 1024)
        .dfa_size_limit(1024 * 1024)
        .build()
        .map_err(|error| ToolError::new(format!("invalid regular expression: {error}")))?;
    let file_filter = arguments
        .get("glob")
        .and_then(Value::as_str)
        .map(glob_matcher)
        .transpose()?;
    let files = walk_files(&root)?;
    let mut output = String::new();
    let mut results = 0usize;
    let mut scanned = 0usize;
    let mut skipped_binary = 0usize;
    for path in files.iter().take(MAX_SEARCH_FILES) {
        if file_filter.as_ref().is_some_and(|filter| {
            !filter.is_match(
                &path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .replace('\\', "/"),
            )
        }) {
            continue;
        }
        scanned += 1;
        let Ok(bytes) = tools.read_bytes(&path.to_string_lossy()) else {
            continue;
        };
        if bytes.contains(&0) {
            skipped_binary += 1;
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            skipped_binary += 1;
            continue;
        };
        for (line_index, line) in text.lines().enumerate() {
            if expression.is_match(line) {
                let relative = path
                    .strip_prefix(tools.workspace())
                    .unwrap_or(path)
                    .to_string_lossy()
                    .replace('\\', "/");
                output.push_str(&format!("{}:{}: {}\n", relative, line_index + 1, line));
                results += 1;
                if results >= max_results {
                    break;
                }
            }
        }
        if results >= max_results {
            break;
        }
    }
    output.push_str(&format!(
        "[{} match(es), {} file(s) scanned, {} binary file(s) skipped{}]\n",
        results,
        scanned,
        skipped_binary,
        if results >= max_results {
            ", result limit reached"
        } else {
            ""
        }
    ));
    Ok(ToolOutput::text(limit_text(output)))
}

fn search_root(tools: &NativeTools, arguments: &Value) -> Result<PathBuf, ToolError> {
    let root = match arguments.get("path").and_then(Value::as_str) {
        Some(path) if !path.trim().is_empty() => tools.resolve_existing(path)?,
        _ => tools.workspace().to_path_buf(),
    };
    if root.is_file() {
        return Ok(root);
    }
    if !root.is_dir() {
        return Err(ToolError::new(format!(
            "'{}' is not a file or directory",
            root.display()
        )));
    }
    Ok(root)
}

fn walk_files(root: &Path) -> Result<Vec<PathBuf>, ToolError> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    let mut visited = 0usize;
    while let Some(path) = pending.pop() {
        visited += 1;
        if visited > MAX_WALK_ENTRIES {
            return Err(ToolError::new(format!(
                "search exceeded {MAX_WALK_ENTRIES} directory entries"
            )));
        }
        let metadata = std::fs::symlink_metadata(&path)
            .map_err(|error| ToolError::new(format!("could not inspect '{}': {error}", path.display())))?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_file() {
            files.push(path);
            continue;
        }
        if !metadata.is_dir() {
            continue;
        }
        if path != root && path.file_name().is_some_and(|name| name == ".git") {
            continue;
        }
        for entry in std::fs::read_dir(&path)
            .map_err(|error| ToolError::new(format!("could not list '{}': {error}", path.display())))?
        {
            pending.push(
                entry
                    .map_err(|error| ToolError::new(format!("could not list directory: {error}")))?
                    .path(),
            );
        }
    }
    Ok(files)
}

fn glob_matcher(pattern: &str) -> Result<Regex, ToolError> {
    let pattern = pattern.replace('\\', "/");
    let pattern = pattern.strip_prefix("./").unwrap_or(&pattern);
    let mut expression = String::from("^");
    let mut characters = pattern.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '*' if characters.peek() == Some(&'*') => {
                characters.next();
                expression.push_str(".*");
            }
            '*' => expression.push_str("[^/]*"),
            '?' => expression.push_str("[^/]"),
            other => expression.push_str(&regex::escape(&other.to_string())),
        }
    }
    expression.push('$');
    Regex::new(&expression)
        .map_err(|error| ToolError::new(format!("invalid glob pattern: {error}")))
}

fn optional_usize(
    arguments: &Value,
    name: &str,
    default: usize,
    maximum: usize,
) -> Result<usize, ToolError> {
    match arguments.get(name) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => {
            let parsed = value
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .ok_or_else(|| ToolError::new(format!("'{name}' must be a non-negative integer")))?;
            if parsed > maximum {
                return Err(ToolError::new(format!("'{name}' must not exceed {maximum}")));
            }
            Ok(parsed)
        }
    }
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> (PathBuf, NativeTools) {
        let root = std::env::temp_dir().join(format!("mica-files-{}", uuid::Uuid::new_v4()));
        let tools = NativeTools::new(root.clone()).unwrap();
        (root, tools)
    }

    #[test]
    fn edit_requires_a_unique_match() {
        let (root, tools) = tools();
        tools.write_bytes("file.txt", b"one two one").unwrap();
        let error = edit_file(&tools, &json!({
            "path": "file.txt",
            "old_string": "one",
            "new_string": "1"
        }))
        .unwrap_err();
        assert!(error.0.contains("2 times"));
        let output = edit_file(&tools, &json!({
            "path": "file.txt",
            "old_string": "one",
            "new_string": "1",
            "replace_all": true
        }))
        .unwrap();
        assert!(output.content.contains("2 occurrence"));
        assert_eq!(tools.read_bytes("file.txt").unwrap(), b"1 two 1");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn glob_and_grep_are_native_and_bounded() {
        let (root, tools) = tools();
        tools.write_bytes("src/lib.rs", b"fn main() {}\n// needle\n").unwrap();
        tools.write_bytes("src/other.txt", b"needle\n").unwrap();
        let glob = glob_files(&tools, &json!({"pattern": "**/*.rs"})).unwrap();
        assert!(glob.content.contains("src/lib.rs"));
        let grep = grep_files(&tools, &json!({"pattern": "needle", "glob": "*.rs"})).unwrap();
        assert!(grep.content.contains("src/lib.rs:2"), "{}", grep.content);
        assert!(!grep.content.contains("other.txt:1"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn image_detection_checks_magic_bytes() {
        assert_eq!(image_mime(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(image_mime(b"not an image"), None);
    }
}
