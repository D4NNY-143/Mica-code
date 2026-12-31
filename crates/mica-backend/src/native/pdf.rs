use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{RenderSettings, render};
use mica_domain::chat::{MessageAttachment, ToolCall, ToolDefinition, ToolOutput};
use serde_json::{Value, json};

use super::{NativeTools, ToolError, arguments, optional_u32, required_string};

const PDF_TOOLS: &[&str] = &["pdf_read", "pdf_render"];
const MAX_SELECTED_PAGES: usize = 16;

pub(super) fn owns_tool(name: &str) -> bool {
    PDF_TOOLS.contains(&name)
}

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "pdf_read".into(),
            description: "[native Rust] Extract a PDF inside the Mica workspace as text (pdf-extract), Markdown or HTML (pdf_oxide), optionally only selected 1-based pages. No external PDF program is used.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "pages": {"type": "string", "description": "Optional page selection such as '1-3,5'"},
                    "format": {"type": "string", "enum": ["text", "markdown", "html"], "default": "text"}
                },
                "required": ["path"]
            }),
        },
        ToolDefinition {
            name: "pdf_render".into(),
            description: "[native Rust] Rasterize selected PDF pages to PNG with the embedded pure-Rust hayro renderer and return up to four images.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "output": {"type": "string", "description": "Optional PNG output path"},
                    "pages": {"type": "string", "description": "1-based pages; defaults to 1; at most 16 pages"},
                    "dpi": {"type": "integer", "minimum": 10, "maximum": 600, "default": 96}
                },
                "required": ["path"]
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
        "pdf_read" => read(tools, &arguments).await,
        "pdf_render" => render_pdf(tools, &arguments).await,
        _ => Err(ToolError::new(format!("unknown PDF tool '{}'", call.name))),
    }
}

async fn read(tools: NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let path = required_string(arguments, "path")?;
    let selection = arguments
        .get("pages")
        .and_then(Value::as_str)
        .map(str::to_string);
    let format = arguments
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("text");
    if !["text", "markdown", "html"].contains(&format) {
        return Err(ToolError::new("PDF format must be text, markdown or html"));
    }
    let format = format.to_string();
    let bytes = tools.read_bytes(&path)?;
    let worker_path = path.clone();
    let text = tokio::task::spawn_blocking(move || {
        if format == "text" {
            let pages = pdf_extract::extract_text_from_mem_by_pages(&bytes)
                .map_err(|error| ToolError::new(format!("could not extract PDF text: {error}")))?;
            let selected = select_pages(selection.as_deref(), pages.len())?;
            let mut output = format!("PDF: {worker_path}\nPages: {}\n", pages.len());
            for index in selected {
                output.push_str(&format!("\n--- Page {} ---\n", index + 1));
                output.push_str(pages[index].trim());
                output.push('\n');
            }
            return Ok(output);
        }

        let mut document = pdf_oxide::api::Pdf::from_bytes(bytes)
            .map_err(|error| ToolError::new(format!("could not parse PDF with pdf_oxide: {error}")))?;
        let page_count = document
            .page_count()
            .map_err(|error| ToolError::new(format!("could not count PDF pages: {error}")))?;
        let selected = select_pages(selection.as_deref(), page_count)?;
        let mut output = format!(
            "PDF: {worker_path}\nPages: {page_count}\nFormat: {format}\nEngine: pdf_oxide\n"
        );
        for index in selected {
            let extracted = match format.as_str() {
                "markdown" => document.to_markdown(index),
                "html" => document.to_html(index),
                _ => return Err(ToolError::new("unsupported structured PDF format")),
            }
            .map_err(|error| {
                ToolError::new(format!("could not extract PDF page {}: {error}", index + 1))
            })?;
            output.push_str(&format!("\n--- Page {} ---\n", index + 1));
            output.push_str(extracted.trim());
            output.push('\n');
        }
        Ok(output)
    })
    .await
    .map_err(|error| ToolError::new(format!("native PDF worker failed: {error}")))??;
    Ok(ToolOutput::text(text))
}

struct RenderedPage {
    path: PathBuf,
    bytes: Vec<u8>,
}

