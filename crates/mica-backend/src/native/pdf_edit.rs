use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use pdf_extract::{Document, Object};
use serde_json::{Value, json};

use super::pdf::select_pages;
use super::{NativeTools, ToolError, arguments, required_string};

const EDIT_TOOLS: &[&str] = &["pdf_edit"];

pub(super) fn owns_tool(name: &str) -> bool {
    EDIT_TOOLS.contains(&name)
}

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![ToolDefinition {
        name: "pdf_edit".into(),
        description: "[native Rust] Merge PDFs or extract, delete and rotate selected pages. Arguments: operation=merge|extract|delete|rotate, input or inputs, output, optional pages and angle. Inputs are preserved unless in_place=true.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "operation": {"type": "string", "enum": ["merge", "extract", "delete", "rotate"]},
                "input": {"type": "string", "description": "Input for extract/delete/rotate"},
                "inputs": {"type": "array", "items": {"type": "string"}, "description": "Inputs for merge"},
                "output": {"type": "string"},
                "pages": {"type": "string", "description": "1-based selection such as '1-3,5'"},
                "angle": {"type": "integer", "description": "Rotation for rotate; any multiple of 90"},
                "in_place": {"type": "boolean", "default": false}
            },
            "required": ["operation", "output"]
        }),
    }]
}

pub(super) async fn call(
    tools: NativeTools,
    call: &ToolCall,
) -> Result<ToolOutput, ToolError> {
    let arguments = arguments(call)?;
    tokio::task::spawn_blocking(move || edit(&tools, &arguments))
        .await
        .map_err(|error| ToolError::new(format!("native PDF edit worker failed: {error}")))?
}

