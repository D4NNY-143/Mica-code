use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::pdf;
use super::{
    MAX_FILE_BYTES, NativeTools, ToolError, arguments, limit_text, optional_u32, required_string,
};

const FALLBACK_TOOLS: &[&str] = &[
    "pdf_qpdf",
    "zip_create",
    "zip_extract",
    "ocr_image",
    "ocr_pdf",
];
const QPDF_EXECUTABLE_ENV: &str = "MICA_QPDF_EXECUTABLE";
const INFOZIP_EXECUTABLE_ENV: &str = "MICA_INFOZIP_EXECUTABLE";
const TESSERACT_EXECUTABLE_ENV: &str = "MICA_TESSERACT_EXECUTABLE";
const TESSDATA_DIR_ENV: &str = "MICA_TESSDATA_DIR";

fn configured_absolute_path(
    variable: &str,
    description: &str,
) -> Result<PathBuf, ToolError> {
    let value = std::env::var(variable).map_err(|_| {
        ToolError::new(format!(
            "{description} is not configured; set {variable} to an absolute path"
        ))
    })?;
    let path = PathBuf::from(value.as_str());
    if value.trim().is_empty()
        || value.chars().any(|character| character.is_control())
        || !path.is_absolute()
    {
        return Err(ToolError::new(format!(
            "{description} must be configured as an absolute path via {variable}"
        )));
    }
    Ok(path)
}

const DEFAULT_PROCESS_TIMEOUT_MS: u32 = 60_000;
const MAX_PROCESS_TIMEOUT_MS: u32 = 300_000;
const MAX_PROCESS_OUTPUT_BYTES: usize = 100_000;
const MAX_ARCHIVE_ENTRIES: usize = 256;
const MAX_ARCHIVE_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ARCHIVE_NAME_BYTES: usize = 4_096;
const MAX_OCR_PAGES: usize = 4;
const MAX_PASSWORD_BYTES: usize = 256;

pub(super) fn owns_tool(name: &str) -> bool {
    FALLBACK_TOOLS.contains(&name)
}

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "pdf_qpdf".into(),
            description: "[secured fallback] Run the fixed local qpdf executable for check, decrypt or linearize. Native Rust PDF tools remain preferred; inputs and outputs stay in the Mica workspace.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "operation": {"type": "string", "enum": ["check", "decrypt", "linearize"]},
                    "path": {"type": "string"},
                    "output": {"type": "string", "description": "Required for decrypt and linearize; must differ from the input."},
                    "password": {"type": "string", "maxLength": MAX_PASSWORD_BYTES, "description": "Optional PDF password; never included in diagnostic output."},
                    "overwrite": {"type": "boolean", "default": false},
                    "timeoutMs": {"type": "integer", "minimum": 1, "maximum": MAX_PROCESS_TIMEOUT_MS, "default": DEFAULT_PROCESS_TIMEOUT_MS}
                },
                "required": ["operation", "path"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "zip_create".into(),
            description: "[native Rust + secured fallback] Create a ZIP from explicit workspace files. engine=native uses the Rust zip crate; engine=infozip uses only the fixed existing Info-ZIP executable.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "output": {"type": "string"},
                    "files": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": MAX_ARCHIVE_ENTRIES},
                    "engine": {"type": "string", "enum": ["native", "infozip"], "default": "native"},
                    "overwrite": {"type": "boolean", "default": false},
                    "timeoutMs": {"type": "integer", "minimum": 1, "maximum": MAX_PROCESS_TIMEOUT_MS, "default": DEFAULT_PROCESS_TIMEOUT_MS}
                },
                "required": ["output", "files"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "zip_extract".into(),
            description: "[native Rust] Extract a ZIP into a new workspace directory after prevalidating every entry. Absolute paths, traversal, drive/ADS paths, backslashes, symlinks, encryption, unsupported compression and quota violations are rejected; extraction is atomic.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "output": {"type": "string", "description": "New directory inside the Mica workspace; an existing path is rejected."}
                },
                "required": ["path", "output"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "ocr_image".into(),
            description: "[secured fallback] OCR a workspace image with the fixed local Tesseract executable and installed deu/eng data. No shell, arbitrary executable, network or PDF input is used.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "language": {"type": "string", "enum": ["eng", "deu", "eng+deu", "deu+eng"], "default": "eng"},
                    "timeoutMs": {"type": "integer", "minimum": 1, "maximum": MAX_PROCESS_TIMEOUT_MS, "default": DEFAULT_PROCESS_TIMEOUT_MS}
                },
                "required": ["path"],
                "additionalProperties": false
            }),
        },
        ToolDefinition {
            name: "ocr_pdf".into(),
            description: "[native Rust + secured fallback] Render at most four PDF pages with hayro, then OCR the resulting PNGs with fixed local Tesseract. Tesseract never receives PDF input directly.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "pages": {"type": "string", "description": "1-based page selection; at most four pages", "default": "1"},
                    "dpi": {"type": "integer", "minimum": 10, "maximum": 300, "default": 150},
                    "language": {"type": "string", "enum": ["eng", "deu", "eng+deu", "deu+eng"], "default": "eng"},
                    "timeoutMs": {"type": "integer", "minimum": 1, "maximum": MAX_PROCESS_TIMEOUT_MS, "default": DEFAULT_PROCESS_TIMEOUT_MS, "description": "Timeout for each OCR process."}
                },
                "required": ["path"],
                "additionalProperties": false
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
        "pdf_qpdf" => qpdf(tools, &arguments).await,
        "zip_create" => {
            let engine = arguments
                .get("engine")
                .and_then(Value::as_str)
                .unwrap_or("native");
            match engine {
                "native" => {
                    let worker = tools.clone();
                    let worker_arguments = arguments.clone();
                    tokio::task::spawn_blocking(move || create_native(&worker, &worker_arguments))
                        .await
                        .map_err(|error| {
                            ToolError::new(format!("native ZIP worker failed: {error}"))
                        })?
                }
                "infozip" => create_infozip(tools, &arguments).await,
                _ => Err(ToolError::new("ZIP engine must be native or infozip")),
            }
        }
        "zip_extract" => {
            let worker = tools.clone();
            let worker_arguments = arguments.clone();
            tokio::task::spawn_blocking(move || extract_native(&worker, &worker_arguments))
                .await
                .map_err(|error| ToolError::new(format!("native ZIP worker failed: {error}")))?
        }
        "ocr_image" => ocr_image(tools, &arguments).await,
        "ocr_pdf" => ocr_pdf(tools, &arguments).await,
        _ => Err(ToolError::new(format!(
            "unknown fallback tool '{}'",
            call.name
        ))),
    }
}

