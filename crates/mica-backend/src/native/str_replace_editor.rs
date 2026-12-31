use std::fs;
use std::path::{Path, PathBuf};

use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use serde_json::{json, Map, Value};

use super::{arguments, NativeTools, ToolError, MAX_OUTPUT_BYTES};

const MAX_DIRECTORY_ENTRIES: usize = 512;
const CLIPPED_MARKER: &str = "\n<response clipped>";

pub(super) fn owns_tool(name: &str) -> bool {
    name == "str_replace_editor"
}

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![ToolDefinition {
        name: "str_replace_editor".to_string(),
        description: "View, create, uniquely replace text in, or insert text into workspace files. Paths are workspace-relative or canonical paths inside the workspace. Directory views list non-hidden entries up to two levels. view_range is 1-based; [start, -1] reads through EOF. insert_line 0 inserts at the beginning; a positive line inserts after that line.".to_string(),
        parameters: json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "enum": ["view", "create", "str_replace", "insert"]
                },
                "path": { "type": "string" },
                "file_text": {
                    "type": ["string", "null"],
                    "description": "Required for create; may be empty."
                },
                "old_str": {
                    "type": ["string", "null"],
                    "description": "Required and must be unique for str_replace."
                },
                "new_str": {
                    "type": ["string", "null"],
                    "description": "Required for insert. Null or omitted for str_replace means an empty replacement."
                },
                "insert_line": {
                    "type": ["integer", "null"],
                    "minimum": 0
                },
                "view_range": {
                    "type": ["array", "null"],
                    "items": { "type": "integer" },
                    "minItems": 2,
                    "maxItems": 2
                }
            },
            "required": ["command", "path"],
            "additionalProperties": false
        }),
    }]
}

pub(super) async fn call(tools: NativeTools, call: &ToolCall) -> Result<ToolOutput, ToolError> {
    let value = arguments(call)?;
    let object = value.as_object().expect("arguments validates an object");
    let command = required_nonempty(object, "command")?;
    let path = required_nonempty(object, "path")?;
    match command {
        "view" => view(&tools, path, object),
        "create" => create(&tools, path, object),
        "str_replace" => str_replace(&tools, path, object),
        "insert" => insert(&tools, path, object),
        other => Err(ToolError::new(format!(
            "unsupported str_replace_editor command '{other}'"
        ))),
    }
}

fn view(tools: &NativeTools, source: &str, object: &Map<String, Value>) -> Result<ToolOutput, ToolError> {
    let path = tools.resolve_existing(source)?;
    let metadata = fs::metadata(&path)
        .map_err(|error| ToolError::new(format!("could not inspect '{}': {error}", path.display())))?;
    if metadata.is_dir() {
        return Ok(ToolOutput::text(clip(directory_listing(&path)?)));
    }
    if !metadata.is_file() {
        return Err(ToolError::new(format!(
            "'{}' is not a regular file or directory",
            path.display()
        )));
    }
    let text = read_text(tools, source)?;
    let lines: Vec<&str> = text.lines().collect();
    let (start, end) = view_range(object, lines.len())?;
    let mut output = String::new();
    for (index, line) in lines.iter().enumerate().skip(start - 1).take(end - start + 1) {
        output.push_str(&format!("{:>6} | {line}\n", index + 1));
    }
    Ok(ToolOutput::text(clip(output)))
}

fn create(tools: &NativeTools, source: &str, object: &Map<String, Value>) -> Result<ToolOutput, ToolError> {
    let content = required_string(object, "file_text")?;
    let path = tools.create_bytes(source, content.as_bytes())?;
    Ok(ToolOutput::text(format!(
        "Created '{}' ({} bytes).",
        path.display(),
        content.len()
    )))
}

fn str_replace(tools: &NativeTools, source: &str, object: &Map<String, Value>) -> Result<ToolOutput, ToolError> {
    let old = required_nonempty(object, "old_str")?;
    let new = optional_string(object, "new_str")?.unwrap_or("");
    let path = tools.resolve_regular_file(source)?;
    let text = read_text(tools, source)?;
    let matches: Vec<usize> = text.match_indices(old).map(|(index, _)| index).collect();
    if matches.len() != 1 {
        return Err(ToolError::new(format!(
            "old_str must match exactly once; found {} matches",
            matches.len()
        )));
    }
    let index = matches[0];
    let mut updated = String::with_capacity(text.len() + new.len());
    updated.push_str(&text[..index]);
    updated.push_str(new);
    updated.push_str(&text[index + old.len()..]);
    tools.write_bytes(source, updated.as_bytes())?;
    Ok(ToolOutput::text(format!(
        "Replaced one occurrence in '{}'.",
        path.display()
    )))
}

