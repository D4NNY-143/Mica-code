use std::collections::{HashMap, HashSet};

use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use pdf_extract::{Dictionary, Document, Object, ObjectId, StringFormat};
use serde_json::{Value, json};

use super::pdf_edit::{ensure_output_distinct, load, save};
use super::{NativeTools, ToolError, arguments, required_string};

const FORM_TOOLS: &[&str] = &["pdf_form"];
const MAX_FIELDS: usize = 1_024;
const MAX_VALUES: usize = 256;

pub(super) fn owns_tool(name: &str) -> bool {
    FORM_TOOLS.contains(&name)
}

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![ToolDefinition {
        name: "pdf_form".into(),
        description: "[native Rust] List or fill AcroForm fields in a PDF. operation=list returns field IDs, types, pages, rectangles, values and options. operation=fill accepts a values object keyed by field ID and writes a new PDF unless in_place=true.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "operation": {"type": "string", "enum": ["list", "fill"]},
                "path": {"type": "string"},
                "output": {"type": "string", "description": "Required for fill"},
                "values": {"type": "object", "description": "Field ID to string, number or boolean value"},
                "in_place": {"type": "boolean", "default": false}
            },
            "required": ["operation", "path"]
        }),
    }]
}

#[derive(Debug, Clone)]
struct Field {
    id: ObjectId,
    name: String,
    kind: String,
    page: Option<u32>,
    rect: Option<Vec<f64>>,
    value: Option<Value>,
    options: Vec<Value>,
}

impl Field {
    fn as_json(&self) -> Value {
        json!({
            "field_id": self.name,
            "type": self.kind,
            "page": self.page,
            "rect": self.rect,
            "value": self.value,
            "options": self.options,
        })
    }
}

pub(super) async fn call(
    tools: NativeTools,
    call: &ToolCall,
) -> Result<ToolOutput, ToolError> {
    let arguments = arguments(call)?;
    tokio::task::spawn_blocking(move || form(&tools, &arguments))
        .await
        .map_err(|error| ToolError::new(format!("native PDF form worker failed: {error}")))?
}

fn form(tools: &NativeTools, arguments: &Value) -> Result<ToolOutput, ToolError> {
    let operation = required_string(arguments, "operation")?;
    let path = required_string(arguments, "path")
        .or_else(|_| required_string(arguments, "input"))?;
    let mut document = load(tools, &path)?;
    let fields = fields(&document)?;
    match operation.as_str() {
        "list" => {
            let values = fields.iter().map(Field::as_json).collect::<Vec<_>>();
            Ok(ToolOutput::text(
                serde_json::to_string_pretty(&values)
                    .map_err(|error| ToolError::new(format!("could not encode fields: {error}")))?,
            ))
        }
        "fill" => {
            let output = required_string(arguments, "output")?;
            let in_place = arguments
                .get("in_place")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            ensure_output_distinct(tools, &[path.clone()], &output, in_place)?;
            let values = arguments
                .get("values")
                .and_then(Value::as_object)
                .ok_or_else(|| ToolError::new("fill requires a values object"))?;
            if values.is_empty() || values.len() > MAX_VALUES {
                return Err(ToolError::new(format!(
                    "values must contain between 1 and {MAX_VALUES} entries"
                )));
            }
            let mut updated = 0usize;
            for (name, value) in values {
                let field = fields
                    .iter()
                    .find(|field| &field.name == name)
                    .ok_or_else(|| ToolError::new(format!("unknown field ID '{name}'")))?;
                let object = field_value(field, value)?;
                set_value(&mut document, field, object)?;
                updated += 1;
            }
            let bytes = save(&mut document)?;
            let written = tools.write_bytes(&output, &bytes)?;
            Ok(ToolOutput::text(format!(
                "Updated {updated} field(s) in {} ({} bytes)",
                written.display(),
                bytes.len()
            )))
        }
        _ => Err(ToolError::new(format!(
            "unsupported pdf_form operation '{operation}'"
        ))),
    }
}

