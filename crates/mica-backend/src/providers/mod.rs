mod lm_studio;
mod openai;

pub use lm_studio::LmStudioProvider;
pub use openai::OpenAiProvider;

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use futures::Stream;
use mica_domain::chat::{ChatRequest, ModelInfo, ProviderEvent};
use mica_domain::config::{CredentialStore, ProviderKind, ProviderSettings};

pub type ProviderStream = Pin<
    Box<dyn Stream<Item = Result<ProviderEvent, ProviderError>> + Send + 'static>,
>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderError(pub String);

impl ProviderError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ProviderError {}

impl From<reqwest::Error> for ProviderError {
    fn from(error: reqwest::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<serde_json::Error> for ProviderError {
    fn from(error: serde_json::Error) -> Self {
        Self(error.to_string())
    }
}

#[async_trait]
pub trait ModelProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError>;

    async fn stream_chat(&self, request: ChatRequest) -> Result<ProviderStream, ProviderError>;

    async fn stream_chat_fallback(
        &self,
        request: ChatRequest,
    ) -> Result<ProviderStream, ProviderError> {
        self.stream_chat(request).await
    }

    fn reset_cache(&self) {}
}

pub fn provider_from_settings(
    kind: ProviderKind,
    settings: &ProviderSettings,
    credentials: &CredentialStore,
) -> Result<Arc<dyn ModelProvider>, ProviderError> {
    let api_key = credentials
        .get(kind.credential_env())
        .map_err(|error| ProviderError::new(error.to_string()))?;
    match kind {
        ProviderKind::LmStudio => Ok(Arc::new(LmStudioProvider::new(settings, api_key)?)),
        ProviderKind::Mistral | ProviderKind::OpenRouter | ProviderKind::ClinePass => {
            if api_key.as_deref().is_none_or(str::is_empty) {
                return Err(ProviderError::new(format!(
                    "{} requires {} in the Mica-code credential store or environment",
                    kind.display_name(),
                    kind.credential_env()
                )));
            }
            Ok(Arc::new(OpenAiProvider::new(kind, settings, api_key)?))
        }
    }
}
