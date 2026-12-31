use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use mica_domain::chat::{MessageAttachment, ToolCall, ToolDefinition, ToolOutput};
use serde_json::{Value, json};

use super::{NativeTools, ToolError, arguments, limit_text, required_string};

const OFFICE_TOOLS: &[&str] = &[
    "office_read",
    "office_convert",
    "office_edit",
    "office_calc",
    "office_diff",
];
const DOCUMENT_TOOLS: &[&str] = &[
    "document_convert",
    "document_recalculate",
    "document_render",
];

pub(super) fn owns_tool(name: &str) -> bool {
    OFFICE_TOOLS.contains(&name) || DOCUMENT_TOOLS.contains(&name)
}

pub(super) fn definitions() -> Result<Vec<ToolDefinition>, ToolError> {
    let value: Value = serde_json::from_str(&tinyoffice::mcp::tools().to_string())
        .map_err(|error| ToolError::new(format!("invalid native Office catalog: {error}")))?;
    let entries = value
        .as_array()
        .ok_or_else(|| ToolError::new("native Office catalog is not an array"))?;
    let mut definitions = entries
        .iter()
        .map(|entry| {
            Ok(ToolDefinition {
                name: entry
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ToolError::new("native Office tool has no name"))?
                    .to_string(),
                description: format!(
                    "[native Rust] {}",
                    entry
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("Office document tool")
                ),
                parameters: entry
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({"type": "object"})),
            })
        })
        .collect::<Result<Vec<_>, ToolError>>()?;
    definitions.extend([
        ToolDefinition {
            name: "document_convert".into(),
            description: "[native Rust] Convert DOCX/XLSX/PPTX/CSV/Markdown/JSON to Office, PDF, PNG, SVG, text or data formats without external programs. Arguments: input, format, optional output.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "input": {"type": "string", "description": "Input file inside the Mica workspace"},
                    "format": {"type": "string", "description": "Target extension, for example pdf, docx, xlsx, pptx, png, svg, md or csv"},
                    "output": {"type": "string", "description": "Optional output path; defaults to a new converted file"}
                },
                "required": ["input", "format"]
            }),
        },
        ToolDefinition {
            name: "document_recalculate".into(),
            description: "[native Rust] Recalculate an XLSX workbook with the embedded Rust formula engine and write a new workbook. Arguments: input, optional output and format.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "input": {"type": "string"},
                    "output": {"type": "string"},
                    "format": {"type": "string", "enum": ["xlsx", "xlsm"]}
                },
                "required": ["input"]
            }),
        },
        ToolDefinition {
            name: "document_render".into(),
            description: "[native Rust] Render DOCX/XLSX/PPTX pages as PNG images and return up to four images to the model. Arguments: input, optional output, pages (for example '1-3') and dpi (10-600).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "input": {"type": "string"},
                    "output": {"type": "string"},
                    "pages": {"type": "string", "description": "1-based page selection; defaults to 1"},
                    "dpi": {"type": "integer", "minimum": 10, "maximum": 600}
                },
                "required": ["input"]
            }),
        },
    ]);
    Ok(definitions)
}

pub(super) async fn call(
    tools: NativeTools,
    call: &ToolCall,
) -> Result<ToolOutput, ToolError> {
    let arguments = arguments(call)?;
    let (target, arguments, render_output) = normalize_call(&call.name, arguments)?;
    let encoded_arguments = serde_json::to_string(&arguments)
        .map_err(|error| ToolError::new(format!("could not encode Office arguments: {error}")))?;
    let tiny_arguments = tinyoffice::json::Json::parse(&encoded_arguments)
        .map_err(|error| ToolError::new(format!("invalid Office arguments: {error}")))?;
    let target = target.to_string();
    let worker_tools = tools.clone();
    let (text, is_error) = tokio::task::spawn_blocking(move || {
        tinyoffice::mcp::call(&worker_tools, &target, &tiny_arguments)
    })
    .await
    .map_err(|error| ToolError::new(format!("native Office worker failed: {error}")))?;
    if is_error {
        return Err(ToolError::new(limit_text(text)));
    }
    let mut output = ToolOutput::text(text);
    if let Some(render_output) = render_output {
        output = attach_rendered_pages(&tools, &render_output, output)?;
    }
    Ok(output)
}

