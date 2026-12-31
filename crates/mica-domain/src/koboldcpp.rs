use std::collections::BTreeMap;

pub type KoboldCppSettings = BTreeMap<String, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KoboldCppFieldKind {
    Text,
    Integer,
    Float,
    Boolean,
    Choice,
}

#[derive(Debug, Clone, Copy)]
pub struct KoboldCppField {
    pub id: &'static str,
    pub label: &'static str,
    pub flag: &'static str,
    pub section: &'static str,
    pub kind: KoboldCppFieldKind,
    pub default: &'static str,
    pub choices: &'static [&'static str],
    pub min: Option<f64>,
    pub max: Option<f64>,
}

const fn base(
    id: &'static str,
    label: &'static str,
    flag: &'static str,
    section: &'static str,
    kind: KoboldCppFieldKind,
    default: &'static str,
) -> KoboldCppField {
    KoboldCppField {
        id,
        label,
        flag,
        section,
        kind,
        default,
        choices: &[],
        min: None,
        max: None,
    }
}

const fn text(
    id: &'static str,
    label: &'static str,
    flag: &'static str,
    section: &'static str,
    default: &'static str,
) -> KoboldCppField {
    base(id, label, flag, section, KoboldCppFieldKind::Text, default)
}

const fn integer(
    id: &'static str,
    label: &'static str,
    flag: &'static str,
    section: &'static str,
    default: &'static str,
    min: Option<f64>,
    max: Option<f64>,
) -> KoboldCppField {
    KoboldCppField {
        min,
        max,
        ..base(
            id,
            label,
            flag,
            section,
            KoboldCppFieldKind::Integer,
            default,
        )
    }
}

