use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelDefaults {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub optional: BTreeMap<String, bool>,
}

impl ModelDefaults {
    pub fn is_empty(&self) -> bool {
        self.values.is_empty() && self.optional.is_empty()
    }

    pub fn value<'a>(&'a self, field: &'static ModelSettingField) -> &'a str {
        self.values
            .get(field.id)
            .map(String::as_str)
            .unwrap_or(field.default)
    }

    pub fn is_enabled(&self, field: &ModelSettingField) -> bool {
        !field.optional
            || self
                .optional
                .get(field.id)
                .copied()
                .unwrap_or(field.default_enabled)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelSettingKind {
    Text,
    Multiline,
    Integer,
    Float,
    Boolean,
    Choice,
}

#[derive(Debug, Clone, Copy)]
pub struct ModelSettingField {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub flag: &'static str,
    pub section: &'static str,
    pub kind: ModelSettingKind,
    pub default: &'static str,
    pub choices: &'static [(&'static str, &'static str)],
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub optional: bool,
    pub default_enabled: bool,
    pub badge: Option<&'static str>,
}

#[derive(Debug, Clone, Copy)]
pub struct ModelSettingSection {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelArgument {
    pub flag: String,
    pub value: String,
    pub required: bool,
}

const fn base(
    id: &'static str,
    label: &'static str,
    flag: &'static str,
    section: &'static str,
    kind: ModelSettingKind,
    default: &'static str,
) -> ModelSettingField {
    ModelSettingField {
        id,
        label,
        description: "",
        flag,
        section,
        kind,
        default,
        choices: &[],
        min: None,
        max: None,
        optional: false,
        default_enabled: false,
        badge: None,
    }
}

const fn text(
    id: &'static str,
    label: &'static str,
    flag: &'static str,
    section: &'static str,
    default: &'static str,
) -> ModelSettingField {
    base(
        id,
        label,
        flag,
        section,
        ModelSettingKind::Text,
        default,
    )
}

const fn multiline(
    id: &'static str,
    label: &'static str,
    section: &'static str,
    default: &'static str,
) -> ModelSettingField {
    base(
        id,
        label,
        "",
        section,
        ModelSettingKind::Multiline,
        default,
    )
}

const fn integer(
    id: &'static str,
    label: &'static str,
    flag: &'static str,
    section: &'static str,
    default: &'static str,
    min: Option<f64>,
    max: Option<f64>,
) -> ModelSettingField {
    ModelSettingField {
        min,
        max,
        ..base(
            id,
            label,
            flag,
            section,
            ModelSettingKind::Integer,
            default,
        )
    }
}

const fn float(
    id: &'static str,
    label: &'static str,
    section: &'static str,
    default: &'static str,
    min: Option<f64>,
    max: Option<f64>,
) -> ModelSettingField {
    ModelSettingField {
        min,
        max,
        ..base(
            id,
            label,
            "",
            section,
            ModelSettingKind::Float,
            default,
        )
    }
}

const fn boolean(
    id: &'static str,
    label: &'static str,
    flag: &'static str,
    section: &'static str,
    default: &'static str,
) -> ModelSettingField {
    base(
        id,
        label,
        flag,
        section,
        ModelSettingKind::Boolean,
        default,
    )
}

const fn choice(
    id: &'static str,
    label: &'static str,
    flag: &'static str,
    section: &'static str,
    default: &'static str,
    choices: &'static [(&'static str, &'static str)],
) -> ModelSettingField {
    ModelSettingField {
        choices,
        ..base(
            id,
            label,
            flag,
            section,
            ModelSettingKind::Choice,
            default,
        )
    }
}

const fn optional(mut field: ModelSettingField, default_enabled: bool) -> ModelSettingField {
    field.optional = true;
    field.default_enabled = default_enabled;
    field
}

const fn badge(mut field: ModelSettingField, badge: &'static str) -> ModelSettingField {
    field.badge = Some(badge);
    field
}

impl ModelSettingField {
    const fn with_description(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }
}

pub const MODEL_SETTING_SECTIONS: &[ModelSettingSection] = &[
    ModelSettingSection {
        id: "prompt",
        title: "Prompt",
        description: "Systemanweisung für dieses Modell.",
    },
    ModelSettingSection {
        id: "context",
        title: "Kontext und Leistung",
        description: "Vorbereitete Engine- und Hardware-Standardwerte.",
    },
    ModelSettingSection {
        id: "generation",
        title: "Generierung",
        description: "Standardwerte für neue Antworten.",
    },
    ModelSettingSection {
        id: "reasoning",
        title: "Nachdenken",
        description: "Reasoning-Budget und zugehörige Nachricht.",
    },
    ModelSettingSection {
        id: "memory",
        title: "Arbeitsspeicher",
        description: "KV-Cache, Quantisierung und Ladeverhalten.",
    },
    ModelSettingSection {
        id: "speculative",
        title: "Spekulative Dekodierung",
        description: "Optionen für eine spätere Draft-Modell-Anbindung.",
    },
    ModelSettingSection {
        id: "custom",
        title: "Benutzerdefinierte Felder",
        description: "Zusätzliche Modell- und Template-Metadaten.",
    },
    ModelSettingSection {
        id: "advanced",
        title: "Erweitert",
        description: "Sampling, Penalties, RoPE und Seed.",
    },
    ModelSettingSection {
        id: "arguments",
        title: "Startargumente",
        description: "Nur eine Vorschau; es wird kein Prozess gestartet.",
    },
];

const ENGINE_OVERRIDE: &[(&str, &str)] = &[
    ("auto", "Automatisch"),
    ("cuda", "CUDA llama.cpp"),
    ("vulkan", "Vulkan llama.cpp"),
    ("cpu", "CPU llama.cpp"),
];
const AUTO_CHOICES: &[(&str, &str)] = &[
    ("auto", "AUTO"),
    ("on", "On"),
    ("off", "Off"),
];
const ON_OFF: &[(&str, &str)] = &[("on", "On"), ("off", "Off")];
const CONTEXT_OVERFLOW: &[(&str, &str)] = &[
    ("truncate-middle", "Truncate Middle"),
    ("truncate-start", "Truncate Start"),
    ("stop", "Stop"),
];
const KV_CACHE_TYPES: &[(&str, &str)] = &[
    ("f16", "F16"),
    ("bf16", "BF16"),
    ("q8_0", "Q8_0"),
    ("q5_1", "Q5_1"),
    ("q4_0", "Q4_0"),
];
const LOAD_MODES: &[(&str, &str)] = &[("dio", "Direct I/O"), ("mmap", "MMAP")];
const SPECULATIVE_MODES: &[(&str, &str)] = &[
    ("off", "Off"),
    ("draft", "Draft Model"),
    ("mtp", "MTP"),
];
const DEFERRED_TOOLS: &[(&str, &str)] = &[
    ("name-description", "Name and Description"),
    ("name-only", "Name Only"),
];

pub const MODEL_SETTING_FIELDS: &[ModelSettingField] = &[
    optional(
        multiline("system_prompt", "System Prompt", "prompt", ""),
        false,
    ),
    choice(
        "engine_override",
        "Engine-Überschreibung",
        "",
        "context",
        "auto",
        ENGINE_OVERRIDE,
    )
    .with_description(
        "Wenn du die Engine-Überschreibung änderst, werden alle Instanzen dieses Modells entladen.",
    ),
    badge(
        boolean(
            "auto_optimize",
            "Automatic Optimize Based on Hardware",
            "",
            "context",
            "true",
        ),
        "RECOMMENDED",
    ),
    optional(
        integer(
            "context_length",
            "Context Length",
            "--fit-ctx",
            "context",
            "0",
            Some(0.0),
            Some(1_048_576.0),
        ),
        false,
    )
    .with_description("0 = AUTO"),
    optional(
        choice(
            "gpu_offload",
            "GPU Offload",
            "--fit",
            "context",
            "auto",
            AUTO_CHOICES,
        ),
        false,
    ),
    optional(
        integer(
            "cpu_threads",
            "CPU Thread Pool Size",
            "--threads",
            "context",
            "8",
            Some(1.0),
            Some(1024.0),
        ),
        true,
    ),
    integer(
        "evaluation_batch_size",
        "Evaluation Batch Size",
        "--batch-size",
        "context",
        "2048",
        Some(1.0),
        Some(65_536.0),
    ),
    integer(
        "physical_batch_size",
        "Physical Batch Size",
        "--ubatch-size",
        "context",
        "512",
        Some(1.0),
        Some(65_536.0),
    ),
    badge(
        integer(
            "max_concurrent_predictions",
            "Max Concurrent Predictions",
            "--parallel",
            "context",
            "4",
            Some(1.0),
            Some(128.0),
        ),
        "Experimental",
    ),
    optional(
        choice(
            "flash_attention",
            "Flash Attention",
            "--flash-attn",
            "context",
            "on",
            ON_OFF,
        ),
        true,
    ),
    optional(
        float(
            "temperature",
            "Temperature",
            "generation",
            "0.4",
            Some(0.0),
            Some(2.0),
        ),
        true,
    ),
    optional(
        integer(
            "response_token_limit",
            "Limit Response Length",
            "",
            "generation",
            "2048",
            Some(1.0),
            Some(1_048_576.0),
        ),
        false,
    ),
    choice(
        "context_overflow",
        "Context Overflow",
        "",
        "generation",
        "truncate-middle",
        CONTEXT_OVERFLOW,
    ),
    optional(
        text(
            "stop_strings",
            "Stop Strings",
            "",
            "generation",
            "",
        ),
        false,
    )
    .with_description("Mehrere Stop Strings mit Komma trennen."),
    optional(
        text("reasoning_budget", "Reasoning Budget", "", "reasoning", ""),
        false,
    )
    .with_description("Leer = Unrestricted"),
    optional(
        text(
            "reasoning_budget_message",
            "Reasoning Budget Message",
            "--reasoning-budget-message",
            "reasoning",
            "I have to answer now.",
        ),
        false,
    ),
    boolean(
        "offload_kv_cache",
        "Offload KV Cache to GPU Memory",
        "--kv-offload",
        "memory",
        "true",
    ),
    badge(
        boolean(
            "unified_kv_cache",
            "Unified KV Cache",
            "--kv-unified",
            "memory",
            "true",
        ),
        "Experimental",
    ),
    integer(
        "context_checkpoints",
        "Context Checkpoints",
        "--ctx-checkpoints",
        "memory",
        "32",
        Some(0.0),
        Some(1024.0),
    ),
    badge(
        optional(
            choice(
                "k_cache_quantization",
                "K Cache Quantization Type",
                "--cache-type-k",
                "memory",
                "f16",
                KV_CACHE_TYPES,
            ),
            false,
        ),
        "Experimental",
    ),
    badge(
        optional(
            choice(
                "v_cache_quantization",
                "V Cache Quantization Type",
                "--cache-type-v",
                "memory",
                "f16",
                KV_CACHE_TYPES,
            ),
            false,
        ),
        "Experimental",
    )
    .with_description(
        "KV Cache Quantization ist experimentell. Bei Problemen auf F16 zurücksetzen; Flash Attention ist für V-Cache-Quantisierung erforderlich.",
    ),
    optional(
        choice(
            "model_load_mode",
            "Model Load Mode",
            "--load-mode",
            "memory",
            "dio",
            LOAD_MODES,
        ),
        true,
    ),
    optional(
        choice(
            "on_demand_tensor_loading",
            "On-Demand Tensor Loading",
            "--lazy-mode",
            "memory",
            "on",
            ON_OFF,
        ),
        true,
    ),
    choice(
        "speculative_decoding",
        "Speculative Decoding",
        "",
        "speculative",
        "off",
        SPECULATIVE_MODES,
    ),
    optional(
        text("knowledge_cutoff", "Knowledge Cutoff", "", "custom", ""),
        false,
    )
    .with_description("Datum im Format JJJJ-MM-TT, das in das Chat-Template aufgenommen wird."),
    choice(
        "deferred_tool_rendering",
        "Deferred Tool Rendering",
        "",
        "custom",
        "name-description",
        DEFERRED_TOOLS,
    )
    .with_description("Steuert, ob zurückgestellte Tools Beschreibungen oder nur Namen enthalten."),
    integer(
        "top_k",
        "Top K Sampling",
        "",
        "advanced",
        "64",
        Some(0.0),
        Some(1024.0),
    ),
    optional(
        float("top_p", "Top P Sampling", "advanced", "0.95", Some(0.0), Some(1.0)),
        true,
    ),
    optional(
        float("min_p", "Min P Sampling", "advanced", "0.05", Some(0.0), Some(1.0)),
        true,
    ),
    optional(
        float(
            "repeat_penalty",
            "Repeat Penalty",
            "advanced",
            "1.1",
            Some(0.0),
            Some(10.0),
        ),
        true,
    ),
    optional(
        float(
            "presence_penalty",
            "Presence Penalty",
            "advanced",
            "0.0",
            Some(-2.0),
            Some(2.0),
        ),
        false,
    ),
    optional(
        text("chat_template", "Chat Template", "--chat-template-file", "advanced", ""),
        false,
    ),
    optional(
        float(
            "rope_frequency_base",
            "RoPE Frequency Base",
            "advanced",
            "0.0",
            Some(0.0),
            None,
        ),
        false,
    )
    .with_description("0 = Auto"),
    optional(
        float(
            "rope_frequency_scale",
            "RoPE Frequency Scale",
            "advanced",
            "0.0",
            Some(0.0),
            None,
        ),
        false,
    )
    .with_description("0 = Auto"),
    optional(text("seed", "Seed", "", "advanced", ""), false)
        .with_description("Leer = Random Seed"),
    optional(
        integer(
            "verbosity",
            "--verbosity",
            "--verbosity",
            "arguments",
            "3",
            Some(0.0),
            Some(9.0),
        ),
        true,
    ),
    optional(
        boolean("no_webui", "--no-webui", "--no-webui", "arguments", "true"),
        true,
    ),
    optional(
        boolean("jinja", "--jinja", "--jinja", "arguments", "false"),
        false,
    ),
    optional(
        text("mmproj_path", "--mmproj", "--mmproj", "arguments", ""),
        false,
    ),
    boolean(
        "exclude_engine_arguments",
        "Alle Engine-Konfigurationsargumente ausschließen",
        "",
        "arguments",
        "false",
    ),
    optional(
        text(
            "additional_args",
            "Zusätzliche Argumente",
            "",
            "arguments",
            "",
        ),
        false,
    )
    .with_description("Keine Passwörter oder API-Schlüssel in Argumenten speichern."),
];

pub fn compact_model_defaults(settings: &ModelDefaults) -> ModelDefaults {
    let values = settings
        .values
        .iter()
        .filter(|(id, value)| {
            field_by_id(id).is_none_or(|field| {
                (!field.optional || settings.is_enabled(field)) && value.as_str() != field.default
            })
        })
        .map(|(id, value)| (id.clone(), value.clone()))
        .collect();
    let optional = settings
        .optional
        .iter()
        .filter(|(id, enabled)| {
            field_by_id(id).is_none_or(|field| {
                field.optional && **enabled != field.default_enabled
            })
        })
        .map(|(id, enabled)| (id.clone(), *enabled))
        .collect();
    ModelDefaults { values, optional }
}

pub fn validate_model_defaults(settings: &ModelDefaults) -> Result<(), String> {
    for field in MODEL_SETTING_FIELDS {
        if !settings.is_enabled(field) {
            continue;
        }
        let value = settings.value(field).trim();
        if value.chars().any(|character| {
            character.is_control()
                && !(field.kind == ModelSettingKind::Multiline && matches!(character, '\n' | '\t'))
        }) {
            return Err(format!("{}: control characters are not allowed", field.id));
        }
        match field.kind {
            ModelSettingKind::Text | ModelSettingKind::Multiline => {}
            ModelSettingKind::Boolean => {
                if value != "true" && value != "false" {
                    return Err(format!("{}: expected true or false", field.id));
                }
            }
            ModelSettingKind::Choice => {
                if !field.choices.iter().any(|(choice, _)| *choice == value) {
                    return Err(format!("{}: invalid choice {value}", field.id));
                }
            }
            ModelSettingKind::Integer => {
                let parsed = value
                    .parse::<i64>()
                    .map_err(|_| format!("{}: expected an integer", field.id))?;
                validate_range(field, parsed as f64)?;
            }
            ModelSettingKind::Float => {
                let parsed = value
                    .parse::<f64>()
                    .map_err(|_| format!("{}: expected a number", field.id))?;
                if !parsed.is_finite() {
                    return Err(format!("{}: expected a finite number", field.id));
                }
                validate_range(field, parsed)?;
            }
        }
    }

    let additional = settings
        .values
        .get("additional_args")
        .map(String::as_str)
        .unwrap_or("");
    for flag in ["--api-key", "--password", "--adminpassword"] {
        let assignment = format!("{flag}=");
        if additional.split_whitespace().any(|argument| {
            argument == flag || argument.starts_with(&assignment)
        }) {
            return Err(format!(
                "additional_args: {flag} must use the encrypted credential field instead"
            ));
        }
    }
    Ok(())
}

pub fn model_argument_preview(
    settings: &ModelDefaults,
    model: &str,
    base_url: &str,
) -> Vec<ModelArgument> {
    let parsed = url::Url::parse(base_url).ok();
    let host = parsed
        .as_ref()
        .and_then(|url| url.host_str())
        .unwrap_or("127.0.0.1");
    let port = parsed
        .as_ref()
        .and_then(|url| url.port_or_known_default())
        .unwrap_or(1234);
    let mut arguments = vec![
        ModelArgument {
            flag: "--model".into(),
            value: model.into(),
            required: true,
        },
        ModelArgument {
            flag: "--host".into(),
            value: host.into(),
            required: true,
        },
        ModelArgument {
            flag: "--port".into(),
            value: port.to_string(),
            required: true,
        },
        ModelArgument {
            flag: "--api-key".into(),
            value: "<dynamisch>".into(),
            required: true,
        },
    ];
    if field_by_id("exclude_engine_arguments")
        .is_some_and(|field| settings.value(field) == "true")
    {
        return arguments;
    }
    let auto_optimize = field_by_id("auto_optimize")
        .is_some_and(|field| settings.value(field) == "true");
    if auto_optimize {
        arguments.push(ModelArgument {
            flag: "--fit".into(),
            value: "on".into(),
            required: false,
        });
        let context = field_by_id("context_length")
            .map(|field| settings.value(field))
            .unwrap_or("0");
        arguments.push(ModelArgument {
            flag: "--fit-ctx".into(),
            value: if context == "0" { "auto" } else { context }.into(),
            required: false,
        });
    }
    for field in MODEL_SETTING_FIELDS {
        if field.flag.is_empty()
            || !settings.is_enabled(field)
            || (auto_optimize && matches!(field.id, "context_length" | "gpu_offload"))
        {
            continue;
        }
        let value = settings.value(field).trim();
        match field.kind {
            ModelSettingKind::Boolean => {
                if value == "true" {
                    arguments.push(ModelArgument {
                        flag: field.flag.into(),
                        value: String::new(),
                        required: false,
                    });
                }
            }
            _ if !value.is_empty() => arguments.push(ModelArgument {
                flag: field.flag.into(),
                value: value.into(),
                required: false,
            }),
            _ => {}
        }
    }
    arguments
}

fn validate_range(field: &ModelSettingField, value: f64) -> Result<(), String> {
    if field.min.is_some_and(|min| value < min)
        || field.max.is_some_and(|max| value > max)
    {
        return Err(format!(
            "{}: value {value} is outside the allowed range {:?}..{:?}",
            field.id, field.min, field.max
        ));
    }
    Ok(())
}

fn field_by_id(id: &str) -> Option<&'static ModelSettingField> {
    MODEL_SETTING_FIELDS.iter().find(|field| field.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_cover_every_reference_section_without_personal_values() {
        let settings = ModelDefaults::default();
        assert_eq!(MODEL_SETTING_SECTIONS.len(), 9);
        assert!(MODEL_SETTING_FIELDS.iter().all(|field| {
            MODEL_SETTING_SECTIONS
                .iter()
                .any(|section| section.id == field.section)
        }));
        assert_eq!(settings.value(field_by_id("temperature").unwrap()), "0.4");
        assert_eq!(settings.value(field_by_id("k_cache_quantization").unwrap()), "f16");
        assert_eq!(settings.value(field_by_id("system_prompt").unwrap()), "");
        assert!(!settings.is_enabled(field_by_id("system_prompt").unwrap()));
        assert!(settings.is_enabled(field_by_id("cpu_threads").unwrap()));
        assert!(validate_model_defaults(&settings).is_ok());
    }

    #[test]
    fn compact_defaults_keep_only_overrides_and_optional_state() {
        let mut settings = ModelDefaults::default();
        settings.values.insert("temperature".into(), "0.4".into());
        settings.values.insert("top_k".into(), "32".into());
        settings.values.insert("system_prompt".into(), "Sei präzise.".into());
        settings.optional.insert("system_prompt".into(), true);
        settings.optional.insert("cpu_threads".into(), false);
        let compact = compact_model_defaults(&settings);
        assert!(!compact.values.contains_key("temperature"));
        assert_eq!(compact.values.get("top_k").map(String::as_str), Some("32"));
        assert_eq!(
            compact.values.get("system_prompt").map(String::as_str),
            Some("Sei präzise.")
        );
        assert_eq!(compact.optional.get("system_prompt"), Some(&true));
        assert_eq!(compact.optional.get("cpu_threads"), Some(&false));
    }

    #[test]
    fn validation_checks_ranges_choices_and_secret_arguments() {
        let mut settings = ModelDefaults::default();
        settings.values.insert("top_p".into(), "1.5".into());
        assert!(validate_model_defaults(&settings).is_err());
        settings.values.insert("top_p".into(), "0.95".into());
        settings.values.insert("model_load_mode".into(), "invalid".into());
        assert!(validate_model_defaults(&settings).is_err());
        settings.values.insert("model_load_mode".into(), "dio".into());
        settings.values.insert("additional_args".into(), "--api-key secret".into());
        settings.optional.insert("additional_args".into(), true);
        assert!(validate_model_defaults(&settings).is_err());
    }

    #[test]
    fn argument_preview_is_read_only_and_never_contains_credentials() {
        let mut settings = ModelDefaults::default();
        settings.values.insert("additional_args".into(), "--n-gpu-layers 999".into());
        settings.optional.insert("additional_args".into(), true);
        let arguments = model_argument_preview(
            &settings,
            "vendor/model",
            "http://127.0.0.1:1234/v1",
        );
        assert_eq!(arguments[0].flag, "--model");
        assert_eq!(arguments[0].value, "vendor/model");
        assert!(arguments.iter().any(|argument| argument.flag == "--threads"));
        assert!(arguments.iter().all(|argument| argument.flag != "--api-key" || argument.value == "<dynamisch>"));
        assert!(arguments.iter().all(|argument| !argument.value.contains("secret")));
        settings.values.insert("exclude_engine_arguments".into(), "true".into());
        let required = model_argument_preview(&settings, "vendor/model", "http://127.0.0.1:1234/v1");
        assert_eq!(required.len(), 4);
        assert!(required.iter().all(|argument| argument.required));
    }
}