fn normalize_call<'a>(
    name: &'a str,
    arguments: Value,
) -> Result<(&'a str, Value, Option<String>), ToolError> {
    if OFFICE_TOOLS.contains(&name) {
        let render_output = (name == "office_convert")
            .then(|| {
                arguments
                    .get("output")
                    .and_then(Value::as_str)
                    .filter(|output| is_png(output))
                    .map(str::to_string)
            })
            .flatten();
        return Ok((name, arguments, render_output));
    }
    let mut object = arguments
        .as_object()
        .cloned()
        .ok_or_else(|| ToolError::new("Office arguments must be an object"))?;
    let input = required_string(&arguments, "input")
        .or_else(|_| required_string(&arguments, "path"))?;
    match name {
        "document_convert" => {
            let format = required_string(&arguments, "format")?;
            validate_extension(&format)?;
            let output = optional_output(&object, &input, &format, "converted")?;
            object.insert("input".into(), Value::String(input));
            object.insert("output".into(), Value::String(output.clone()));
            let render = is_png(&output).then_some(output);
            Ok(("office_convert", Value::Object(object), render))
        }
        "document_recalculate" => {
            let format = object
                .get("format")
                .and_then(Value::as_str)
                .unwrap_or("xlsx")
                .to_string();
            validate_extension(&format)?;
            if format != "xlsx" && format != "xlsm" {
                return Err(ToolError::new("recalculation output must be xlsx or xlsm"));
            }
            let output = optional_output(&object, &input, &format, "recalculated")?;
            let mut recalculation = serde_json::Map::new();
            recalculation.insert("path".into(), Value::String(input));
            recalculation.insert("output".into(), Value::String(output));
            Ok(("office_calc", Value::Object(recalculation), None))
        }
        "document_render" => {
            let output = optional_output(&object, &input, "png", "rendered")?;
            if !is_png(&output) {
                return Err(ToolError::new("document_render output must use .png"));
            }
            object.insert("input".into(), Value::String(input));
            object.insert("output".into(), Value::String(output.clone()));
            object
                .entry("pages")
                .or_insert_with(|| Value::String("1".into()));
            Ok(("office_convert", Value::Object(object), Some(output)))
        }
        _ => Err(ToolError::new(format!("unknown Office tool '{name}'"))),
    }
}

fn optional_output(
    object: &serde_json::Map<String, Value>,
    input: &str,
    format: &str,
    suffix: &str,
) -> Result<String, ToolError> {
    if let Some(output) = object
        .get("output")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
    {
        return Ok(output.to_string());
    }
    let input_path = Path::new(input);
    let same_extension = input_path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(format));
    let mut output = PathBuf::from(input_path);
    if same_extension {
        let stem = input_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| ToolError::new("input has no valid file name"))?;
        output.set_file_name(format!("{stem}-{suffix}.{format}"));
    } else {
        output.set_extension(format);
    }
    Ok(output.to_string_lossy().into_owned())
}

fn validate_extension(format: &str) -> Result<(), ToolError> {
    if format.is_empty()
        || format.len() > 16
        || !format
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        return Err(ToolError::new(
            "format must be a short alphanumeric file extension",
        ));
    }
    Ok(())
}

fn is_png(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
}

fn attach_rendered_pages(
    tools: &NativeTools,
    output: &str,
    mut result: ToolOutput,
) -> Result<ToolOutput, ToolError> {
    let main = tools.resolve_existing(output)?;
    let parent = main
        .parent()
        .ok_or_else(|| ToolError::new("rendered output has no parent directory"))?;
    let stem = main
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| ToolError::new("rendered output has no file stem"))?;
    let prefix = format!("{stem}-");
    let mut pages = vec![main.clone()];
    let mut siblings = fs_read_dir_pngs(parent, &prefix)?;
    siblings.sort();
    pages.extend(siblings.into_iter().take(super::MAX_ATTACHMENTS - 1));
    let mut names = Vec::new();
    for page in pages {
        let bytes = std::fs::read(&page)
            .map_err(|error| ToolError::new(format!("could not read rendered page: {error}")))?;
        let name = page
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "page.png".into());
        result.attachments.push(MessageAttachment::new(
            "image/png",
            BASE64.encode(bytes),
            Some(name.clone()),
        ));
        names.push(name);
    }
    result.content.push_str(&format!("\nRendered images: {}", names.join(", ")));
    Ok(result)
}

fn fs_read_dir_pngs(parent: &Path, prefix: &str) -> Result<Vec<PathBuf>, ToolError> {
    let mut pages = Vec::new();
    for entry in std::fs::read_dir(parent)
        .map_err(|error| ToolError::new(format!("could not list rendered pages: {error}")))?
    {
        let entry = entry
            .map_err(|error| ToolError::new(format!("could not list rendered page: {error}")))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(prefix)
            && path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            pages.push(path);
        }
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_native_and_original_document_tools() {
        let definitions = definitions().unwrap();
        for name in OFFICE_TOOLS.iter().chain(DOCUMENT_TOOLS) {
            assert!(definitions.iter().any(|tool| tool.name == *name), "{name}");
        }
    }

    #[test]
    fn document_aliases_derive_safe_new_outputs() {
        let (target, arguments, _) = normalize_call(
            "document_recalculate",
            json!({"input": "model.xlsx"}),
        )
        .unwrap();
        assert_eq!(target, "office_calc");
        assert_eq!(arguments["path"], "model.xlsx");
        assert_eq!(arguments["output"], "model-recalculated.xlsx");

        let (target, arguments, render) = normalize_call(
            "document_render",
            json!({"input": "report.docx", "pages": "1-2"}),
        )
        .unwrap();
        assert_eq!(target, "office_convert");
        assert_eq!(arguments["output"], "report.png");
        assert_eq!(arguments["pages"], "1-2");
        assert_eq!(render.as_deref(), Some("report.png"));
    }
}
