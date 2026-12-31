use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileOperation {
    Read,
    Write,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileActivity {
    pub path: String,
    pub operation: FileOperation,
    pub additions: u64,
    pub deletions: u64,
    pub diff: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Header,
    Context,
    Addition,
    Deletion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<u64>,
    pub new_line: Option<u64>,
    pub text: String,
}

pub fn tool_display_name(name: &str) -> String {
    let (server, tool) = name.split_once("__").unwrap_or(("", name));
    let tool = readable_name(tool);
    if server.is_empty() {
        tool
    } else {
        format!("{tool} von {server}", server = readable_name(server))
    }
}

fn readable_name(name: &str) -> String {
    let mut characters = name.replace(['_', '-'], " ").chars().collect::<Vec<_>>();
    if let Some(first) = characters.first_mut() {
        *first = first.to_ascii_uppercase();
    }
    characters.into_iter().collect()
}

pub fn pretty_json(text: &str) -> String {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| serde_json::to_string_pretty(&value).ok())
        .unwrap_or_else(|| text.to_string())
}

pub fn file_activities(tool_name: &str, arguments: &str, output: &str) -> Vec<FileActivity> {
    let unified = parse_unified_files(output);
    if !unified.is_empty() {
        return unified;
    }

    if let Some(value) = parse_json(output) {
        let mut changes = Vec::new();
        collect_json_changes(&value, &mut changes);
        if !changes.is_empty() {
            return changes;
        }
    }

    let Some(arguments) = parse_json(arguments) else {
        return Vec::new();
    };
    let Some(path) = value_path(&arguments) else {
        return Vec::new();
    };
    let Some(operation) = operation_for_tool(tool_name) else {
        return Vec::new();
    };
    if operation == FileOperation::Read {
        return vec![FileActivity {
            path,
            operation,
            additions: 0,
            deletions: 0,
            diff: None,
        }];
    }

    let old = string_field(
        &arguments,
        &["old_string", "old_content", "oldText", "before"],
    )
    .unwrap_or_default();
    let new = string_field(
        &arguments,
        &["new_string", "new_content", "newText", "after", "content", "text"],
    )
    .unwrap_or_default();
    if old.is_empty() && new.is_empty() {
        return vec![FileActivity {
            path,
            operation,
            additions: 0,
            deletions: 0,
            diff: None,
        }];
    }
    let (diff, additions, deletions) = simple_diff(&path, &old, &new);
    vec![FileActivity {
        path,
        operation,
        additions,
        deletions,
        diff: Some(diff),
    }]
}

fn parse_json(text: &str) -> Option<Value> {
    let text = text.trim();
    let text = text
        .split_once("Structured content:\n")
        .map(|(_, structured)| structured.trim())
        .unwrap_or(text);
    serde_json::from_str(text).ok()
}

fn collect_json_changes(value: &Value, changes: &mut Vec<FileActivity>) {
    match value {
        Value::Array(entries) => {
            for entry in entries {
                collect_json_changes(entry, changes);
            }
        }
        Value::Object(object) => {
            for key in ["changes", "files", "edits"] {
                if let Some(entries) = object.get(key).and_then(Value::as_array) {
                    for entry in entries {
                        collect_json_changes(entry, changes);
                    }
                    return;
                }
            }
            if let Some(change) = json_change(value) {
                changes.push(change);
            }
        }
        _ => {}
    }
}

fn json_change(value: &Value) -> Option<FileActivity> {
    let path = value_path(value)?;
    let diff = string_field(value, &["diff", "patch", "unified_diff"]);
    let mut additions = integer_field(value, &["additions", "added", "lines_added", "insertions"]);
    let mut deletions = integer_field(
        value,
        &["deletions", "removed", "lines_removed", "deletions_count"],
    );
    if let Some(diff) = &diff {
        let stats = diff_stats(diff);
        if additions == 0 {
            additions = stats.0;
        }
        if deletions == 0 {
            deletions = stats.1;
        }
    } else {
        let old = string_field(value, &["old_string", "old_content", "before"]).unwrap_or_default();
        let new = string_field(value, &["new_string", "new_content", "after", "content"])
            .unwrap_or_default();
        if !old.is_empty() || !new.is_empty() {
            let (generated, added, removed) = simple_diff(&path, &old, &new);
            return Some(FileActivity {
                path,
                operation: FileOperation::Write,
                additions: added,
                deletions: removed,
                diff: Some(generated),
            });
        }
    }
    let operation = string_field(value, &["operation", "action", "status"])
        .as_deref()
        .and_then(operation_for_name)
        .unwrap_or(FileOperation::Write);
    Some(FileActivity {
        path,
        operation,
        additions,
        deletions,
        diff,
    })
}