fn insert(tools: &NativeTools, source: &str, object: &Map<String, Value>) -> Result<ToolOutput, ToolError> {
    let addition = required_nonempty(object, "new_str")?;
    let line = object
        .get("insert_line")
        .and_then(Value::as_i64)
        .ok_or_else(|| ToolError::new("insert requires an integer insert_line"))?;
    if line < 0 {
        return Err(ToolError::new("insert_line must be zero or greater"));
    }
    tools.resolve_regular_file(source)?;
    let text = read_text(tools, source)?;
    let updated = insert_at_line(&text, addition, line as usize)?;
    tools.write_bytes(source, updated.as_bytes())?;
    Ok(ToolOutput::text(if line == 0 {
        format!("Inserted at the beginning of '{}'.", source)
    } else {
        format!("Inserted after line {line} in '{}'.", source)
    }))
}

fn insert_at_line(text: &str, addition: &str, line: usize) -> Result<String, ToolError> {
    let line_count = text.lines().count();
    if line > line_count || (text.is_empty() && line != 0) {
        return Err(ToolError::new(format!(
            "insert_line {line} exceeds the file line count {line_count}"
        )));
    }
    let crlf_count = text.matches("\r\n").count();
    let lf_count = text.matches('\n').count().saturating_sub(crlf_count);
    let newline = if crlf_count > lf_count { "\r\n" } else { "\n" };
    let addition = addition
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', newline);
    let byte_index = if line == 0 {
        0
    } else {
        text.split_inclusive('\n')
            .take(line)
            .map(str::len)
            .sum::<usize>()
    };
    let mut updated = String::with_capacity(text.len() + addition.len() + newline.len() * 2);
    updated.push_str(&text[..byte_index]);
    if byte_index > 0 && !text[..byte_index].ends_with('\n') {
        updated.push_str(newline);
    }
    updated.push_str(&addition);
    if byte_index < text.len() && !addition.ends_with('\n') {
        updated.push_str(newline);
    }
    updated.push_str(&text[byte_index..]);
    Ok(updated)
}

fn view_range(object: &Map<String, Value>, line_count: usize) -> Result<(usize, usize), ToolError> {
    let Some(value) = object.get("view_range") else {
        return Ok((1, line_count));
    };
    if value.is_null() {
        return Ok((1, line_count));
    }
    let range = value
        .as_array()
        .ok_or_else(|| ToolError::new("view_range must be an array of two integers"))?;
    if range.len() != 2 {
        return Err(ToolError::new("view_range must contain exactly two integers"));
    }
    let start = range[0]
        .as_i64()
        .ok_or_else(|| ToolError::new("view_range start must be an integer"))?;
    let end = range[1]
        .as_i64()
        .ok_or_else(|| ToolError::new("view_range end must be an integer"))?;
    if start < 1 || (end != -1 && end < start) {
        return Err(ToolError::new(
            "view_range requires start >= 1 and end >= start, or end = -1",
        ));
    }
    if line_count == 0 || start as usize > line_count {
        return Err(ToolError::new(format!(
            "view_range start {start} exceeds the file line count {line_count}"
        )));
    }
    let resolved_end = if end == -1 {
        line_count
    } else {
        (end as usize).min(line_count)
    };
    Ok((start as usize, resolved_end))
}

fn directory_listing(root: &Path) -> Result<String, ToolError> {
    let mut entries = Vec::new();
    let mut clipped = false;
    collect_directory(root, root, 1, &mut entries, &mut clipped)?;
    entries.sort();
    let mut output = entries.join("\n");
    if !output.is_empty() {
        output.push('\n');
    }
    if clipped {
        output.push_str(CLIPPED_MARKER.trim_start_matches('\n'));
    }
    Ok(output)
}

fn collect_directory(
    root: &Path,
    directory: &Path,
    depth: usize,
    entries: &mut Vec<String>,
    clipped: &mut bool,
) -> Result<(), ToolError> {
    let read = fs::read_dir(directory)
        .map_err(|error| ToolError::new(format!("could not list '{}': {error}", directory.display())))?;
    let mut children = Vec::<PathBuf>::new();
    for entry in read {
        let entry = entry.map_err(|error| ToolError::new(format!("could not list directory entry: {error}")))?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        children.push(entry.path());
    }
    children.sort();
    for path in children {
        if entries.len() >= MAX_DIRECTORY_ENTRIES {
            *clipped = true;
            return Ok(());
        }
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| ToolError::new(format!("could not inspect '{}': {error}", path.display())))?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let mut display = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if metadata.is_dir() {
            display.push('/');
        } else if !metadata.is_file() {
            continue;
        }
        entries.push(display);
        if metadata.is_dir() && depth < 2 {
            collect_directory(root, &path, depth + 1, entries, clipped)?;
            if *clipped {
                return Ok(());
            }
        }
    }
    Ok(())
}

fn read_text(tools: &NativeTools, source: &str) -> Result<String, ToolError> {
    let bytes = tools.read_bytes(source)?;
    String::from_utf8(bytes)
        .map_err(|_| ToolError::new(format!("'{}' is not valid UTF-8 text", source)))
}

fn required_nonempty<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a str, ToolError> {
    let value = required_string(object, key)?;
    if value.is_empty() {
        Err(ToolError::new(format!("'{key}' must not be empty")))
    } else {
        Ok(value)
    }
}

fn required_string<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a str, ToolError> {
    optional_string(object, key)?.ok_or_else(|| ToolError::new(format!("missing required string '{key}'")))
}