#[derive(Debug)]
struct ArchiveSource {
    path: PathBuf,
    name: String,
}

fn archive_sources(
    tools: &NativeTools,
    arguments: &Value,
) -> Result<Vec<ArchiveSource>, ToolError> {
    let values = arguments
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| ToolError::new("ZIP creation requires a files array"))?;
    if values.is_empty() || values.len() > MAX_ARCHIVE_ENTRIES {
        return Err(ToolError::new(format!(
            "ZIP creation requires between 1 and {MAX_ARCHIVE_ENTRIES} files"
        )));
    }
    let mut sources = Vec::new();
    let mut names = HashSet::new();
    let mut total_bytes = 0u64;
    for value in values {
        let source = value
            .as_str()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| ToolError::new("ZIP files must be non-empty paths"))?;
        if source.len() > MAX_ARCHIVE_NAME_BYTES
            || source.chars().any(|character| character.is_control())
        {
            return Err(ToolError::new("ZIP source path is too long or contains controls"));
        }
        let path = existing_file(tools, source)?;
        let metadata = fs::metadata(&path)
            .map_err(|error| ToolError::new(format!("could not stat ZIP input: {error}")))?;
        total_bytes = total_bytes
            .checked_add(metadata.len())
            .ok_or_else(|| ToolError::new("ZIP input size overflow"))?;
        if total_bytes > MAX_ARCHIVE_TOTAL_BYTES {
            return Err(ToolError::new(format!(
                "ZIP inputs exceed the {MAX_ARCHIVE_TOTAL_BYTES} byte total limit"
            )));
        }
        let relative = path.strip_prefix(tools.workspace()).map_err(|_| {
            ToolError::new("ZIP input is outside the Mica workspace")
        })?;
        let name = relative.to_string_lossy().replace('\\', "/");
        validate_archive_name(&name)?;
        if name.starts_with('-') {
            return Err(ToolError::new(
                "ZIP source names beginning with '-' are not allowed",
            ));
        }
        if !names.insert(name.clone()) {
            return Err(ToolError::new(format!("duplicate ZIP entry '{name}'")));
        }
        sources.push(ArchiveSource { path, name });
    }
    Ok(sources)
}

fn create_native(
    tools: &NativeTools,
    arguments: &Value,
) -> Result<ToolOutput, ToolError> {
    let output = required_string(arguments, "output")?;
    let sources = archive_sources(tools, arguments)?;
    let input_paths = sources
        .iter()
        .map(|source| source.path.clone())
        .collect::<Vec<_>>();
    let destination = prepare_output(tools, arguments, &output, &input_paths)?;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut total_bytes = 0u64;
    for source in &sources {
        let bytes = tools.read_bytes(&source.path.to_string_lossy())?;
        total_bytes = total_bytes
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| ToolError::new("ZIP input size overflow"))?;
        if total_bytes > MAX_ARCHIVE_TOTAL_BYTES {
            return Err(ToolError::new("ZIP inputs exceed the total byte limit"));
        }
        writer
            .start_file(&source.name, options.clone())
            .map_err(|error| ToolError::new(format!("could not start ZIP entry: {error}")))?;
        writer
            .write_all(&bytes)
            .map_err(|error| ToolError::new(format!("could not write ZIP entry: {error}")))?;
    }
    let bytes = writer
        .finish()
        .map_err(|error| ToolError::new(format!("could not finish ZIP archive: {error}")))?
        .into_inner();
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(ToolError::new(format!(
            "ZIP output exceeds the {MAX_FILE_BYTES} byte limit"
        )));
    }
    tools.write_bytes(&destination.to_string_lossy(), &bytes)?;
    Ok(ToolOutput::text(format!(
        "Created native ZIP {} with {} file(s) ({} bytes)",
        destination.display(),
        sources.len(),
        bytes.len()
    )))
}