fn value_path(value: &Value) -> Option<String> {
    string_field(
        value,
        &["path", "file_path", "filePath", "filename", "file", "notebook_path"],
    )
    .filter(|path| !path.trim().is_empty())
    .filter(|path| !path.starts_with("http://") && !path.starts_with("https://"))
}

fn string_field(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .map(str::to_string)
    })
}

fn integer_field(value: &Value, keys: &[&str]) -> u64 {
    keys.iter()
        .find_map(|key| {
            value.get(*key).and_then(|value| {
                value
                    .as_u64()
                    .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
            })
        })
        .unwrap_or(0)
}

fn operation_for_tool(tool_name: &str) -> Option<FileOperation> {
    operation_for_name(tool_name)
}

fn operation_for_name(name: &str) -> Option<FileOperation> {
    let normalized = name.to_ascii_lowercase();
    let tokens = normalized
        .split(|character| matches!(character, '_' | '-' | ' ' | ':'))
        .filter(|token| !token.is_empty())
        .collect::<Vec<_>>();
    if tokens.iter().any(|token| {
        matches!(
            *token,
            "write" | "edit" | "replace" | "create" | "delete" | "remove" | "save" | "patch"
                | "apply" | "update" | "modified" | "added"
        )
    }) {
        return Some(FileOperation::Write);
    }
    if tokens
        .iter()
        .any(|token| matches!(*token, "read" | "load" | "get" | "fetch"))
    {
        return Some(FileOperation::Read);
    }
    None
}

fn simple_diff(path: &str, old: &str, new: &str) -> (String, u64, u64) {
    let old_lines = old.lines().collect::<Vec<_>>();
    let new_lines = new.lines().collect::<Vec<_>>();
    let mut diff = format!(
        "--- a/{path}\n+++ b/{path}\n@@ -1,{} +1,{} @@\n",
        old_lines.len(),
        new_lines.len()
    );
    for line in old_lines {
        diff.push_str(&format!("-{line}\n"));
    }
    for line in new_lines {
        diff.push_str(&format!("+{line}\n"));
    }
    (diff, new.lines().count() as u64, old.lines().count() as u64)
}

fn parse_unified_files(output: &str) -> Vec<FileActivity> {
    let mut activities = Vec::new();
    let mut current: Option<FileActivity> = None;
    let mut diff_lines = Vec::new();
    for line in output.lines() {
        if line.starts_with("diff --git ") {
            finish_unified_file(&mut activities, &mut current, &mut diff_lines);
            current = Some(FileActivity {
                path: String::new(),
                operation: FileOperation::Write,
                additions: 0,
                deletions: 0,
                diff: None,
            });
            diff_lines.push(line.to_string());
            continue;
        }
        if line.starts_with("--- ") || line.starts_with("+++ ") {
            if current.is_none() {
                current = Some(FileActivity {
                    path: String::new(),
                    operation: FileOperation::Write,
                    additions: 0,
                    deletions: 0,
                    diff: None,
                });
            }
            let path = clean_diff_path(line.get(4..).unwrap_or_default());
            if let Some(activity) = current.as_mut() {
                if line.starts_with("+++ ") || activity.path.is_empty() {
                    if path != "/dev/null" {
                        activity.path = path;
                    }
                }
            }
            diff_lines.push(line.to_string());
            continue;
        }
        let Some(activity) = current.as_mut() else {
            continue;
        };
        if line.starts_with('+') && !line.starts_with("+++") {
            activity.additions += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            activity.deletions += 1;
        }
        diff_lines.push(line.to_string());
    }
    finish_unified_file(&mut activities, &mut current, &mut diff_lines);
    activities
}

fn finish_unified_file(
    activities: &mut Vec<FileActivity>,
    current: &mut Option<FileActivity>,
    diff_lines: &mut Vec<String>,
) {
    if let Some(mut activity) = current.take()
        && !activity.path.is_empty()
    {
        activity.diff = Some(diff_lines.join("\n"));
        activities.push(activity);
    }
    diff_lines.clear();
}

fn clean_diff_path(path: &str) -> String {
    let path = path.split('\t').next().unwrap_or(path).trim();
    let path = path.trim_matches('"');
    path.strip_prefix("a/")
        .or_else(|| path.strip_prefix("b/"))
        .unwrap_or(path)
        .to_string()
}

fn diff_stats(diff: &str) -> (u64, u64) {
    let mut additions = 0;
    let mut deletions = 0;
    for line in diff.lines() {
        if line.starts_with('+') && !line.starts_with("+++") {
            additions += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            deletions += 1;
        }
    }
    (additions, deletions)
}

