use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::charts::ChartSettings;
use crate::chat::ReasoningEffort;
use crate::koboldcpp::{
    KoboldCppSettings, default_koboldcpp_settings, validate_koboldcpp,
};
use crate::model_settings::{
    ModelDefaults, compact_model_defaults, validate_model_defaults,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    LmStudio,
    Mistral,
    OpenRouter,
    ClinePass,
}

impl ProviderKind {
    pub const ALL: [Self; 4] = [Self::LmStudio, Self::Mistral, Self::OpenRouter, Self::ClinePass];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LmStudio => "lm-studio",
            Self::Mistral => "mistral",
            Self::OpenRouter => "openrouter",
            Self::ClinePass => "clinepass",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::LmStudio => "LM Studio",
            Self::Mistral => "Mistral Pro (API)",
            Self::OpenRouter => "OpenRouter",
            Self::ClinePass => "ClinePass",
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::LmStudio => "http://127.0.0.1:1234/v1",
            Self::Mistral => "https://api.mistral.ai/v1",
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::ClinePass => "https://api.cline.bot/api/v1",
        }
    }

    pub fn credential_env(self) -> &'static str {
        match self {
            Self::LmStudio => "LMSTUDIO_API_TOKEN",
            Self::Mistral => "MISTRAL_API_KEY",
            Self::OpenRouter => "OPENROUTER_API_KEY",
            Self::ClinePass => "CLINE_API_KEY",
        }
    }

    pub fn billing(self) -> BillingKind {
        match self {
            Self::LmStudio => BillingKind::Local,
            Self::Mistral | Self::ClinePass => BillingKind::Subscription,
            Self::OpenRouter => BillingKind::Metered,
        }
    }
}