async fn create_infozip(
    tools: NativeTools,
    arguments: &Value,
) -> Result<ToolOutput, ToolError> {
    let output = required_string(arguments, "output")?;
    let sources = archive_sources(&tools, arguments)?;
    let input_paths = sources
        .iter()
        .map(|source| source.path.clone())
        .collect::<Vec<_>>();
    let destination = prepare_output(&tools, arguments, &output, &input_paths)?;
    let timeout = process_timeout(arguments)?;
    let temporary = TempDir::new_in(tools.workspace())
        .map_err(|error| ToolError::new(format!("could not create ZIP temporary directory: {error}")))?;
    let temporary_output = temporary.path().join("archive.zip");
    let mut process_arguments = vec![
        OsString::from("-q"),
        OsString::from("-r"),
        portable_new(&temporary_output)?.into_os_string(),
        OsString::from("--"),
    ];
    process_arguments.extend(sources.iter().map(|source| OsString::from(&source.name)));
    let process = run_fixed(
        INFOZIP_EXECUTABLE_ENV,
        process_arguments,
        tools.workspace(),
        timeout,
        &[],
    )
    .await?;
    let bytes = read_file_bounded(&temporary_output, MAX_FILE_BYTES)?;
    tools.write_bytes(&destination.to_string_lossy(), &bytes)?;
    Ok(ToolOutput::text(limit_text(format!(
        "Created Info-ZIP {} with {} file(s) ({} bytes){}",
        destination.display(),
        sources.len(),
        bytes.len(),
        process_diagnostics(&process)
    ))))
}

#[derive(Debug)]
struct ArchiveEntry {
    index: usize,
    relative: PathBuf,
    directory: bool,
}

fn extract_native(
    tools: &NativeTools,
    arguments: &Value,
) -> Result<ToolOutput, ToolError> {
    let source = required_string(arguments, "path")?;
    let output = required_string(arguments, "output")?;
    let bytes = tools.read_bytes(&source)?;
    let destination = tools.resolve_output(&output)?;
    if destination.exists() {
        return Err(ToolError::new(format!(
            "ZIP output '{}' already exists; choose a new directory",
            destination.display()
        )));
    }
    let temporary = TempDir::new_in(tools.workspace())
        .map_err(|error| ToolError::new(format!("could not create ZIP temporary directory: {error}")))?;
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| ToolError::new(format!("could not open ZIP archive: {error}")))?;
    let entries = prevalidate_archive(&mut archive)?;
    extract_archive_entries(&mut archive, &entries, temporary.path())?;
    let temporary_path = temporary.keep();
    if let Err(error) = fs::rename(&temporary_path, &destination) {
        let _ = fs::remove_dir_all(&temporary_path);
        return Err(ToolError::new(format!(
            "could not atomically persist ZIP output: {error}"
        )));
    }
    Ok(ToolOutput::text(format!(
        "Extracted {} ZIP entr{} to {}",
        entries.len(),
        if entries.len() == 1 { "y" } else { "ies" },
        destination.display()
    )))
}

fn prevalidate_archive(
    archive: &mut ZipArchive<Cursor<Vec<u8>>>,
) -> Result<Vec<ArchiveEntry>, ToolError> {
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(ToolError::new(format!(
            "ZIP archive exceeds the {MAX_ARCHIVE_ENTRIES} entry limit"
        )));
    }
    let mut entries = Vec::new();
    let mut names = HashSet::new();
    let mut total_bytes = 0u64;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| ToolError::new(format!("could not inspect ZIP entry: {error}")))?;
        let name = entry
            .name()
            .map_err(|error| ToolError::new(format!("invalid ZIP entry name: {error}")))?
            .into_owned();
        let relative = validate_archive_name(&name)?;
        if entry.is_symlink()
            || entry
                .unix_mode()
                .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(ToolError::new(format!(
                "ZIP symlink entry '{name}' is not allowed"
            )));
        }
        if entry.encrypted() {
            return Err(ToolError::new(format!(
                "encrypted ZIP entry '{name}' is not supported"
            )));
        }
        match entry.compression() {
            CompressionMethod::Stored | CompressionMethod::Deflated => {}
            other => {
                return Err(ToolError::new(format!(
                    "unsupported ZIP compression for '{name}': {other:?}"
                )));
            }
        }
        let directory = entry.is_dir();
        if !directory {
            if entry.size() > MAX_FILE_BYTES {
                return Err(ToolError::new(format!(
                    "ZIP entry '{name}' exceeds the {MAX_FILE_BYTES} byte file limit"
                )));
            }
            total_bytes = total_bytes
                .checked_add(entry.size())
                .ok_or_else(|| ToolError::new("ZIP size overflow"))?;
            if total_bytes > MAX_ARCHIVE_TOTAL_BYTES {
                return Err(ToolError::new(format!(
                    "ZIP archive exceeds the {MAX_ARCHIVE_TOTAL_BYTES} byte total limit"
                )));
            }
        }
        let key = relative.to_string_lossy().replace('\\', "/");
        if !names.insert(key.clone()) {
            return Err(ToolError::new(format!("duplicate ZIP entry '{key}'")));
        }
        entries.push(ArchiveEntry {
            index,
            relative,
            directory,
        });
    }
    Ok(entries)
}