pub fn parse_diff(diff: &str) -> Vec<DiffLine> {
    let mut lines = Vec::new();
    let mut old_line = 1;
    let mut new_line = 1;
    for line in diff.lines() {
        if line.starts_with("@@") {
            if let Some((old, new)) = hunk_numbers(line) {
                old_line = old;
                new_line = new;
            }
            lines.push(DiffLine {
                kind: DiffLineKind::Header,
                old_line: None,
                new_line: None,
                text: line.to_string(),
            });
        } else if line.starts_with("+++") || line.starts_with("---") || line.starts_with("diff ") {
            lines.push(DiffLine {
                kind: DiffLineKind::Header,
                old_line: None,
                new_line: None,
                text: line.to_string(),
            });
        } else if let Some(text) = line.strip_prefix('+') {
            lines.push(DiffLine {
                kind: DiffLineKind::Addition,
                old_line: None,
                new_line: Some(new_line),
                text: text.to_string(),
            });
            new_line += 1;
        } else if let Some(text) = line.strip_prefix('-') {
            lines.push(DiffLine {
                kind: DiffLineKind::Deletion,
                old_line: Some(old_line),
                new_line: None,
                text: text.to_string(),
            });
            old_line += 1;
        } else if let Some(text) = line.strip_prefix(' ') {
            lines.push(DiffLine {
                kind: DiffLineKind::Context,
                old_line: Some(old_line),
                new_line: Some(new_line),
                text: text.to_string(),
            });
            old_line += 1;
            new_line += 1;
        } else {
            lines.push(DiffLine {
                kind: DiffLineKind::Header,
                old_line: None,
                new_line: None,
                text: line.to_string(),
            });
        }
    }
    lines
}

fn hunk_numbers(line: &str) -> Option<(u64, u64)> {
    let mut parts = line.split_whitespace();
    parts.next()?;
    let old = parts.next()?.trim_start_matches('-');
    let new = parts.next()?.trim_start_matches('+');
    Some((
        old.split(',').next()?.parse().ok()?,
        new.split(',').next()?.parse().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn parses_multiple_unified_files_and_diff_line_numbers() {
        let output = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,2 @@\n old\n-removed\n+added\ndiff --git a/src/b.rs b/src/b.rs\n--- a/src/b.rs\n+++ b/src/b.rs\n@@ -1 +1,2 @@\n+one\n+two\n";
        let activities = file_activities("filesystem__edit", "{}", output);
        assert_eq!(activities.len(), 2);
        assert_eq!(activities[0].path, "src/a.rs");
        assert_eq!(activities[0].additions, 1);
        assert_eq!(activities[0].deletions, 1);
        assert_eq!(activities[1].path, "src/b.rs");
        assert_eq!(activities[1].additions, 2);
        let lines = parse_diff(activities[0].diff.as_deref().unwrap());
        assert!(lines.iter().any(|line| {
            line.kind == DiffLineKind::Addition
                && line.old_line.is_none()
                && line.new_line == Some(2)
                && line.text == "added"
        }));
        assert!(lines.iter().any(|line| {
            line.kind == DiffLineKind::Deletion && line.old_line == Some(2)
        }));
    }

    #[test]
    fn derives_a_write_from_file_tool_arguments() {
        let arguments = json!({
            "path": "src/lib.rs",
            "old_string": "alt\n",
            "new_string": "neu\nzeile\n"
        })
        .to_string();
        let activities = file_activities("filesystem__edit_file", &arguments, "ok");
        assert_eq!(activities.len(), 1);
        assert_eq!(activities[0].operation, FileOperation::Write);
        assert_eq!(activities[0].additions, 2);
        assert_eq!(activities[0].deletions, 1);
        assert!(activities[0].diff.as_deref().unwrap().contains("+neu"));
    }

    #[test]
    fn parses_json_changes_and_read_operations() {
        let output = json!({
            "changes": [{
                "path": "src/lib.rs",
                "additions": 4,
                "deletions": 2,
                "diff": "@@ -1 +1 @@\n-alt\n+neu"
            }]
        })
        .to_string();
        let changes = file_activities("filesystem__apply", "{}", &output);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].additions, 4);
        assert_eq!(changes[0].deletions, 2);

        let reads = file_activities(
            "filesystem__read_file",
            &json!({"path": "README.md"}).to_string(),
            "content",
        );
        assert_eq!(reads.len(), 1);
        assert_eq!(reads[0].operation, FileOperation::Read);
        assert_eq!(reads[0].diff, None);
    }

    #[test]
    fn ignores_non_file_tools_and_urls() {
        assert!(file_activities("exa__web_search_exa", "{}", "{}").is_empty());
        assert!(
            file_activities(
                "exa__web_fetch_exa",
                &json!({"url": "https://example.com"}).to_string(),
                "{}",
            )
            .is_empty()
        );
    }
}