impl fmt::Display for ProviderKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BillingKind {
    Local,
    Metered,
    Subscription,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderSettings {
    pub base_url: String,
    pub model: String,
    pub enabled: bool,
}

impl ProviderSettings {
    fn new(kind: ProviderKind) -> Self {
        Self {
            base_url: kind.default_base_url().to_string(),
            model: String::new(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemePreference {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemePreference {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Hell",
            Self::Dark => "Dunkel",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum McpAuth {
    None,
    Bearer { env: String },
    Header { name: String, env: String },
}

impl McpAuth {
    pub fn credential_env(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Bearer { env } | Self::Header { env, .. } => Some(env),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub auth: McpAuth,
}

impl McpServerConfig {
    pub fn exa() -> Self {
        Self {
            id: "exa".into(),
            name: "Exa Websearch".into(),
            url: "https://mcp.exa.ai/mcp".into(),
            enabled: false,
            auth: McpAuth::Header {
                name: "x-api-key".into(),
                env: "EXA_API_KEY".into(),
            },
        }
    }

    pub fn huggingface() -> Self {
        Self {
            id: "huggingface".into(),
            name: "Hugging Face".into(),
            url: "https://huggingface.co/mcp".into(),
            enabled: false,
            auth: McpAuth::Bearer {
                env: "HF_TOKEN".into(),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub selected_provider: ProviderKind,
    pub providers: BTreeMap<ProviderKind, ProviderSettings>,
    pub mcp_servers: Vec<McpServerConfig>,
    pub charts: ChartSettings,
    #[serde(
        default = "default_koboldcpp_settings",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub koboldcpp: KoboldCppSettings,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_defaults: BTreeMap<ProviderKind, BTreeMap<String, ModelDefaults>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hidden_models: BTreeMap<ProviderKind, BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "ReasoningEffort::is_auto")]
    pub reasoning_effort: ReasoningEffort,
    pub theme: ThemePreference,
}

impl Default for AppConfig {
    fn default() -> Self {
        let providers = ProviderKind::ALL
            .into_iter()
            .map(|kind| (kind, ProviderSettings::new(kind)))
            .collect();
        Self {
            selected_provider: ProviderKind::LmStudio,
            providers,
            mcp_servers: vec![McpServerConfig::exa(), McpServerConfig::huggingface()],
            charts: ChartSettings::default(),
            koboldcpp: default_koboldcpp_settings(),
            model_defaults: BTreeMap::new(),
            hidden_models: BTreeMap::new(),
            reasoning_effort: ReasoningEffort::Auto,
            theme: ThemePreference::System,
        }
    }
}

impl AppConfig {
    pub fn load(paths: &AppPaths) -> Result<Self, ConfigError> {
        let path = paths.config_file();
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = fs::read(&path)?;
        let config = serde_json::from_slice(&bytes)
            .map_err(|error| ConfigError::Invalid(format!("{}: {error}", path.display())))?;
        Ok(config)
    }

    pub fn save(&self, paths: &AppPaths) -> Result<(), ConfigError> {
        fs::create_dir_all(paths.config_dir())?;
        let bytes = serde_json::to_vec_pretty(self)?;
        fs::write(paths.config_file(), bytes)?;
        Ok(())
    }

    pub fn provider(&self, kind: ProviderKind) -> ProviderSettings {
        self.providers
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| ProviderSettings::new(kind))
    }

    pub fn provider_mut(&mut self, kind: ProviderKind) -> &mut ProviderSettings {
        self.providers
            .entry(kind)
            .or_insert_with(|| ProviderSettings::new(kind))
    }

    pub fn model_defaults(&self, kind: ProviderKind, model: &str) -> ModelDefaults {
        self.model_defaults
            .get(&kind)
            .and_then(|models| models.get(model))
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_model_defaults(
        &mut self,
        kind: ProviderKind,
        model: &str,
        settings: &ModelDefaults,
    ) {
        let compact = compact_model_defaults(settings);
        let models = self.model_defaults.entry(kind).or_default();
        if compact.is_empty() {
            models.remove(model);
        } else {
            models.insert(model.to_string(), compact);
        }
        if models.is_empty() {
            self.model_defaults.remove(&kind);
        }
    }

    pub fn is_model_hidden(&self, kind: ProviderKind, model: &str) -> bool {
        self.hidden_models
            .get(&kind)
            .is_some_and(|models| models.contains(model))
    }

    pub fn set_model_hidden(&mut self, kind: ProviderKind, model: &str, hidden: bool) {
        if model.trim().is_empty() {
            return;
        }
        let models = self.hidden_models.entry(kind).or_default();
        if hidden {
            models.insert(model.to_string());
        } else {
            models.remove(model);
        }
        if models.is_empty() {
            self.hidden_models.remove(&kind);
        }
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        for (kind, provider) in &self.providers {
            if provider.enabled {
                let url = url::Url::parse(&provider.base_url).map_err(|error| {
                    ConfigError::Invalid(format!("{kind}: invalid base URL: {error}"))
                })?;
                if url.scheme() != "http" && url.scheme() != "https" {
                    return Err(ConfigError::Invalid(format!(
                        "{kind}: only HTTP(S) provider URLs are supported"
                    )));
                }
            }
        }
        for server in &self.mcp_servers {
            if server.id.trim().is_empty() || server.name.trim().is_empty() {
                return Err(ConfigError::Invalid("MCP id and name must not be empty".into()));
            }
            let url = url::Url::parse(&server.url)
                .map_err(|error| ConfigError::Invalid(format!("MCP {}: {error}", server.id)))?;
            if url.scheme() != "http" && url.scheme() != "https" {
                return Err(ConfigError::Invalid(format!(
                    "MCP {}: only HTTP(S) Streamable HTTP URLs are supported",
                    server.id
                )));
            }
        }
        for (kind, models) in &self.model_defaults {
            for (model, settings) in models {
                validate_model_defaults(settings).map_err(|error| {
                    ConfigError::Invalid(format!("{kind} model {model}: {error}"))
                })?;
            }
        }
        for (kind, models) in &self.hidden_models {
            if models.is_empty()
                || models.iter().any(|model| {
                    model.trim().is_empty() || model.chars().any(|character| character.is_control())
                })
            {
                return Err(ConfigError::Invalid(format!(
                    "{kind}: hidden model ids must be non-empty and contain no control characters"
                )));
            }
        }
        validate_koboldcpp(&self.koboldcpp).map_err(ConfigError::Invalid)?;
        self.charts.validate().map_err(ConfigError::Invalid)
    }
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    config_dir: PathBuf,
    data_dir: PathBuf,
}

impl AppPaths {
    pub fn new() -> Result<Self, ConfigError> {
        let dirs = ProjectDirs::from("org", "Mica", "Mica-code")
            .ok_or_else(|| ConfigError::Invalid("could not determine Mica-code app directories".into()))?;
        Ok(Self {
            config_dir: dirs.config_dir().to_path_buf(),
            data_dir: dirs.data_dir().to_path_buf(),
        })
    }

    pub fn from_dirs(config_dir: PathBuf, data_dir: PathBuf) -> Self {
        Self { config_dir, data_dir }
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }

    pub fn sessions_dir(&self) -> PathBuf {
        self.data_dir.join("sessions")
    }

    pub fn tools_dir(&self) -> PathBuf {
        self.data_dir
            .parent()
            .unwrap_or(&self.data_dir)
            .join("tools")
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("invalid configuration: {0}")]
    Invalid(String),
}

#[derive(Debug, thiserror::Error)]
pub enum CredentialError {
    #[error("credential store: {0}")]
    Store(String),
    #[error("invalid credential: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone)]
pub struct CredentialStore {
    service: String,
}

impl Default for CredentialStore {
    fn default() -> Self {
        Self {
            service: "org.mica.code".into(),
        }
    }
}

impl CredentialStore {
    pub fn get(&self, key: &str) -> Result<Option<String>, CredentialError> {
        validate_key(key)?;
        let entry = keyring::Entry::new(&self.service, key)
            .map_err(|error| CredentialError::Store(error.to_string()))?;
        match entry.get_password() {
            Ok(value) => return Ok(Some(value)),
            Err(keyring::Error::NoEntry) => {}
            Err(error) => return Err(CredentialError::Store(error.to_string())),
        }
        Ok(std::env::var(key).ok().filter(|value| !value.trim().is_empty()))
    }

    pub fn set(&self, key: &str, value: &str) -> Result<(), CredentialError> {
        validate_key(key)?;
        if value.trim().is_empty() || value.chars().any(|character| character.is_control()) {
            return Err(CredentialError::Invalid(
                "secret must be non-empty and contain no control characters".into(),
            ));
        }
        let value = value.trim();
        let entry = keyring::Entry::new(&self.service, key)
            .map_err(|error| CredentialError::Store(error.to_string()))?;
        entry
            .set_password(value)
            .map_err(|error| CredentialError::Store(error.to_string()))?;
        let verification = keyring::Entry::new(&self.service, key)
            .map_err(|error| CredentialError::Store(error.to_string()))?;
        match verification.get_password() {
            Ok(stored) if stored == value => Ok(()),
            Ok(_) => Err(CredentialError::Store(
                "credential read-back did not match".into(),
            )),
            Err(error) => Err(CredentialError::Store(format!(
                "credential read-back failed: {error}"
            ))),
        }
    }

    pub fn delete(&self, key: &str) -> Result<(), CredentialError> {
        validate_key(key)?;
        let entry = keyring::Entry::new(&self.service, key)
            .map_err(|error| CredentialError::Store(error.to_string()))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(CredentialError::Store(error.to_string())),
        }
    }
}

fn validate_key(key: &str) -> Result<(), CredentialError> {
    if key.trim().is_empty()
        || key.chars().any(|character| character.is_control())
        || !key
            .chars()
            .all(|character| character.is_ascii_uppercase() || character.is_ascii_digit() || character == '_')
    {
        return Err(CredentialError::Invalid(
            "credential names must be uppercase environment-style identifiers".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_separate_from_deepseek_and_contain_no_secrets() {
        let config = AppConfig::default();
        assert_eq!(config.selected_provider, ProviderKind::LmStudio);
        assert_eq!(config.providers.len(), 4);
        assert_eq!(config.mcp_servers.len(), 2);
        let serialized = serde_json::to_string(&config).unwrap();
        assert!(!serialized.contains("apiKey"));
        assert!(!serialized.contains("deepseek-harness"));
    }

    #[test]
    fn config_round_trip_uses_a_dedicated_file() {
        let root = std::env::temp_dir().join(format!("mica-config-test-{}", uuid::Uuid::new_v4()));
        let paths = AppPaths::from_dirs(root.join("config"), root.join("data"));
        let mut config = AppConfig::default();
        config.selected_provider = ProviderKind::OpenRouter;
        config.theme = ThemePreference::Dark;
        config.reasoning_effort = ReasoningEffort::Max;
        config.provider_mut(ProviderKind::OpenRouter).model = "openai/gpt-5".into();
        config.set_model_hidden(ProviderKind::OpenRouter, "vendor/hidden", true);
        config.koboldcpp.insert("gpu_layers".into(), "42".into());
        config
            .koboldcpp
            .insert("model_path".into(), "C:/models/example.gguf".into());
        config.save(&paths).unwrap();
        let loaded = AppConfig::load(&paths).unwrap();
        assert_eq!(loaded.selected_provider, ProviderKind::OpenRouter);
        assert_eq!(loaded.theme, ThemePreference::Dark);
        assert_eq!(loaded.reasoning_effort, ReasoningEffort::Max);
        assert_eq!(loaded.provider(ProviderKind::OpenRouter).model, "openai/gpt-5");
        assert!(loaded.is_model_hidden(ProviderKind::OpenRouter, "vendor/hidden"));
        assert_eq!(
            loaded.koboldcpp.get("gpu_layers").map(String::as_str),
            Some("42")
        );
        assert_eq!(
            loaded.koboldcpp.get("model_path").map(String::as_str),
            Some("C:/models/example.gguf")
        );
        assert_eq!(paths.config_file(), root.join("config/config.json"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_provider_entries_use_their_defaults() {
        let mut value = serde_json::to_value(AppConfig::default()).unwrap();
        value
            .get_mut("providers")
            .and_then(serde_json::Value::as_object_mut)
            .unwrap()
            .remove("mistral");
        value.as_object_mut().unwrap().remove("koboldcpp");
        value.as_object_mut().unwrap().remove("model_defaults");
        let config: AppConfig = serde_json::from_value(value).unwrap();
        let provider = config.provider(ProviderKind::Mistral);
        assert_eq!(provider.base_url, "https://api.mistral.ai/v1");
        assert!(provider.model.is_empty());
        assert_eq!(
            crate::koboldcpp::koboldcpp_api_base_url(&config.koboldcpp),
            "http://127.0.0.1:5001/v1"
        );
        assert!(config.validate().is_ok());
    }

    #[test]
    fn model_defaults_are_isolated_by_provider_and_model() {
        let mut config = AppConfig::default();
        let mut first = ModelDefaults::default();
        first.values.insert("top_k".into(), "32".into());
        first.optional.insert("system_prompt".into(), true);
        first
            .values
            .insert("system_prompt".into(), "Sei präzise.".into());
        config.set_model_defaults(ProviderKind::LmStudio, "vendor/a", &first);
        config.set_model_defaults(ProviderKind::LmStudio, "vendor/b", &ModelDefaults::default());
        config.set_model_defaults(ProviderKind::OpenRouter, "vendor/a", &ModelDefaults::default());

        assert_eq!(
            config
                .model_defaults(ProviderKind::LmStudio, "vendor/a")
                .values
                .get("top_k")
                .map(String::as_str),
            Some("32")
        );
        assert!(config
            .model_defaults(ProviderKind::LmStudio, "vendor/b")
            .is_empty());
        assert!(config
            .model_defaults(ProviderKind::OpenRouter, "vendor/a")
            .is_empty());
        assert!(config.validate().is_ok());
    }

    #[test]
    fn hidden_models_are_scoped_and_empty_entries_are_compacted() {
        let mut config = AppConfig::default();
        config.set_model_hidden(ProviderKind::Mistral, "vendor/a", true);
        config.set_model_hidden(ProviderKind::OpenRouter, "vendor/a", true);
        assert!(config.is_model_hidden(ProviderKind::Mistral, "vendor/a"));
        assert!(config.is_model_hidden(ProviderKind::OpenRouter, "vendor/a"));
        assert!(!config.is_model_hidden(ProviderKind::LmStudio, "vendor/a"));
        config.set_model_hidden(ProviderKind::Mistral, "vendor/a", false);
        assert!(!config.hidden_models.contains_key(&ProviderKind::Mistral));
        assert!(config.validate().is_ok());
    }

    #[test]
    fn credential_backend_persists_beyond_a_single_entry() {
        let persistence = keyring::default::default_credential_builder().persistence();
        assert!(matches!(
            persistence,
            keyring::credential::CredentialPersistence::UntilDelete
        ));
    }

    #[test]
    fn credential_names_are_validated() {
        assert!(validate_key("MISTRAL_API_KEY").is_ok());
        assert!(validate_key("mistral-key").is_err());
        assert!(validate_key("BAD KEY").is_err());
    }
}