fn extract_archive_entries(
    archive: &mut ZipArchive<Cursor<Vec<u8>>>,
    entries: &[ArchiveEntry],
    root: &Path,
) -> Result<(), ToolError> {
    let mut total_bytes = 0u64;
    for metadata in entries {
        let entry = archive.by_index(metadata.index).map_err(|error| {
            ToolError::new(format!("could not read ZIP entry during extraction: {error}"))
        })?;
        let target = root.join(&metadata.relative);
        if metadata.directory {
            fs::create_dir_all(&target).map_err(|error| {
                ToolError::new(format!("could not create ZIP directory: {error}"))
            })?;
            continue;
        }
        let parent = target.parent().ok_or_else(|| {
            ToolError::new("ZIP entry has no parent directory")
        })?;
        fs::create_dir_all(parent)
            .map_err(|error| ToolError::new(format!("could not create ZIP parent: {error}")))?;
        let mut file = fs::File::create(&target)
            .map_err(|error| ToolError::new(format!("could not create ZIP output: {error}")))?;
        let written = std::io::copy(&mut entry.take(MAX_FILE_BYTES + 1), &mut file)
            .map_err(|error| ToolError::new(format!("could not extract ZIP entry: {error}")))?;
        if written > MAX_FILE_BYTES {
            return Err(ToolError::new("ZIP entry exceeded its actual size limit"));
        }
        total_bytes = total_bytes
            .checked_add(written)
            .ok_or_else(|| ToolError::new("ZIP extraction size overflow"))?;
        if total_bytes > MAX_ARCHIVE_TOTAL_BYTES {
            return Err(ToolError::new("ZIP extraction exceeded its total size limit"));
        }
    }
    Ok(())
}

fn validate_archive_name(name: &str) -> Result<PathBuf, ToolError> {
    if name.is_empty()
        || name.len() > MAX_ARCHIVE_NAME_BYTES
        || name.chars().any(|character| character.is_control())
        || name.contains('\\')
        || name.contains(':')
        || name.starts_with('/')
    {
        return Err(ToolError::new(format!(
            "unsafe ZIP entry path '{name}'"
        )));
    }
    let trimmed = name.trim_end_matches('/');
    if trimmed.is_empty()
        || trimmed
            .split('/')
            .any(|part| part.is_empty() || matches!(part, "." | ".."))
    {
        return Err(ToolError::new(format!(
            "unsafe ZIP entry path '{name}'"
        )));
    }
    let path = Path::new(trimmed);
    if path.is_absolute()
        || path.components().any(|component| {
            !matches!(component, Component::Normal(_))
        })
    {
        return Err(ToolError::new(format!(
            "unsafe ZIP entry path '{name}'"
        )));
    }
    Ok(path.to_path_buf())
}

async fn qpdf(
    tools: NativeTools,
    arguments: &Value,
) -> Result<ToolOutput, ToolError> {
    let operation = required_string(arguments, "operation")?;
    if !["check", "decrypt", "linearize"].contains(&operation.as_str()) {
        return Err(ToolError::new("qpdf operation must be check, decrypt or linearize"));
    }
    let source = required_string(arguments, "path")?;
    let input = existing_file(&tools, &source)?;
    let password = optional_password(arguments)?;
    let timeout = process_timeout(arguments)?;
    let portable_input = portable_existing(&input)?;
    if operation == "check" {
        let process = run_fixed(
            QPDF_EXECUTABLE_ENV,
            vec![
                OsString::from(format!("--password={password}")),
                OsString::from("--check"),
                portable_input.into_os_string(),
            ],
            tools.workspace(),
            timeout,
            &[],
        )
        .await?;
        return Ok(ToolOutput::text(limit_text(format!(
            "qpdf check: {}\n{}",
            input.display(),
            process_output_text(&process)
        ))));
    }

    let output = required_string(arguments, "output")?;
    let destination = prepare_output(&tools, arguments, &output, &[input.clone()])?;
    let temporary = TempDir::new_in(tools.workspace())
        .map_err(|error| ToolError::new(format!("could not create qpdf temporary directory: {error}")))?;
    let temporary_output = temporary.path().join("output.pdf");
    let operation_argument = if operation == "decrypt" {
        "--decrypt"
    } else {
        "--linearize"
    };
    let process = run_fixed(
        QPDF_EXECUTABLE_ENV,
        vec![
            OsString::from(format!("--password={password}")),
            OsString::from(operation_argument),
            portable_input.into_os_string(),
            portable_new(&temporary_output)?.into_os_string(),
        ],
        tools.workspace(),
        timeout,
        &[],
    )
    .await?;
    let bytes = read_file_bounded(&temporary_output, MAX_FILE_BYTES)?;
    tools.write_bytes(&destination.to_string_lossy(), &bytes)?;
    Ok(ToolOutput::text(limit_text(format!(
        "qpdf {operation}: wrote {} bytes to {}{}",
        bytes.len(),
        destination.display(),
        process_diagnostics(&process)
    ))))
}