fn fields(document: &Document) -> Result<Vec<Field>, ToolError> {
    let catalog = document
        .catalog()
        .map_err(|error| ToolError::new(format!("invalid PDF catalog: {error}")))?;
    let Ok(acroform) = catalog.get(b"AcroForm") else {
        return Ok(Vec::new());
    };
    let (_, acroform) = document
        .dereference(acroform)
        .map_err(|error| ToolError::new(format!("invalid AcroForm: {error}")))?;
    let entries = acroform
        .as_dict()
        .and_then(|dictionary| dictionary.get(b"Fields"))
        .and_then(Object::as_array)
        .map_err(|_| ToolError::new("AcroForm has no Fields array"))?;
    let pages = document
        .get_pages()
        .into_iter()
        .map(|(page, id)| (id, page))
        .collect::<HashMap<_, _>>();
    let mut fields = Vec::new();
    let mut visited = HashSet::new();
    for entry in entries {
        collect_field(
            document,
            entry,
            "",
            None,
            None,
            &pages,
            &mut visited,
            &mut fields,
            0,
        )?;
    }
    Ok(fields)
}

#[allow(clippy::too_many_arguments)]
fn collect_field(
    document: &Document,
    object: &Object,
    parent_name: &str,
    parent_kind: Option<&str>,
    parent_page: Option<ObjectId>,
    pages: &HashMap<ObjectId, u32>,
    visited: &mut HashSet<ObjectId>,
    fields: &mut Vec<Field>,
    depth: usize,
) -> Result<(), ToolError> {
    if depth > 64 {
        return Err(ToolError::new("AcroForm hierarchy is too deep"));
    }
    if fields.len() >= MAX_FIELDS {
        return Err(ToolError::new(format!("PDF exceeds {MAX_FIELDS} form fields")));
    }
    let (id, object) = document
        .dereference(object)
        .map_err(|error| ToolError::new(format!("invalid form field: {error}")))?;
    let Some(id) = id else {
        return Ok(());
    };
    if !visited.insert(id) {
        return Ok(());
    }
    let dictionary = object
        .as_dict()
        .map_err(|error| ToolError::new(format!("invalid form field dictionary: {error}")))?;
    let own_name = dictionary
        .get(b"T")
        .and_then(Object::as_string)
        .ok()
        .map(|name| name.into_owned())
        .unwrap_or_default();
    let name = if parent_name.is_empty() {
        own_name
    } else if own_name.is_empty() {
        parent_name.to_string()
    } else {
        format!("{parent_name}.{own_name}")
    };
    let own_kind = dictionary
        .get(b"FT")
        .and_then(Object::as_name_str)
        .ok()
        .map(|kind| field_kind(kind, dictionary));
    let kind = own_kind.as_deref().or(parent_kind).unwrap_or("unknown");
    let page_id = dictionary
        .get(b"P")
        .and_then(Object::as_reference)
        .ok()
        .or(parent_page);
    let page = page_id.and_then(|id| pages.get(&id).copied());
    let rect = dictionary
        .get(b"Rect")
        .and_then(Object::as_array)
        .ok()
        .map(|rect| {
            rect.iter()
                .map(|value| {
                    value
                        .as_float()
                        .or_else(|_| value.as_i64().map(|value| value as f32))
                        .unwrap_or(0.0) as f64
                })
                .collect::<Vec<_>>()
        });
    let value = dictionary.get(b"V").ok().map(object_value);
    let options = dictionary
        .get(b"Opt")
        .and_then(Object::as_array)
        .ok()
        .map(|options| options.iter().map(option_value).collect::<Vec<_>>())
        .unwrap_or_default();
    if !name.is_empty() && (own_kind.is_some() || rect.is_some() || value.is_some()) {
        fields.push(Field {
            id,
            name: name.clone(),
            kind: kind.to_string(),
            page,
            rect,
            value,
            options,
        });
    }
    if let Ok(kids) = dictionary.get(b"Kids").and_then(Object::as_array) {
        for kid in kids {
            collect_field(
                document,
                kid,
                &name,
                Some(kind),
                page_id,
                pages,
                visited,
                fields,
                depth + 1,
            )?;
        }
    }
    Ok(())
}

fn field_kind(kind: &str, dictionary: &Dictionary) -> String {
    match kind {
        "Tx" => "text".into(),
        "Ch" => "choice".into(),
        "Sig" => "signature".into(),
        "Btn" => {
            let flags = dictionary
                .get(b"Ff")
                .and_then(Object::as_i64)
                .unwrap_or(0);
            if flags & (1 << 15) != 0 {
                "radio_group".into()
            } else if flags & (1 << 16) != 0 {
                "button".into()
            } else {
                "checkbox".into()
            }
        }
        _ => "unknown".into(),
    }
}