fn edit(tools: &NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let operation = required_string(arguments, "operation")?;
    let output = required_string(arguments, "output")?;
    let in_place = arguments
        .get("in_place")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    match operation.as_str() {
        "merge" => {
            let inputs = arguments
                .get("inputs")
                .and_then(Value::as_array)
                .ok_or_else(|| ToolError::new("merge requires an inputs array"))?;
            if inputs.is_empty() || inputs.len() > 32 {
                return Err(ToolError::new("merge requires between 1 and 32 inputs"));
            }
            let inputs = inputs
                .iter()
                .map(|value| {
                    value
                        .as_str()
                        .filter(|value| !value.trim().is_empty())
                        .map(str::to_string)
                        .ok_or_else(|| ToolError::new("merge inputs must be paths"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            ensure_output_distinct(tools, &inputs, &output, in_place)?;
            let documents = inputs
                .iter()
                .map(|path| load(tools, path))
                .collect::<Result<Vec<_>, _>>()?;
            let page_count = documents
                .iter()
                .map(|document| document.get_pages().len())
                .sum::<usize>();
            let mut merged = merge(documents)?;
            let bytes = save(&mut merged)?;
            let written = tools.write_bytes(&output, &bytes)?;
            Ok(ToolOutput::text(format!(
                "Merged {} PDF(s), {} page(s) into {} ({} bytes)",
                inputs.len(),
                page_count,
                written.display(),
                bytes.len()
            )))
        }
        "extract" | "delete" | "rotate" => {
            let input = required_string(arguments, "input")?;
            ensure_output_distinct(tools, &[input.clone()], &output, in_place)?;
            let selection = arguments
                .get("pages")
                .and_then(Value::as_str)
                .unwrap_or("1");
            let angle = arguments
                .get("angle")
                .and_then(Value::as_i64)
                .unwrap_or(90);
            if angle % 90 != 0 {
                return Err(ToolError::new("angle must be a multiple of 90"));
            }
            let mut document = load(tools, &input)?;
            let selected = select_pages(Some(selection), document.get_pages().len())?;
            match operation.as_str() {
                "extract" => retain_pages(&mut document, &selected)?,
                "delete" => delete_pages(&mut document, &selected)?,
                "rotate" => rotate_pages(&mut document, &selected, angle)?,
                _ => unreachable!(),
            }
            let bytes = save(&mut document)?;
            let written = tools.write_bytes(&output, &bytes)?;
            Ok(ToolOutput::text(format!(
                "PDF {operation}: {} page(s) written to {} ({} bytes)",
                document.get_pages().len(),
                written.display(),
                bytes.len()
            )))
        }
        _ => Err(ToolError::new(format!(
            "unsupported pdf_edit operation '{operation}'"
        ))),
    }
}

pub(super) fn load(tools: &NativeTools, path: &str) -> Result<Document, ToolError> {
    let bytes = tools.read_bytes(path)?;
    Document::load_mem(&bytes)
        .map_err(|error| ToolError::new(format!("could not parse PDF '{path}': {error}")))
}

pub(super) fn ensure_output_distinct(
    tools: &NativeTools,
    inputs: &[String],
    output: &str,
    in_place: bool,
) -> Result<(), ToolError> {
    if in_place {
        return Ok(());
    }
    let output = tools.resolve_output(output)?;
    for input in inputs {
        if tools.resolve_existing(input)? == output {
            return Err(ToolError::new(format!(
                "output equals input '{input}'; choose another file or set in_place=true"
            )));
        }
    }
    Ok(())
}

pub(super) fn save(document: &mut Document) -> Result<Vec<u8>, ToolError> {
    document.prune_objects();
    document.renumber_objects();
    let mut bytes = Vec::new();
    document
        .save_to(&mut bytes)
        .map_err(|error| ToolError::new(format!("could not write PDF: {error}")))?;
    Ok(bytes)
}

fn retain_pages(document: &mut Document, selected: &[usize]) -> Result<(), ToolError> {
    let delete = document
        .get_pages()
        .keys()
        .filter(|page| !selected.contains(&(**page as usize - 1)))
        .copied()
        .collect::<Vec<_>>();
    document.delete_pages(&delete);
    Ok(())
}

fn delete_pages(document: &mut Document, selected: &[usize]) -> Result<(), ToolError> {
    let delete = selected
        .iter()
        .map(|index| u32::try_from(index + 1).map_err(|_| ToolError::new("page number overflow")))
        .collect::<Result<Vec<_>, _>>()?;
    document.delete_pages(&delete);
    Ok(())
}

fn rotate_pages(document: &mut Document, selected: &[usize], angle: i64) -> Result<(), ToolError> {
    let pages = document.get_pages();
    for index in selected {
        let page_number = u32::try_from(index + 1)
            .map_err(|_| ToolError::new("page number overflow"))?;
        let page_id = pages
            .get(&page_number)
            .ok_or_else(|| ToolError::new(format!("page {page_number} does not exist")))?;
        let dictionary = document
            .get_dictionary_mut(*page_id)
            .map_err(|error| ToolError::new(format!("could not rotate page: {error}")))?;
        let current = dictionary
            .get(b"Rotate")
            .and_then(Object::as_i64)
            .unwrap_or(0);
        dictionary.set("Rotate", Object::Integer((current + angle).rem_euclid(360)));
    }
    Ok(())
}

fn merge(documents: Vec<Document>) -> Result<Document, ToolError> {
    let mut documents = documents.into_iter();
    let mut base = documents
        .next()
        .ok_or_else(|| ToolError::new("merge requires at least one document"))?;
    for mut next in documents {
        let next_start = base
            .max_id
            .checked_add(1)
            .ok_or_else(|| ToolError::new("PDF object id overflow"))?;
        next.renumber_objects_with(next_start);
        let next_pages = next.get_pages().into_values().collect::<Vec<_>>();
        let base_pages_id = base
            .catalog()
            .and_then(|catalog| catalog.get(b"Pages"))
            .and_then(Object::as_reference)
            .map_err(|error| ToolError::new(format!("invalid base page tree: {error}")))?;
        for page_id in &next_pages {
            next.get_dictionary_mut(*page_id)
                .map_err(|error| ToolError::new(format!("invalid imported page: {error}")))?
                .set("Parent", Object::Reference(base_pages_id));
        }
        let old_count = base
            .get_dictionary(base_pages_id)
            .and_then(|pages| pages.get(b"Count"))
            .and_then(Object::as_i64)
            .unwrap_or(0);
        base.max_id = base.max_id.max(next.max_id);
        base.objects.extend(next.objects);
        {
            let pages = base
                .get_dictionary_mut(base_pages_id)
                .map_err(|error| ToolError::new(format!("invalid base page tree: {error}")))?;
            let kids = pages
                .get_mut(b"Kids")
                .and_then(Object::as_array_mut)
                .map_err(|error| ToolError::new(format!("invalid base page kids: {error}")))?;
            kids.extend(next_pages.iter().copied().map(Object::Reference));
            pages.set(
                "Count",
                Object::Integer(old_count + next_pages.len() as i64),
            );
        }
    }
    Ok(base)
}