async fn ocr_image(
    tools: NativeTools,
    arguments: &Value,
) -> Result<ToolOutput, ToolError> {
    let source = required_string(arguments, "path")?;
    let input = existing_file(&tools, &source)?;
    let bytes = tools.read_bytes(&source)?;
    if !supported_image(&bytes) {
        return Err(ToolError::new(
            "OCR input must be a PNG, JPEG, GIF, TIFF, BMP or WebP image, not a PDF or arbitrary file",
        ));
    }
    let language = ocr_language(arguments)?;
    let timeout = process_timeout(arguments)?;
    let text = tesseract_text(&tools, &input, &language, timeout).await?;
    Ok(ToolOutput::text(limit_text(format!(
        "OCR: {}\nLanguage: {language}\n{}",
        input.display(),
        text
    ))))
}

async fn ocr_pdf(
    tools: NativeTools,
    arguments: &Value,
) -> Result<ToolOutput, ToolError> {
    let source = required_string(arguments, "path")?;
    let input = existing_file(&tools, &source)?;
    let bytes = tools.read_bytes(&source)?;
    let page_count = pdf::page_count(bytes)?;
    let pages = arguments
        .get("pages")
        .and_then(Value::as_str)
        .unwrap_or("1");
    if pages.len() > 128 || pages.chars().any(|character| character.is_control()) {
        return Err(ToolError::new("invalid OCR page selection"));
    }
    let selected = pdf::select_pages(Some(pages), page_count)?;
    if selected.len() > MAX_OCR_PAGES {
        return Err(ToolError::new(format!(
            "OCR PDF accepts at most {MAX_OCR_PAGES} pages per call"
        )));
    }
    let dpi = optional_u32(arguments, "dpi", 150, 300)?;
    if dpi < 10 {
        return Err(ToolError::new("OCR DPI must be between 10 and 300"));
    }
    let language = ocr_language(arguments)?;
    let timeout = process_timeout(arguments)?;
    let temporary = TempDir::new_in(tools.workspace())
        .map_err(|error| ToolError::new(format!("could not create OCR temporary directory: {error}")))?;
    let render_output = temporary.path().join("page.png");
    let rendered = pdf::render_pdf(
        tools.clone(),
        &json!({
            "path": source,
            "pages": pages,
            "dpi": dpi,
            "output": render_output.to_string_lossy(),
        }),
    )
    .await?;
    if rendered.attachments.len() != selected.len() {
        return Err(ToolError::new(
            "not all rendered OCR pages fit the attachment limit; reduce DPI or pages",
        ));
    }
    let mut output = format!(
        "OCR PDF: {}\nPages: {}\nLanguage: {language}\n",
        input.display(),
        selected.len()
    );
    for (index, attachment) in rendered.attachments.iter().enumerate() {
        let image = BASE64
            .decode(&attachment.data)
            .map_err(|error| ToolError::new(format!("could not decode rendered OCR page: {error}")))?;
        if image.len() as u64 > MAX_FILE_BYTES {
            return Err(ToolError::new("rendered OCR page exceeds the file limit"));
        }
        let image_path = temporary.path().join(format!("ocr-{}.png", index + 1));
        fs::write(&image_path, image)
            .map_err(|error| ToolError::new(format!("could not stage OCR image: {error}")))?;
        let text = tesseract_text(&tools, &image_path, &language, timeout).await?;
        output.push_str(&format!("\n--- Page {} ---\n{}\n", selected[index] + 1, text));
    }
    Ok(ToolOutput::text(limit_text(output)))
}

fn ocr_language(arguments: &Value) -> Result<String, ToolError> {
    let language = arguments
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("eng");
    if !["eng", "deu", "eng+deu", "deu+eng"].contains(&language) {
        return Err(ToolError::new(
            "OCR language must be eng, deu, eng+deu or deu+eng",
        ));
    }
    Ok(language.to_string())
}