const fn float(
    id: &'static str,
    label: &'static str,
    flag: &'static str,
    section: &'static str,
    default: &'static str,
    min: Option<f64>,
    max: Option<f64>,
) -> KoboldCppField {
    KoboldCppField {
        min,
        max,
        ..base(
            id,
            label,
            flag,
            section,
            KoboldCppFieldKind::Float,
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
) -> KoboldCppField {
    base(
        id,
        label,
        flag,
        section,
        KoboldCppFieldKind::Boolean,
        default,
    )
}

const fn choice(
    id: &'static str,
    label: &'static str,
    flag: &'static str,
    section: &'static str,
    default: &'static str,
    choices: &'static [&'static str],
) -> KoboldCppField {
    KoboldCppField {
        choices,
        ..base(
            id,
            label,
            flag,
            section,
            KoboldCppFieldKind::Choice,
            default,
        )
    }
}

const BATCH_SIZES: &[&str] = &[
    "-1", "16", "32", "64", "128", "256", "512", "1024", "2048", "4096",
];
const KV_CACHE_TYPES: &[&str] = &["f16", "bf16", "q8_0", "q5_1", "q4_0"];
const SPLIT_MODES: &[&str] = &["layer", "tensor"];
const JINJA_THINKING: &[&str] = &["default", "true", "false"];

pub const KOBOLDCPP_FIELDS: &[KoboldCppField] = &[
    text("executable_path", "KoboldCpp-Programm", "Binary", "start", ""),
    text("config_path", "Konfigurationsdatei", "--config", "start", ""),
    text("model_path", "GGUF-Modell", "--model", "start", ""),
    text("download_directory", "Download-Verzeichnis", "--downloaddir", "start", ""),
    boolean("launch_browser", "Browser nach dem Start öffnen", "--launch", "start", "false"),
    boolean("quiet", "Quiet Mode", "--quiet", "start", "false"),
    boolean("debug_mode", "Debug-Modus", "--debugmode", "start", "false"),
    boolean("ignore_missing_files", "Fehlende Dateien ignorieren", "--ignoremissing", "start", "false"),
    text("extra_args", "Zusätzliche CLI-Argumente (keine Passwörter)", "Weitere offizielle Flags", "start", ""),
    text("vulkan_device_ids", "Vulkan Device IDs (leer = automatisch)", "--usevulkan", "vulkan", ""),
    integer("gpu_layers", "GPU-Layer (-1 = AutoFit)", "--gpulayers", "vulkan", "-1", Some(-1.0), None),
    boolean("autofit", "AutoFit erzwingen", "--autofit", "vulkan", "false"),
    integer("autofit_padding", "AutoFit-Puffer (MB)", "--autofitpadding", "vulkan", "1024", Some(0.0), None),
    text("tensor_split", "Tensor Split (z. B. 7 3)", "--tensor_split", "vulkan", ""),
    choice("split_mode", "Split-Modus", "--splitmode", "vulkan", "layer", SPLIT_MODES),
    text("device_override", "Device Override", "--device", "vulkan", "none"),
    integer("main_gpu", "Main GPU (-1 = automatisch)", "--maingpu", "vulkan", "-1", Some(-1.0), None),
    integer("threads", "CPU-Threads (0 = automatisch)", "--threads", "vulkan", "0", Some(0.0), None),
    integer("batch_threads", "Batch-Threads (0 = wie Threads)", "--blasthreads", "vulkan", "0", Some(0.0), None),
    choice("batch_size", "Batch Size", "--batchsize", "vulkan", "512", BATCH_SIZES),
    choice("physical_batch_size", "Physical Batch Size", "--ubatchsize", "vulkan", "-1", BATCH_SIZES),
    boolean("use_mmap", "MMAP verwenden", "--usemmap", "vulkan", "false"),
    boolean("use_mlock", "MLOCK verwenden", "--usemlock", "vulkan", "false"),
    boolean("direct_io", "Direct I/O (Linux)", "--usedirectio", "vulkan", "false"),
    boolean("low_vram", "KV-Cache im RAM (Low VRAM)", "--lowvram", "vulkan", "false"),
    integer("moe_cpu_layers", "MoE-CPU-Layer (0 = aus)", "--moecpu", "vulkan", "0", Some(0.0), None),
    integer("ffn_cpu_layers", "FFN-CPU-Layer (0 = aus)", "--ffncpu", "vulkan", "0", Some(0.0), None),
    integer("moe_experts", "MoE-Experten (-1 = Modellwert)", "--moeexperts", "vulkan", "-1", Some(-1.0), None),
    text("override_tensors", "Tensor-Overrides", "--overridetensors", "vulkan", ""),
    integer("context_size", "Kontextgröße", "--contextsize", "context", "16384", Some(256.0), Some(524288.0)),
    integer("default_generation_tokens", "Standard-Generierungstoken", "--defaultgenamt", "context", "2048", Some(64.0), Some(32768.0)),
    boolean("flash_attention", "Flash Attention", "--noflashattention = aus", "context", "true"),
    choice("kv_cache_type", "KV-Cache-Typ", "--quantkv", "context", "f16", KV_CACHE_TYPES),
    boolean("fast_forwarding", "Fast Forwarding", "--nofastforward = aus", "context", "true"),
    boolean("context_shift", "Context Shift", "--noshift = aus", "context", "true"),
    boolean("allow_swa", "Sliding Window Attention", "--noswa = aus", "context", "true"),
    integer("smart_cache_slots", "SmartCache-Slots (0 = aus)", "--smartcache", "context", "0", Some(0.0), None),
    boolean("smart_context", "SmartContext (veraltet)", "--smartcontext", "context", "false"),
    integer("parallel_requests", "Parallele Anfragen (0/1 = aus)", "--parallelrequests", "context", "1", Some(0.0), Some(32.0)),
    float("rope_frequency_scale", "RoPE Frequency Scale", "--ropeconfig", "context", "0.0", Some(0.0), None),
    float("rope_frequency_base", "RoPE Frequency Base", "--ropeconfig", "context", "10000.0", Some(0.0), None),
    integer("override_native_context", "Native Kontextlänge (0 = Modellwert)", "--overridenativecontext", "context", "0", Some(0.0), None),
    text("override_kv", "GGUF-Metadaten-Overrides", "--overridekv", "context", ""),
    integer("swa_padding", "SWA-Padding-Token", "--swapadding", "context", "0", Some(0.0), None),
    text("chat_adapter", "Chat-Adapter", "--chatcompletionsadapter", "chat", "AutoGuess"),
    boolean("jinja", "Jinja Chat Template", "--jinja", "chat", "false"),
    boolean("jinja_tools", "Jinja für Tool-Calls", "--jinja_tools", "chat", "false"),
    text("jinja_template", "Jinja-Template-Datei", "--jinjatemplate", "chat", ""),
    text("jinja_kwargs", "Jinja-Kwargs (JSON-Objekt)", "--jinja_kwargs", "chat", "{}"),
    choice("jinja_thinking", "Jinja Thinking", "--jinjathink", "chat", "default", JINJA_THINKING),
    text("default_parameters_json", "Standard-Parameter (JSON-Objekt)", "--gendefaults", "chat", "{}"),
    boolean("overwrite_default_parameters", "Standard-Parameter überschreiben", "--gendefaultsoverwrite", "chat", "false"),
    text("draft_model_path", "Draft-Modell", "--draftmodel", "chat", ""),
    integer("draft_amount", "Draft-Token (0 = aus)", "--draftamount", "chat", "4", Some(0.0), None),
    integer("draft_gpu_layers", "Draft-GPU-Layer", "--draftgpulayers", "chat", "999", Some(0.0), None),
    text("draft_gpu_split", "Draft-Tensor-Split", "--draftgpusplit", "chat", ""),
    boolean("use_mtp", "MTP verwenden", "--usemtp", "chat", "false"),
    boolean("enable_guidance", "Classifier-Free Guidance", "--enableguidance", "chat", "false"),
    text("lora_path", "LoRA-Datei", "--lora", "chat", ""),
    float("lora_multiplier", "LoRA-Multiplikator", "--loramult", "chat", "1.0", Some(0.0), None),
    text("mmproj_path", "MMProj-Datei", "--mmproj", "chat", ""),
    boolean("mmproj_cpu", "MMProj auf CPU", "--mmprojcpu", "chat", "false"),
    integer("vision_max_resolution", "Vision-Maximalauflösung", "--visionmaxres", "chat", "1024", Some(512.0), Some(2048.0)),
    integer("vision_min_tokens", "Vision-Min-Token (-1 = Modellwert)", "--visionmintokens", "chat", "-1", Some(-1.0), None),
    integer("vision_max_tokens", "Vision-Max-Token (-1 = Modellwert)", "--visionmaxtokens", "chat", "-1", Some(-1.0), None),
    text("host", "Host", "--host", "network", "127.0.0.1"),
    integer("port", "Port", "--port", "network", "5001", Some(1.0), Some(65535.0)),
    integer("max_request_size_mb", "Maximale Request-Größe (MB)", "--maxrequestsize", "network", "32", Some(1.0), None),
    integer("request_timeout_seconds", "Request-Timeout (s)", "--reqtimeout", "network", "600", Some(0.0), None),
    integer("multiuser_queue", "Multiuser-Queue", "--multiuser", "network", "10", Some(0.0), None),
    text("ssl_certificate_path", "SSL-Zertifikat (PEM)", "--ssl", "network", ""),
    text("ssl_key_path", "SSL-Schlüssel (PEM)", "--ssl", "network", ""),
    boolean("no_certify", "Zertifikatsprüfung deaktivieren (unsicher)", "--nocertify", "network", "false"),
];

pub fn default_koboldcpp_settings() -> KoboldCppSettings {
    BTreeMap::new()
}

pub fn koboldcpp_form_settings(settings: &KoboldCppSettings) -> KoboldCppSettings {
    KOBOLDCPP_FIELDS
        .iter()
        .map(|field| {
            (
                field.id.to_string(),
                koboldcpp_value(settings, field).to_string(),
            )
        })
        .collect()
}

pub fn compact_koboldcpp_settings(settings: &KoboldCppSettings) -> KoboldCppSettings {
    settings
        .iter()
        .filter(|(id, value)| {
            field_by_id(id).is_none_or(|field| value.as_str() != field.default)
        })
        .map(|(id, value)| (id.clone(), value.clone()))
        .collect()
}

pub fn koboldcpp_value<'a>(
    settings: &'a KoboldCppSettings,
    field: &'static KoboldCppField,
) -> &'a str {
    settings
        .get(field.id)
        .map(String::as_str)
        .unwrap_or(field.default)
}