fn optional_string<'a>(object: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, ToolError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value)),
        Some(_) => Err(ToolError::new(format!("'{key}' must be a string or null"))),
    }
}

fn clip(mut text: String) -> String {
    if text.len() <= MAX_OUTPUT_BYTES {
        return text;
    }
    let mut end = MAX_OUTPUT_BYTES.saturating_sub(CLIPPED_MARKER.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push_str(CLIPPED_MARKER);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invocation(command: &str, path: &str, extra: Value) -> ToolCall {
        let mut object = json!({ "command": command, "path": path });
        object
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        ToolCall {
            id: "editor-test".to_string(),
            name: "str_replace_editor".to_string(),
            arguments: object.to_string(),
        }
    }

    #[tokio::test]
    async fn editor_create_view_replace_and_insert() {
        let temp = tempfile::tempdir().unwrap();
        let tools = NativeTools::new(temp.path().to_path_buf()).unwrap();
        let path = temp.path().canonicalize().unwrap().join("note.txt");
        let path = path.to_string_lossy().to_string();

        call(
            tools.clone(),
            &invocation("create", &path, json!({ "file_text": "alpha\nbeta\n" })),
        )
        .await
        .unwrap();
        let viewed = call(
            tools.clone(),
            &invocation("view", &path, json!({ "view_range": [2, -1] })),
        )
        .await
        .unwrap();
        assert!(viewed.content.contains("2 | beta"));
        assert!(!viewed.content.contains("alpha"));

        call(
            tools.clone(),
            &invocation("str_replace", &path, json!({ "old_str": "beta", "new_str": "gamma" })),
        )
        .await
        .unwrap();
        call(
            tools.clone(),
            &invocation("insert", &path, json!({ "insert_line": 0, "new_str": "zero" })),
        )
        .await
        .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "zero\nalpha\ngamma\n");

        let error = call(
            tools.clone(),
            &invocation("insert", &path, json!({ "insert_line": 99, "new_str": "bad" })),
        )
        .await
        .unwrap_err();
        assert!(error.0.contains("exceeds"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "zero\nalpha\ngamma\n");

        let error = call(
            tools.clone(),
            &invocation("create", &path, json!({ "file_text": "overwrite" })),
        )
        .await
        .unwrap_err();
        assert!(error.0.contains("already exists"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "zero\nalpha\ngamma\n");
    }

    #[tokio::test]
    async fn replacement_must_be_unique_and_null_means_empty() {
        let temp = tempfile::tempdir().unwrap();
        let tools = NativeTools::new(temp.path().to_path_buf()).unwrap();
        fs::write(temp.path().join("repeat.txt"), "one two one").unwrap();
        let error = call(
            tools.clone(),
            &invocation("str_replace", "repeat.txt", json!({ "old_str": "one", "new_str": "x" })),
        )
        .await
        .unwrap_err();
        assert!(error.0.contains("found 2 matches"));
        call(
            tools.clone(),
            &invocation("str_replace", "repeat.txt", json!({ "old_str": " two", "new_str": null })),
        )
        .await
        .unwrap();
        assert_eq!(fs::read_to_string(temp.path().join("repeat.txt")).unwrap(), "one one");
    }

    #[tokio::test]
    async fn directory_view_skips_hidden_entries_and_traversal_is_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let tools = NativeTools::new(temp.path().to_path_buf()).unwrap();
        fs::write(temp.path().join("visible.txt"), "ok").unwrap();
        fs::write(temp.path().join(".hidden"), "no").unwrap();
        fs::create_dir(temp.path().join(".git")).unwrap();
        fs::write(temp.path().join(".git/config"), "no").unwrap();
        fs::create_dir(temp.path().join("sub")).unwrap();
        fs::write(temp.path().join("sub/child.txt"), "ok").unwrap();

        let output = call(tools.clone(), &invocation("view", ".", json!({})))
            .await
            .unwrap();
        assert!(output.content.contains("visible.txt"));
        assert!(output.content.contains("sub/"));
        assert!(output.content.contains("sub/child.txt"));
        assert!(!output.content.contains("hidden"));
        assert!(!output.content.contains(".git"));

        let error = call(
            tools,
            &invocation("create", "../escape.txt", json!({ "file_text": "no" })),
        )
        .await
        .unwrap_err();
        assert!(error.0.contains("outside"));
        assert!(!temp.path().parent().unwrap().join("escape.txt").exists());
    }

    #[tokio::test]
    async fn long_view_is_clipped_with_reference_marker() {
        let temp = tempfile::tempdir().unwrap();
        let tools = NativeTools::new(temp.path().to_path_buf()).unwrap();
        let content = "x".repeat(MAX_OUTPUT_BYTES + 128);
        call(
            tools.clone(),
            &invocation("create", "large.txt", json!({ "file_text": content })),
        )
        .await
        .unwrap();
        let output = call(tools, &invocation("view", "large.txt", json!({})))
            .await
            .unwrap();
        assert!(output.content.ends_with(CLIPPED_MARKER));
        assert!(output.content.len() <= MAX_OUTPUT_BYTES);
    }
}