async fn tesseract_text(
    tools: &NativeTools,
    input: &Path,
    language: &str,
    timeout: Duration,
) -> Result<String, ToolError> {
    let tessdata_dir = portable_existing(&configured_absolute_path(
        TESSDATA_DIR_ENV,
        "Tesseract language data",
    )?)?;
    if !tessdata_dir.is_dir() {
        return Err(ToolError::new(format!(
            "Tesseract language data directory is unavailable: {}",
            tessdata_dir.display()
        )));
    }
    for part in language.split('+') {
        let data = tessdata_dir.join(format!("{part}.traineddata"));
        if !data.is_file() {
            return Err(ToolError::new(format!(
                "Tesseract language data is not installed: {}",
                data.display()
            )));
        }
    }
    let temporary = TempDir::new_in(tools.workspace())
        .map_err(|error| ToolError::new(format!("could not create OCR temporary directory: {error}")))?;
    let output_base = temporary.path().join("ocr");
    let tessdata_prefix = tessdata_dir.to_string_lossy().into_owned();
    let process = run_fixed(
        TESSERACT_EXECUTABLE_ENV,
        vec![
            portable_existing(input)?.into_os_string(),
            portable_new(&output_base)?.into_os_string(),
            OsString::from("-l"),
            OsString::from(language),
            OsString::from("--tessdata-dir"),
            tessdata_dir.clone().into_os_string(),
            OsString::from("txt"),
        ],
        tools.workspace(),
        timeout,
        &[("TESSDATA_PREFIX", tessdata_prefix.as_str())],
    )
    .await?;
    let bytes = read_file_bounded(&output_base.with_extension("txt"), MAX_FILE_BYTES)?;
    let mut text = String::from_utf8(bytes)
        .map_err(|_| ToolError::new("Tesseract returned non-UTF-8 output"))?;
    if process.truncated {
        text.push_str("\n[process output truncated]");
    }
    Ok(text)
}

fn supported_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || bytes.starts_with(b"II*\0")
        || bytes.starts_with(b"MM\0*")
        || bytes.starts_with(b"BM")
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

fn existing_file(tools: &NativeTools, source: &str) -> Result<PathBuf, ToolError> {
    let path = tools.resolve_existing(source)?;
    let metadata = fs::metadata(&path)
        .map_err(|error| ToolError::new(format!("could not stat input: {error}")))?;
    if !metadata.is_file() {
        return Err(ToolError::new(format!(
            "'{}' is not a regular file",
            path.display()
        )));
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err(ToolError::new(format!(
            "input exceeds the {MAX_FILE_BYTES} byte limit"
        )));
    }
    Ok(path)
}

fn prepare_output(
    tools: &NativeTools,
    arguments: &Value,
    output: &str,
    inputs: &[PathBuf],
) -> Result<PathBuf, ToolError> {
    let destination = tools.resolve_output(output)?;
    let overwrite = arguments
        .get("overwrite")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if destination.exists() && !overwrite {
        return Err(ToolError::new(format!(
            "output '{}' already exists; set overwrite=true to replace it",
            destination.display()
        )));
    }
    if inputs.iter().any(|input| input == &destination) {
        return Err(ToolError::new("output must differ from every input file"));
    }
    Ok(destination)
}

fn optional_password(arguments: &Value) -> Result<String, ToolError> {
    match arguments.get("password") {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(password))
            if password.len() <= MAX_PASSWORD_BYTES
                && !password.chars().any(|character| character.is_control()) =>
        {
            Ok(password.clone())
        }
        Some(_) => Err(ToolError::new(format!(
            "password must be a string of at most {MAX_PASSWORD_BYTES} bytes without controls"
        ))),
    }
}

fn process_timeout(arguments: &Value) -> Result<Duration, ToolError> {
    Ok(Duration::from_millis(u64::from(optional_u32(
        arguments,
        "timeoutMs",
        DEFAULT_PROCESS_TIMEOUT_MS,
        MAX_PROCESS_TIMEOUT_MS,
    )?)))
}

fn portable_existing(path: &Path) -> Result<PathBuf, ToolError> {
    dunce::canonicalize(path)
        .map_err(|error| ToolError::new(format!("could not resolve process path: {error}")))
}

fn portable_new(path: &Path) -> Result<PathBuf, ToolError> {
    let parent = path
        .parent()
        .ok_or_else(|| ToolError::new("process output has no parent directory"))?;
    let name = path
        .file_name()
        .ok_or_else(|| ToolError::new("process output has no file name"))?;
    Ok(portable_existing(parent)?.join(name))
}

fn read_file_bounded(path: &Path, maximum: u64) -> Result<Vec<u8>, ToolError> {
    let mut file = fs::File::open(path)
        .map_err(|error| ToolError::new(format!("could not read process output: {error}")))?;
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(maximum.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| ToolError::new(format!("could not read process output: {error}")))?;
    if bytes.len() as u64 > maximum {
        return Err(ToolError::new(format!(
            "process output exceeds the {maximum} byte limit"
        )));
    }
    Ok(bytes)
}

#[derive(Debug)]
struct ProcessOutput {
    #[allow(dead_code)]
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    truncated: bool,
}