pub fn koboldcpp_api_base_url(settings: &KoboldCppSettings) -> String {
    let certificate = value_by_id(settings, "ssl_certificate_path").trim();
    let key = value_by_id(settings, "ssl_key_path").trim();
    let scheme = if !certificate.is_empty() && !key.is_empty() {
        "https"
    } else {
        "http"
    };
    let raw_host = value_by_id(settings, "host").trim();
    let host = if raw_host.contains(':')
        && !(raw_host.starts_with('[') && raw_host.ends_with(']'))
    {
        format!("[{raw_host}]")
    } else {
        raw_host.to_string()
    };
    format!(
        "{scheme}://{host}:{}/v1",
        value_by_id(settings, "port").trim()
    )
}

pub fn validate_koboldcpp(settings: &KoboldCppSettings) -> Result<(), String> {
    for field in KOBOLDCPP_FIELDS {
        let value = koboldcpp_value(settings, field).trim();
        if value.chars().any(char::is_control) {
            return Err(format!("{}: control characters are not allowed", field.id));
        }
        match field.kind {
            KoboldCppFieldKind::Text => {}
            KoboldCppFieldKind::Boolean => {
                if value != "true" && value != "false" {
                    return Err(format!("{}: expected true or false", field.id));
                }
            }
            KoboldCppFieldKind::Choice => {
                if !field.choices.contains(&value) {
                    return Err(format!(
                        "{}: expected one of {}",
                        field.id,
                        field.choices.join(", ")
                    ));
                }
            }
            KoboldCppFieldKind::Integer => {
                let parsed = value
                    .parse::<i64>()
                    .map_err(|_| format!("{}: expected an integer", field.id))?;
                validate_range(field, parsed as f64)?;
            }
            KoboldCppFieldKind::Float => {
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

    let host = value_by_id(settings, "host").trim();
    if host.is_empty() || host.contains("://") || host.chars().any(char::is_whitespace) {
        return Err("host: expected a valid host name or IP address".into());
    }

    for id in ["jinja_kwargs", "default_parameters_json"] {
        let value = value_by_id(settings, id).trim();
        if value.is_empty() {
            continue;
        }
        let parsed: serde_json::Value = serde_json::from_str(value)
            .map_err(|error| format!("{id}: invalid JSON: {error}"))?;
        if !parsed.is_object() {
            return Err(format!("{id}: expected a JSON object"));
        }
    }

    let certificate = value_by_id(settings, "ssl_certificate_path").trim();
    let key = value_by_id(settings, "ssl_key_path").trim();
    if certificate.is_empty() != key.is_empty() {
        return Err("ssl: certificate and key must be configured together".into());
    }
    if value_by_id(settings, "use_mmap") == "true"
        && value_by_id(settings, "direct_io") == "true"
    {
        return Err("use_mmap and direct_io cannot be enabled together".into());
    }
    let extra_args = value_by_id(settings, "extra_args");
    for flag in ["--password", "--adminpassword"] {
        let assignment = format!("{flag}=");
        if extra_args
            .split_whitespace()
            .any(|argument| argument == flag || argument.starts_with(&assignment))
        {
            return Err(format!(
                "extra_args: {flag} must use the encrypted credential field instead"
            ));
        }
    }
    Ok(())
}

fn validate_range(field: &KoboldCppField, value: f64) -> Result<(), String> {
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

fn field_by_id(id: &str) -> Option<&'static KoboldCppField> {
    KOBOLDCPP_FIELDS.iter().find(|field| field.id == id)
}

fn value_by_id<'a>(settings: &'a KoboldCppSettings, id: &str) -> &'a str {
    let field = field_by_id(id).expect("KoboldCpp field id must exist");
    koboldcpp_value(settings, field)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_koboldcpp_documentation() {
        let settings = default_koboldcpp_settings();
        assert!(settings.is_empty());
        assert_eq!(value_by_id(&settings, "port"), "5001");
        assert_eq!(value_by_id(&settings, "context_size"), "16384");
        assert_eq!(value_by_id(&settings, "gpu_layers"), "-1");
        assert_eq!(value_by_id(&settings, "kv_cache_type"), "f16");
        assert_eq!(value_by_id(&settings, "vulkan_device_ids"), "");
        assert_eq!(
            koboldcpp_api_base_url(&settings),
            "http://127.0.0.1:5001/v1"
        );
        assert!(validate_koboldcpp(&settings).is_ok());
    }

    #[test]
    fn compact_settings_only_store_overrides() {
        let mut form = koboldcpp_form_settings(&default_koboldcpp_settings());
        form.insert("gpu_layers".into(), "42".into());
        form.insert("model_path".into(), "C:/models/example.gguf".into());
        let compact = compact_koboldcpp_settings(&form);
        assert_eq!(compact.len(), 2);
        assert_eq!(compact.get("gpu_layers").map(String::as_str), Some("42"));
        assert!(!compact.contains_key("port"));
        assert_eq!(value_by_id(&compact, "port"), "5001");
    }

    #[test]
    fn validation_rejects_invalid_ranges_choices_and_json() {
        let mut settings = default_koboldcpp_settings();
        settings.insert("port".into(), "0".into());
        assert!(validate_koboldcpp(&settings).is_err());

        settings.insert("port".into(), "5001".into());
        settings.insert("kv_cache_type".into(), "q2_k".into());
        assert!(validate_koboldcpp(&settings).is_err());

        settings.insert("kv_cache_type".into(), "f16".into());
        settings.insert("jinja_kwargs".into(), "[]".into());
        assert!(validate_koboldcpp(&settings).is_err());

        settings.insert("jinja_kwargs".into(), "{}".into());
        settings.insert("extra_args".into(), "--password secret".into());
        assert!(validate_koboldcpp(&settings).is_err());
    }

    #[test]
    fn validation_checks_ssl_pairs_and_memory_flags() {
        let mut settings = default_koboldcpp_settings();
        settings.insert("ssl_certificate_path".into(), "cert.pem".into());
        assert!(validate_koboldcpp(&settings).is_err());

        settings.insert("ssl_key_path".into(), "key.pem".into());
        assert!(validate_koboldcpp(&settings).is_ok());
        assert_eq!(
            koboldcpp_api_base_url(&settings),
            "https://127.0.0.1:5001/v1"
        );

        settings.insert("use_mmap".into(), "true".into());
        settings.insert("direct_io".into(), "true".into());
        assert!(validate_koboldcpp(&settings).is_err());
    }
}