pub(super) async fn render_pdf(tools: NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let path = required_string(arguments, "path")?;
    let selection = arguments
        .get("pages")
        .and_then(Value::as_str)
        .unwrap_or("1")
        .to_string();
    let dpi = optional_u32(arguments, "dpi", 96, 600)?;
    let output = arguments
        .get("output")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            PathBuf::from(&path)
                .with_extension("png")
                .to_string_lossy()
                .into_owned()
        });
    if !is_png(&output) {
        return Err(ToolError::new("pdf_render output must use .png"));
    }
    let bytes = tools.read_bytes(&path)?;
    let worker_tools = tools.clone();
    let worker_output = output.clone();
    let pages = tokio::task::spawn_blocking(move || {
        render_pages(
            &worker_tools,
            bytes,
            &selection,
            dpi,
            &worker_output,
        )
    })
    .await
    .map_err(|error| ToolError::new(format!("native PDF render worker failed: {error}")))??;

    let mut content = format!("PDF: {path}\nRendered {} page(s):", pages.len());
    let mut result = ToolOutput::text("");
    let mut encoded_bytes = 0usize;
    let mut attached = 0usize;
    for page in pages {
        content.push_str(&format!(
            "\n- {} ({} bytes)",
            page.path.display(),
            page.bytes.len()
        ));
        let encoded = BASE64.encode(&page.bytes);
        if attached < super::MAX_ATTACHMENTS
            && encoded_bytes + encoded.len() <= super::MAX_ATTACHMENT_ENCODED_BYTES
        {
            encoded_bytes += encoded.len();
            attached += 1;
            result.attachments.push(MessageAttachment::new(
                "image/png",
                encoded,
                page.path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
            ));
        }
    }
    content.push_str(&format!("\nAttached {attached} image(s) to the model."));
    result.content = content;
    Ok(result)
}

fn render_pages(
    tools: &NativeTools,
    bytes: Vec<u8>,
    selection: &str,
    dpi: u32,
    output: &str,
) -> Result<Vec<RenderedPage>, ToolError> {
    let pdf = Pdf::new(Arc::new(bytes))
        .map_err(|error| ToolError::new(format!("could not parse PDF: {error:?}")))?;
    let selected = select_pages(Some(selection), pdf.pages().len())?;
    let interpreter = InterpreterSettings::default();
    let scale = dpi as f32 / 72.0;
    let settings = RenderSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: WHITE,
        ..Default::default()
    };
    let mut rendered = Vec::new();
    for index in selected {
        let page = pdf
            .pages()
            .get(index)
            .ok_or_else(|| ToolError::new("PDF page disappeared during rendering"))?;
        let pixmap = render(page, &interpreter, &settings);
        let png = pixmap
            .into_png()
            .map_err(|error| ToolError::new(format!("could not encode PNG: {error}")))?;
        let page_output = if rendered.is_empty() {
            PathBuf::from(output)
        } else {
            page_path(output, index)
        };
        let page_output = tools.write_bytes(
            &page_output.to_string_lossy(),
            &png,
        )?;
        rendered.push(RenderedPage {
            path: page_output,
            bytes: png,
        });
    }
    Ok(rendered)
}

pub(super) fn page_count(bytes: Vec<u8>) -> Result<usize, ToolError> {
    let pdf = Pdf::new(Arc::new(bytes))
        .map_err(|error| ToolError::new(format!("could not parse PDF: {error:?}")))?;
    Ok(pdf.pages().len())
}

pub(super) fn select_pages(selection: Option<&str>, page_count: usize) -> Result<Vec<usize>, ToolError> {
    let selected = tinyoffice::render::select_pages(selection, page_count)
        .map_err(|error| ToolError::new(error.0))?;
    if selected.len() > MAX_SELECTED_PAGES {
        return Err(ToolError::new(format!(
            "at most {MAX_SELECTED_PAGES} pages can be processed per call"
        )));
    }
    Ok(selected)
}

fn page_path(output: &str, page_index: usize) -> PathBuf {
    let path = PathBuf::from(output);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("page");
    let name = format!("{stem}-{}.png", page_index + 1);
    path.with_file_name(name)
}

fn is_png(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_paths_use_physical_page_numbers() {
        assert_eq!(
            page_path("report.png", 2),
            PathBuf::from("report-3.png")
        );
    }

    #[test]
    fn page_selection_is_bounded() {
        assert_eq!(select_pages(Some("1-3,5"), 5).unwrap(), vec![0, 1, 2, 4]);
        assert!(select_pages(Some("1-17"), 20).is_err());
        assert!(select_pages(Some("6"), 5).is_err());
    }
}