fn process_output_text(process: &ProcessOutput) -> String {
    let mut parts = Vec::new();
    if !process.stdout.is_empty() {
        parts.push(String::from_utf8_lossy(&process.stdout).into_owned());
    }
    if !process.stderr.is_empty() {
        parts.push(String::from_utf8_lossy(&process.stderr).into_owned());
    }
    if process.truncated {
        parts.push("[process output truncated]".into());
    }
    parts.join("\n")
}

fn process_diagnostics(process: &ProcessOutput) -> String {
    let text = process_output_text(process);
    if text.trim().is_empty() {
        String::new()
    } else {
        format!("\n{}", text.trim())
    }
}

async fn read_capped<R>(mut reader: R) -> Result<(Vec<u8>, bool), ToolError>
where
    R: AsyncRead + Unpin + Send + 'static,
{
    let mut retained = Vec::new();
    let mut buffer = [0u8; 8192];
    let mut truncated = false;
    loop {
        let read = reader
            .read(&mut buffer)
            .await
            .map_err(|error| ToolError::new(format!("could not drain process output: {error}")))?;
        if read == 0 {
            break;
        }
        let remaining = MAX_PROCESS_OUTPUT_BYTES.saturating_sub(retained.len());
        let keep = remaining.min(read);
        retained.extend_from_slice(&buffer[..keep]);
        if keep < read {
            truncated = true;
        }
    }
    Ok((retained, truncated))
}

async fn run_fixed(
    executable_env: &str,
    arguments: Vec<OsString>,
    workspace: &Path,
    timeout: Duration,
    environment: &[(&str, &str)],
) -> Result<ProcessOutput, ToolError> {
    let executable = configured_absolute_path(executable_env, "fixed fallback executable")?;
    let executable = portable_existing(&executable)?;
    if !executable.is_file() {
        return Err(ToolError::new(format!(
            "fixed fallback executable is unavailable: {}",
            executable.display()
        )));
    }
    let workspace = portable_existing(workspace)?;
    let mut command = Command::new(&executable);
    command
        .args(arguments)
        .current_dir(&workspace)
        .env_clear()
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (key, value) in environment {
        command.env(key, value);
    }
    let mut child = command.spawn().map_err(|error| {
        ToolError::new(format!("could not start fixed fallback process: {error}"))
    })?;
    let stdout = match child.stdout.take() {
        Some(stdout) => stdout,
        None => {
            terminate_child(&mut child).await;
            return Err(ToolError::new("could not capture fallback stdout"));
        }
    };
    let stderr = match child.stderr.take() {
        Some(stderr) => stderr,
        None => {
            terminate_child(&mut child).await;
            return Err(ToolError::new("could not capture fallback stderr"));
        }
    };
    let stdout_task = tokio::spawn(read_capped(stdout));
    let stderr_task = tokio::spawn(read_capped(stderr));
    let waited = tokio::time::timeout(timeout, child.wait()).await;
    let (status, failure) = match waited {
        Ok(Ok(status)) => (Some(status), None),
        Ok(Err(error)) => (
            None,
            Some(format!("could not wait for fallback process: {error}")),
        ),
        Err(_) => (
            None,
            Some(format!(
                "fallback process timed out after {} ms; it was terminated",
                timeout.as_millis()
            )),
        ),
    };
    if failure.is_some() {
        terminate_child(&mut child).await;
    }
    let stdout = stdout_task
        .await
        .map_err(|error| ToolError::new(format!("fallback stdout reader failed: {error}")))??;
    let stderr = stderr_task
        .await
        .map_err(|error| ToolError::new(format!("fallback stderr reader failed: {error}")))??;
    if let Some(failure) = failure {
        return Err(ToolError::new(failure));
    }
    let process = ProcessOutput {
        status: status.ok_or_else(|| ToolError::new("fallback process has no exit status"))?,
        stdout: stdout.0,
        stderr: stderr.0,
        truncated: stdout.1 || stderr.1,
    };
    if !process.status.success() {
        return Err(ToolError::new(format!(
            "fallback process exited with {}\n{}",
            process.status,
            process_output_text(&process)
        )));
    }
    Ok(process)
}

