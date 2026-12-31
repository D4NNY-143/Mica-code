use std::fmt;

use regex::Regex;
use serde_json::Value;

use super::ChartSettings;

const MERMAID_TYPES: &[&str] = &[
    "flowchart",
    "graph",
    "sequenceDiagram",
    "classDiagram",
    "erDiagram",
    "gantt",
    "stateDiagram-v2",
    "stateDiagram",
    "pie",
    "journey",
    "mindmap",
    "timeline",
    "quadrantChart",
    "xychart-beta",
    "block-beta",
    "gitGraph",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartKind {
    Mermaid,
    Vega,
    VegaLite,
}

impl ChartKind {
    pub fn from_language(language: &str) -> Option<Self> {
        match language.to_ascii_lowercase().as_str() {
            "mermaid" => Some(Self::Mermaid),
            "vega" => Some(Self::Vega),
            "vega-lite" | "vegalite" => Some(Self::VegaLite),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mermaid => "mermaid",
            Self::Vega => "vega",
            Self::VegaLite => "vega-lite",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartError(pub String);

impl fmt::Display for ChartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ChartError {}

fn error(message: impl Into<String>) -> ChartError {
    ChartError(message.into())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedMermaid {
    pub diagram_type: String,
    pub bytes: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedVega {
    pub spec: Value,
    pub format: ChartKind,
    pub bytes: usize,
}

pub fn validate_mermaid(code: &str, settings: &ChartSettings) -> Result<ValidatedMermaid, ChartError> {
    if code.trim().is_empty() {
        return Err(error("code must not be empty"));
    }
    assert_input(code, "code", settings)?;
    assert_mermaid_safe(code, settings)?;
    let diagram_type = detect_mermaid_type(code).ok_or_else(|| {
        error(format!(
            "unrecognized Mermaid diagram type; supported types: {}",
            MERMAID_TYPES.join(", ")
        ))
    })?;
    assert_mermaid_structure(code, &diagram_type)?;
    Ok(ValidatedMermaid {
        diagram_type,
        bytes: code.len(),
    })
}

pub fn validate_vega(source: &str, settings: &ChartSettings) -> Result<ValidatedVega, ChartError> {
    if source.trim().is_empty() {
        return Err(error("spec must not be empty"));
    }
    assert_input(source, "spec", settings)?;
    let spec: Value = serde_json::from_str(source)
        .map_err(|serde_error| error(format!("spec is not valid JSON: {serde_error}")))?;
    validate_vega_value(spec, settings)
}

pub fn validate_vega_value(spec: Value, settings: &ChartSettings) -> Result<ValidatedVega, ChartError> {
    if !spec.is_object() {
        return Err(error("spec must be a JSON object"));
    }
    let serialized = serde_json::to_string(&spec)
        .map_err(|serde_error| error(format!("spec could not be serialized: {serde_error}")))?;
    assert_input(&serialized, "spec", settings)?;
    let format = detect_spec_format(&spec)?;
    assert_vega_safe(&spec, settings)?;
    Ok(ValidatedVega {
        spec,
        format,
        bytes: serialized.len(),
    })
}

fn assert_input(text: &str, label: &str, settings: &ChartSettings) -> Result<(), ChartError> {
    if text.contains('\0') {
        return Err(error(format!("{label} must not contain NUL bytes")));
    }
    if text.len() > settings.max_input_bytes {
        return Err(error(format!(
            "{label} is {} bytes; limit is {} bytes",
            text.len(),
            settings.max_input_bytes
        )));
    }
    Ok(())
}

fn assert_mermaid_safe(code: &str, settings: &ChartSettings) -> Result<(), ChartError> {
    let click = Regex::new(r"(?im)(?:^|[\s;])click\s+").expect("valid regex");
    if let Some(found) = click.find(code) {
        return Err(error(format!(
            "Mermaid click directives are rejected at {}",
            position(code, found.start())
        )));
    }
    let init = Regex::new(r"(?i)%%\{\s*init").expect("valid regex");
    if let Some(found) = init.find(code) {
        return Err(error(format!(
            "Mermaid init directives are rejected at {}",
            position(code, found.start())
        )));
    }
    if let Some(found) = code.find("\\includegraphics") {
        return Err(error(format!(
            "Mermaid includegraphics is rejected at {}",
            position(code, found)
        )));
    }
    let image_shape = Regex::new(r"(?i)@\{[^}]*\bimg\s*:").expect("valid regex");
    if let Some(found) = image_shape.find(code) {
        return Err(error(format!(
            "Mermaid image shapes are rejected at {}",
            position(code, found.start())
        )));
    }
    let urls = Regex::new(r#"(?i)(?:https?://|file://|//)[^\s\"'`<>()\[\]{}|]+"#).expect("valid regex");
    for found in urls.find_iter(code) {
        let candidate = if found.as_str().starts_with("//") {
            format!("https:{}", found.as_str())
        } else {
            found.as_str().to_string()
        };
        if !is_allowed_origin(&candidate, settings) {
            return Err(error(format!(
                "external Mermaid resource {} is blocked at {}",
                found.as_str(),
                position(code, found.start())
            )));
        }
    }
    Ok(())
}

fn detect_mermaid_type(code: &str) -> Option<String> {
    let lines = meaningful_lines(code);
    let header = lines.first()?.split_whitespace().next()?;
    let token = header.trim_end_matches([':', ';']);
    MERMAID_TYPES
        .iter()
        .find(|candidate| candidate.eq_ignore_ascii_case(token))
        .map(|candidate| (*candidate).to_string())
}

fn assert_mermaid_structure(code: &str, diagram_type: &str) -> Result<(), ChartError> {
    let lines = meaningful_lines(code);
    let mut stack = Vec::new();
    let mut quotes = 0usize;
    for line in &lines {
        let characters: Vec<char> = line.chars().collect();
        for (index, character) in characters.iter().enumerate() {
            let previous = index.checked_sub(1).and_then(|i| characters.get(i));
            let next = characters.get(index + 1);
            if (*character == '{' && matches!(previous, Some('o' | '|')))
                || (*character == '}' && matches!(next, Some('o' | '|')))
            {
                continue;
            }
            match character {
                '"' => quotes += 1,
                '(' | '[' | '{' => stack.push(*character),
                ')' => {
                    if stack.pop() != Some('(') {
                        return Err(error(format!("Mermaid {diagram_type}: unexpected )")));
                    }
                }
                '}' => {
                    if stack.pop() != Some('{') {
                        return Err(error(format!("Mermaid {diagram_type}: unexpected }}")));
                    }
                }
                ']' if stack.last() == Some(&'[') => {
                    stack.pop();
                }
                _ => {}
            }
        }
    }
    if let Some(unclosed) = stack.last() {
        return Err(error(format!("Mermaid {diagram_type}: unclosed {unclosed}")));
    }
    if quotes % 2 != 0 {
        return Err(error(format!("Mermaid {diagram_type}: unbalanced quote")));
    }
    let header = lines.first().map(String::as_str).unwrap_or_default();
    let keyword = header.split_whitespace().next().unwrap_or_default();
    let remainder = header[keyword.len()..]
        .trim_start_matches([' ', '\t', ':', ';'])
        .trim();
    let remainder = Regex::new(r"(?i)^(?:TB|TD|BT|LR|RL)\b")
        .expect("valid regex")
        .replace(remainder, "")
        .trim()
        .to_string();
    if remainder.is_empty() && lines.len() < 2 {
        return Err(error(format!("Mermaid {diagram_type}: missing diagram body")));
    }
    Ok(())
}

fn meaningful_lines(code: &str) -> Vec<String> {
    let normalized = code.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut start = 0;
    if lines.first().is_some_and(|line| line.trim() == "---") {
        if let Some(end) = lines.iter().enumerate().skip(1).find_map(|(index, line)| {
            (line.trim() == "---").then_some(index)
        }) {
            start = end + 1;
        }
    }
    lines
        .iter()
        .skip(start)
        .filter_map(|line| {
            let without_comment = line.split("%%").next().unwrap_or_default().trim();
            (!without_comment.is_empty()).then(|| without_comment.to_string())
        })
        .collect()
}

fn detect_spec_format(spec: &Value) -> Result<ChartKind, ChartError> {
    let schema = spec.get("$schema").and_then(Value::as_str).unwrap_or_default();
    if schema.to_ascii_lowercase().contains("vega-lite") {
        return Ok(ChartKind::VegaLite);
    }
    if schema.to_ascii_lowercase().contains("vega") {
        return Ok(ChartKind::Vega);
    }
    if spec.get("mark").is_some() || spec.get("encoding").is_some() {
        return Ok(ChartKind::VegaLite);
    }
    if spec.get("marks").is_some() {
        return Ok(ChartKind::Vega);
    }
    Err(error(
        "cannot detect spec format; provide mark/encoding for Vega-Lite or marks for Vega",
    ))
}

fn assert_vega_safe(spec: &Value, settings: &ChartSettings) -> Result<(), ChartError> {
    fn walk(value: &Value, path: &str, key: Option<&str>, settings: &ChartSettings) -> Result<(), ChartError> {
        match value {
            Value::Array(values) => {
                for (index, value) in values.iter().enumerate() {
                    walk(value, &format!("{path}/{index}"), key, settings)?;
                }
            }
            Value::Object(values) => {
                if key == Some("loader") {
                    return Err(error(format!("{path}: custom loaders are blocked")));
                }
                if key == Some("data") {
                    assert_inline_data(value, path)?;
                }
                for (child_key, child) in values {
                    walk(child, &format!("{path}/{child_key}"), Some(child_key), settings)?;
                }
            }
            Value::String(text) => {
                if let Some(key) = key {
                    assert_safe_string(key, text, path, settings)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    walk(spec, "", None, settings)
}

fn assert_inline_data(value: &Value, path: &str) -> Result<(), ChartError> {
    const INLINE_KEYS: &[&str] = &[
        "values", "name", "source", "sequence", "graticule", "sphere", "datasets",
        "format", "parse", "on", "transform", "url",
    ];
    let entries: Vec<&Value> = match value {
        Value::Array(values) => values.iter().collect(),
        other => vec![other],
    };
    for entry in entries {
        let Value::Object(object) = entry else {
            continue;
        };
        if !object.is_empty() && !object.keys().any(|key| INLINE_KEYS.contains(&key.as_str())) {
            return Err(error(format!(
                "{path}: data needs inline values; external data.url sources are blocked"
            )));
        }
    }
    Ok(())
}

fn assert_safe_string(
    key: &str,
    text: &str,
    path: &str,
    settings: &ChartSettings,
) -> Result<(), ChartError> {
    if key == "loader" {
        return Err(error(format!("{path}: custom loaders are blocked")));
    }
    if key == "$schema" {
        if text.to_ascii_lowercase().starts_with("file:") {
            return Err(error(format!("{path}: file schema URLs are blocked")));
        }
        if let Ok(parsed) = url::Url::parse(text) {
            let canonical = parsed.host_str() == Some("vega.github.io");
            if !canonical && !is_allowed_origin(text, settings) {
                return Err(error(format!("{path}: untrusted schema host")));
            }
        }
        return Ok(());
    }
    if matches!(key, "update" | "signal" | "expr" | "on" | "test") {
        let expression_io = Regex::new(r"(?i)(?:load|read)\s*\(|https?:").expect("valid regex");
        if expression_io.is_match(text) {
            return Err(error(format!("{path}: expression-level I/O is blocked")));
        }
    }
    if key == "url" && !is_allowed_origin(text, settings) {
        return Err(error(format!(
            "{path}: external data is blocked; use data.values"
        )));
    }
    if key == "source"
        && (text.contains('/') || Regex::new(r"(?i)^[a-z][a-z0-9+.-]*:").expect("valid regex").is_match(text))
    {
        return Err(error(format!("{path}: source must name an inline data set")));
    }
    let external = Regex::new(r"(?i)(?:^[a-z][a-z0-9+.-]*://|^//)").expect("valid regex");
    if external.is_match(text) && !is_allowed_origin(text, settings) {
        return Err(error(format!("{path}: external URL is blocked")));
    }
    Ok(())
}

fn is_allowed_origin(raw: &str, settings: &ChartSettings) -> bool {
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    let origin = parsed.origin().ascii_serialization();
    settings.allow_external_data.iter().any(|allowed| allowed == &origin)
}

fn position(text: &str, offset: usize) -> String {
    let prefix = &text[..offset.min(text.len())];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let column = prefix.rsplit('\n').next().unwrap_or_default().chars().count() + 1;
    format!("line {line}, column {column}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_offline_mermaid_and_vega_lite() {
        let settings = ChartSettings::default();
        let mermaid = validate_mermaid("flowchart LR\n A[Client] --> B{Valid?}\n B -->|yes| C[Answer]", &settings).unwrap();
        assert_eq!(mermaid.diagram_type, "flowchart");
        let vega = validate_vega(
            r#"{"$schema":"https://vega.github.io/schema/vega-lite/v6.json","data":{"values":[{"x":"A","y":2}]},"mark":"bar","encoding":{"x":{"field":"x","type":"nominal"},"y":{"field":"y","type":"quantitative"}}}"#,
            &settings,
        )
        .unwrap();
        assert_eq!(vega.format, ChartKind::VegaLite);
    }

    #[test]
    fn rejects_external_data_and_active_mermaid_features() {
        let settings = ChartSettings::default();
        assert!(validate_mermaid("flowchart LR\n A-->B\n click A \"https://example.com\"", &settings).is_err());
        assert!(validate_mermaid("flowchart LR\n A@{ img: \"https://example.com/a.png\" }", &settings).is_err());
        assert!(validate_vega(
            r#"{"data":{"url":"https://example.com/data.json"},"mark":"bar"}"#,
            &settings,
        )
        .is_err());
        assert!(validate_vega(
            r#"{"marks":[{"type":"rect","encode":{"enter":{"x":{"signal":"load('x')"}}}}]}"#,
            &settings,
        )
        .is_err());
    }

    #[test]
    fn accepts_er_cardinality_braces() {
        let settings = ChartSettings::default();
        let result = validate_mermaid(
            "erDiagram\n CUSTOMER ||--o{ ORDER : places\n ORDER ||--|{ LINE-ITEM : contains",
            &settings,
        );
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn rejects_invalid_json_and_oversized_input() {
        let mut settings = ChartSettings::default();
        settings.max_input_bytes = 1_024;
        assert!(validate_vega("not json", &settings).is_err());
        let source = format!("flowchart LR\n A-->B\n%%{}", "x".repeat(2_000));
        assert!(validate_mermaid(&source, &settings).is_err());
    }
}