fn object_value(object: &Object) -> Value {
    match object {
        Object::String(_, _) => object
            .as_string()
            .map(|value| Value::String(value.into_owned()))
            .unwrap_or(Value::Null),
        Object::Name(_) => object
            .as_name_str()
            .map(|value| Value::String(value.to_string()))
            .unwrap_or(Value::Null),
        Object::Boolean(value) => Value::Bool(*value),
        Object::Integer(value) => json!(value),
        Object::Real(value) => json!(value),
        _ => Value::String(format!("{object:?}")),
    }
}

fn option_value(object: &Object) -> Value {
    if let Ok(options) = object.as_array() {
        if options.len() >= 2 {
            return json!({
                "value": object_value(&options[0]),
                "text": object_value(&options[1]),
            });
        }
    }
    let value = object_value(object);
    json!({"value": value, "text": value})
}

fn field_value(field: &Field, value: &Value) -> Result<Object, ToolError> {
    match field.kind.as_str() {
        "text" => Ok(pdf_string(&value_text(value))),
        "choice" => {
            let value = value_text(value);
            if !field.options.is_empty()
                && !field.options.iter().any(|option| {
                    option.get("value").and_then(Value::as_str) == Some(value.as_str())
                        || option.get("text").and_then(Value::as_str) == Some(value.as_str())
                })
            {
                return Err(ToolError::new(format!(
                    "'{value}' is not an option of field '{}'",
                    field.name
                )));
            }
            Ok(pdf_string(&value))
        }
        "checkbox" | "radio_group" => {
            let value = match value {
                Value::Bool(value) => {
                    if *value { "On".to_string() } else { "Off".to_string() }
                }
                _ => value_text(value),
            };
            let value = value.trim_start_matches('/');
            if value.is_empty()
                || !value
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
            {
                return Err(ToolError::new("button values must be simple PDF names"));
            }
            if field.kind == "radio_group"
                && !field.options.is_empty()
                && !field.options.iter().any(|option| {
                    option.get("value").and_then(Value::as_str)
                        == Some(value)
                        || option
                            .get("value")
                            .and_then(Value::as_str)
                            .map(|option| option.trim_start_matches('/'))
                            == Some(value)
                })
            {
                return Err(ToolError::new(format!(
                    "'{value}' is not an option of radio group '{}'",
                    field.name
                )));
            }
            Ok(Object::Name(value.as_bytes().to_vec()))
        }
        other => Err(ToolError::new(format!(
            "field '{}' has unsupported type '{other}'",
            field.name
        ))),
    }
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        _ => String::new(),
    }
}

fn pdf_string(value: &str) -> Object {
    if value.is_ascii() {
        Object::String(value.as_bytes().to_vec(), StringFormat::Literal)
    } else {
        let mut bytes = vec![0xfe, 0xff];
        bytes.extend(value.encode_utf16().flat_map(u16::to_be_bytes));
        Object::String(bytes, StringFormat::Hexadecimal)
    }
}

fn set_value(document: &mut Document, field: &Field, value: Object) -> Result<(), ToolError> {
    document
        .get_dictionary_mut(field.id)
        .map_err(|error| ToolError::new(format!("could not update field: {error}")))?
        .set("V", value.clone());
    let mut visited = HashSet::new();
    let widgets = widget_ids(document, field.id, &mut visited, 0)?;
    for widget in widgets {
        document
            .get_dictionary_mut(widget)
            .map_err(|error| ToolError::new(format!("could not update widget: {error}")))?
            .set("AS", value.clone());
    }
    Ok(())
}

fn widget_ids(
    document: &Document,
    id: ObjectId,
    visited: &mut HashSet<ObjectId>,
    depth: usize,
) -> Result<Vec<ObjectId>, ToolError> {
    if depth > 64 || !visited.insert(id) {
        return Ok(Vec::new());
    }
    let dictionary = document
        .get_dictionary(id)
        .map_err(|error| ToolError::new(format!("invalid widget: {error}")))?;
    let mut ids = Vec::new();
    if dictionary
        .get(b"Subtype")
        .and_then(Object::as_name_str)
        .is_ok_and(|subtype| subtype == "Widget")
    {
        ids.push(id);
    }
    if let Ok(kids) = dictionary.get(b"Kids").and_then(Object::as_array) {
        for kid in kids {
            if let Ok(id) = kid.as_reference() {
                ids.extend(widget_ids(document, id, visited, depth + 1)?);
            }
        }
    }
    Ok(ids)
}
