mod markdown;
mod security;

pub use markdown::{CodeBlock, MarkdownBlock, parse_markdown};
pub use security::{
    ChartError, ChartKind, ValidatedMermaid, ValidatedVega, validate_mermaid, validate_vega,
};

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartSettings {
    pub max_input_bytes: usize,
    pub output_dir: PathBuf,
    pub allow_external_data: Vec<String>,
}

impl Default for ChartSettings {
    fn default() -> Self {
        Self {
            max_input_bytes: 262_144,
            output_dir: PathBuf::from("inline-charts"),
            allow_external_data: Vec::new(),
        }
    }
}

impl ChartSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !(1_024..=16_777_216).contains(&self.max_input_bytes) {
            return Err("charts.max_input_bytes must be between 1024 and 16777216".into());
        }
        validate_relative_output_dir(&self.output_dir)?;
        let mut origins = std::collections::HashSet::new();
        for origin in &self.allow_external_data {
            let parsed = url::Url::parse(origin)
                .map_err(|_| format!("invalid chart origin: {origin}"))?;
            if parsed.scheme() != "http" && parsed.scheme() != "https" {
                return Err(format!("chart origin must use HTTP(S): {origin}"));
            }
            if parsed.origin().ascii_serialization() != *origin {
                return Err(format!(
                    "chart origin must be exact and without path or trailing slash: {origin}"
                ));
            }
            if !origins.insert(origin) {
                return Err(format!("duplicate chart origin: {origin}"));
            }
        }
        Ok(())
    }
}

fn validate_relative_output_dir(path: &Path) -> Result<(), String> {
    let text = path.to_string_lossy();
    if text.trim().is_empty() {
        return Err("charts.output_dir must not be empty".into());
    }
    if path.is_absolute()
        || text.starts_with(['/', '\\'])
        || text.as_bytes().get(1) == Some(&b':')
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err("charts.output_dir must stay relative to the session workspace".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_directory_cannot_escape_the_workspace() {
        let mut settings = ChartSettings::default();
        settings.output_dir = PathBuf::from("../outside");
        assert!(settings.validate().is_err());
        settings.output_dir = PathBuf::from("/tmp/outside");
        assert!(settings.validate().is_err());
        settings.output_dir = PathBuf::from("charts/daily");
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn external_origins_must_be_exact() {
        let mut settings = ChartSettings::default();
        settings.allow_external_data = vec!["https://example.com/".into()];
        assert!(settings.validate().is_err());
        settings.allow_external_data = vec!["https://example.com".into()];
        assert!(settings.validate().is_ok());
    }
}