async fn terminate_child(child: &mut tokio::process::Child) {
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> (PathBuf, NativeTools) {
        let root = std::env::temp_dir().join(format!("mica-fallback-{}", uuid::Uuid::new_v4()));
        let tools = NativeTools::new(root.clone()).unwrap();
        (root, tools)
    }

    #[test]
    fn catalog_contains_all_fallbacks() {
        let definitions = definitions();
        for name in FALLBACK_TOOLS {
            assert!(definitions.iter().any(|tool| tool.name == *name));
        }
    }

    #[test]
    fn archive_names_reject_traversal_and_windows_variants() {
        for name in [
            "../escape.txt",
            "..\\escape.txt",
            "/tmp/escape.txt",
            "C:/escape.txt",
            "folder/../../escape.txt",
            "folder\\escape.txt",
            "folder//escape.txt",
        ] {
            assert!(validate_archive_name(name).is_err(), "{name}");
        }
        assert_eq!(
            validate_archive_name("folder/file.txt").unwrap(),
            PathBuf::from("folder/file.txt")
        );
        assert_eq!(
            validate_archive_name("folder/").unwrap(),
            PathBuf::from("folder")
        );
    }

    #[test]
    fn native_zip_round_trip_and_malicious_archive_are_contained() {
        let (root, tools) = tools();
        tools.write_bytes("folder/a.txt", b"hello archive").unwrap();
        let created = create_native(
            &tools,
            &json!({"output": "archive.zip", "files": ["folder/a.txt"]}),
        )
        .unwrap();
        assert!(created.content.contains("native ZIP"));
        let extracted = extract_native(
            &tools,
            &json!({"path": "archive.zip", "output": "unpacked"}),
        )
        .unwrap();
        assert!(extracted.content.contains("Extracted"));
        assert_eq!(
            tools.read_bytes("unpacked/folder/a.txt").unwrap(),
            b"hello archive"
        );

        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file("../escape-mica-test.txt", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"must not escape").unwrap();
        let malicious = writer.finish().unwrap().into_inner();
        tools.write_bytes("malicious.zip", &malicious).unwrap();
        assert!(extract_native(
            &tools,
            &json!({"path": "malicious.zip", "output": "malicious-output"}),
        )
        .is_err());
        assert!(!root.parent().unwrap().join("escape-mica-test.txt").exists());
        assert!(!root.join("malicious-output").exists());
        fs::remove_dir_all(root).unwrap();
    }

    async fn invoke(tools: &NativeTools, name: &str, arguments: Value) -> ToolOutput {
        crate::engine::ToolExecutor::call_tool(
            tools,
            &ToolCall {
                id: format!("fallback-test-{name}"),
                name: name.into(),
                arguments: arguments.to_string(),
            },
        )
        .await
        .unwrap_or_else(|error| panic!("{name} failed: {error}"))
    }

    #[tokio::test]
    #[ignore = "requires MICA_QPDF_EXECUTABLE, MICA_INFOZIP_EXECUTABLE, MICA_TESSERACT_EXECUTABLE and MICA_TESSDATA_DIR"]
    async fn installed_fallbacks_execute_qpdf_infozip_and_tesseract() {
        let (root, tools) = tools();
        tools.write_bytes("folder/a.txt", b"hello infozip").unwrap();
        let created = create_infozip(
            tools.clone(),
            &json!({"output": "infozip.zip", "files": ["folder/a.txt"]}),
        )
        .await
        .unwrap();
        assert!(created.content.contains("Info-ZIP"), "{}", created.content);
        extract_native(
            &tools,
            &json!({"path": "infozip.zip", "output": "infozip-unpacked"}),
        )
        .unwrap();
        assert_eq!(
            tools.read_bytes("infozip-unpacked/folder/a.txt").unwrap(),
            b"hello infozip"
        );

        let specification = json!({
            "sheets": [{
                "name": "OCR",
                "rows": [["HELLO MICA OCR 12345"], ["Fallback verification"]]
            }]
        })
        .to_string();
        invoke(
            &tools,
            "office_convert",
            json!({"content": specification, "from": "json", "output": "ocr.xlsx"}),
        )
        .await;
        invoke(
            &tools,
            "document_convert",
            json!({"input": "ocr.xlsx", "format": "pdf", "output": "ocr.pdf"}),
        )
        .await;

        let checked = qpdf(
            tools.clone(),
            &json!({"operation": "check", "path": "ocr.pdf"}),
        )
        .await
        .unwrap();
        assert!(checked.content.contains("qpdf check"), "{}", checked.content);
        let linearized = qpdf(
            tools.clone(),
            &json!({
                "operation": "linearize",
                "path": "ocr.pdf",
                "output": "linearized.pdf"
            }),
        )
        .await
        .unwrap();
        assert!(linearized.content.contains("qpdf linearize"));
        assert!(tools.read_bytes("linearized.pdf").unwrap().starts_with(b"%PDF"));

        let rendered = pdf::render_pdf(
            tools.clone(),
            &json!({
                "path": "ocr.pdf",
                "output": "ocr.png",
                "pages": "1",
                "dpi": 200
            }),
        )
        .await
        .unwrap();
        assert_eq!(rendered.attachments.len(), 1);
        let image_ocr = ocr_image(
            tools.clone(),
            &json!({"path": "ocr.png", "language": "eng", "timeoutMs": 120_000}),
        )
        .await
        .unwrap();
        assert!(
            image_ocr.content.contains("MICA") || image_ocr.content.contains("HELLO"),
            "{}",
            image_ocr.content
        );
        let pdf_ocr = ocr_pdf(
            tools.clone(),
            &json!({
                "path": "ocr.pdf",
                "pages": "1",
                "dpi": 200,
                "language": "eng",
                "timeoutMs": 120_000
            }),
        )
        .await
        .unwrap();
        assert!(
            pdf_ocr.content.contains("MICA") || pdf_ocr.content.contains("HELLO"),
            "{}",
            pdf_ocr.content
        );
        fs::remove_dir_all(root).unwrap();
    }
}
