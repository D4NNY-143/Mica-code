use std::path::Path;

use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use ooxmlsdk::parts::presentation_document::PresentationDocument;
use ooxmlsdk::parts::spreadsheet_document::SpreadsheetDocument;
use ooxmlsdk::parts::wordprocessing_document::WordprocessingDocument;
use ooxmlsdk::sdk::SdkPackage;
use serde_json::{Value, json};

use super::{MAX_FILE_BYTES, NativeTools, ToolError, arguments, required_string};

const TOOL_NAME: &str = "office_roundtrip";

pub(super) fn owns_tool(name: &str) -> bool {
    name == TOOL_NAME
}

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![ToolDefinition {
        name: TOOL_NAME.into(),
        description: "[native Rust/ooxmlsdk] Load and validate typed DOCX/XLSX/PPTX package parts and relationships, then save a lossless roundtrip to a different workspace path. Unloaded binary parts are preserved; macros are not executed.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "input": {"type": "string", "description": "Existing DOCX, XLSX or PPTX inside the Mica workspace"},
                "output": {"type": "string", "description": "New output path with the same extension; the input is never overwritten"}
            },
            "required": ["input", "output"]
        }),
    }]
}

pub(super) async fn call(
    tools: NativeTools,
    call: &ToolCall,
) -> Result<ToolOutput, ToolError> {
    let arguments = arguments(call)?;
    roundtrip(tools, &arguments).await
}

async fn roundtrip(tools: NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let input_argument = required_string(arguments, "input")?;
    let output_argument = required_string(arguments, "output")?;
    let input = tools.resolve_existing(&input_argument)?;
    let output = tools.resolve_output(&output_argument)?;
    if input == output {
        return Err(ToolError::new("office_roundtrip output must differ from its input"));
    }
    let extension = validated_extension(&input, &output)?;
    tools.read_bytes(&input_argument)?;

    let worker_input = input.clone();
    let worker_output = output.clone();
    let parts = tokio::task::spawn_blocking(move || {
        roundtrip_blocking(&worker_input, &worker_output, &extension)
    })
    .await
    .map_err(|error| ToolError::new(format!("OOXML worker failed: {error}")))??;

    let size = std::fs::metadata(&output)
        .map_err(|error| ToolError::new(format!("could not stat OOXML output: {error}")))?
        .len();
    if size > MAX_FILE_BYTES {
        return Err(ToolError::new(format!(
            "OOXML output exceeds the {MAX_FILE_BYTES} byte native-tool limit"
        )));
    }
    Ok(ToolOutput::text(format!(
        "OOXML roundtrip validated and saved.\nType: {}\nTyped package parts: {parts}\nOutput: {}\nBytes: {size}",
        extension.to_ascii_uppercase(),
        output.display()
    )))
}

fn validated_extension(input: &Path, output: &Path) -> Result<&'static str, ToolError> {
    let extension = input
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| ToolError::new("OOXML input has no file extension"))?;
    if !["docx", "xlsx", "pptx"].contains(&extension.as_str()) {
        return Err(ToolError::new("office_roundtrip supports DOCX, XLSX and PPTX"));
    }
    let output_extension = output
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| ToolError::new("OOXML output has no file extension"))?;
    if output_extension != extension {
        return Err(ToolError::new("OOXML output must use the same extension as its input"));
    }
    Ok(match extension.as_str() {
        "docx" => "docx",
        "xlsx" => "xlsx",
        "pptx" => "pptx",
        _ => unreachable!(),
    })
}

fn roundtrip_blocking(input: &Path, output: &Path, extension: &str) -> Result<usize, ToolError> {
    match extension {
        "docx" => {
            let mut document = WordprocessingDocument::new_from_file(input)
                .map_err(|error| ToolError::new(format!("could not open DOCX package: {error}")))?;
            validate_and_save(&mut document, output)
        }
        "xlsx" => {
            let mut document = SpreadsheetDocument::new_from_file(input)
                .map_err(|error| ToolError::new(format!("could not open XLSX package: {error}")))?;
            validate_and_save(&mut document, output)
        }
        "pptx" => {
            let mut document = PresentationDocument::new_from_file(input)
                .map_err(|error| ToolError::new(format!("could not open PPTX package: {error}")))?;
            validate_and_save(&mut document, output)
        }
        _ => Err(ToolError::new("unsupported OOXML package type")),
    }
}

fn validate_and_save<P: SdkPackage>(document: &mut P, output: &Path) -> Result<usize, ToolError> {
    document
        .load_all_parts()
        .map_err(|error| ToolError::new(format!("typed OOXML validation failed: {error}")))?;
    let parts = document.get_all_parts().count();
    ooxmlsdk::parts::save_package_to_file(document, output)
        .map_err(|error| ToolError::new(format!("could not save OOXML roundtrip: {error}")))?;
    Ok(parts)
}
