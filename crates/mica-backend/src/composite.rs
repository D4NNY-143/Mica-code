use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use mica_domain::chat::{Message, ToolCall, ToolCatalog, ToolDefinition, ToolOutput};

use crate::engine::{ToolError, ToolExecutor};

#[derive(Clone, Default)]
pub struct CompositeTools {
    executors: Vec<Arc<dyn ToolExecutor>>,
}

impl CompositeTools {
    pub fn new(executors: Vec<Arc<dyn ToolExecutor>>) -> Self {
        Self { executors }
    }

    pub fn push(&mut self, executor: Arc<dyn ToolExecutor>) {
        self.executors.push(executor);
    }
}

#[async_trait]
impl ToolExecutor for CompositeTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(self.list_tool_catalog().await?.tools)
    }

    async fn list_tool_catalog(&self) -> Result<ToolCatalog, ToolError> {
        let mut combined = ToolCatalog::default();
        let mut names = HashSet::new();
        for executor in &self.executors {
            let catalog = executor.list_tool_catalog().await?;
            for tool in catalog.tools {
                if !names.insert(tool.name.clone()) {
                    return Err(ToolError::new(format!(
                        "duplicate tool name '{}' in composite catalog",
                        tool.name
                    )));
                }
                combined.tools.push(tool);
            }
            combined.instructions.extend(catalog.instructions);
        }
        Ok(combined)
    }

    async fn begin_step(&self, step: usize) -> Result<(), ToolError> {
        for executor in &self.executors {
            executor.begin_step(step).await?;
        }
        Ok(())
    }

    async fn context_messages(&self) -> Vec<Message> {
        let mut messages = Vec::new();
        for executor in &self.executors {
            messages.extend(executor.context_messages().await);
        }
        messages
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let mut owners = self
            .executors
            .iter()
            .filter(|executor| executor.owns_tool(&call.name));
        let Some(owner) = owners.next() else {
            return Err(ToolError::new(format!(
                "tool '{}' is not available",
                call.name
            )));
        };
        if owners.next().is_some() {
            return Err(ToolError::new(format!(
                "tool '{}' has more than one executor",
                call.name
            )));
        }
        owner.call_tool(call).await
    }

    fn owns_tool(&self, name: &str) -> bool {
        self.executors
            .iter()
            .any(|executor| executor.owns_tool(name))
    }
}

#[cfg(test)]
mod tests {
    use mica_domain::chat::ToolCall;
    use serde_json::json;

    use super::*;

    struct Stub {
        name: &'static str,
    }

    #[async_trait]
    impl ToolExecutor for Stub {
        async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
            Ok(vec![ToolDefinition {
                name: self.name.into(),
                description: "stub".into(),
                parameters: json!({"type": "object"}),
            }])
        }

        async fn call_tool(&self, _call: &ToolCall) -> Result<ToolOutput, ToolError> {
            Ok(ToolOutput::text(self.name))
        }

        fn owns_tool(&self, name: &str) -> bool {
            name == self.name
        }
    }

    #[tokio::test]
    async fn routes_to_the_owner_and_rejects_duplicate_catalog_names() {
        let tools = CompositeTools::new(vec![
            Arc::new(Stub { name: "one" }),
            Arc::new(Stub { name: "two" }),
        ]);
        let call = ToolCall {
            id: "call".into(),
            name: "two".into(),
            arguments: "{}".into(),
        };
        assert_eq!(tools.call_tool(&call).await.unwrap().content, "two");
        assert_eq!(tools.list_tools().await.unwrap().len(), 2);

        let duplicate = CompositeTools::new(vec![
            Arc::new(Stub { name: "same" }),
            Arc::new(Stub { name: "same" }),
        ]);
        assert!(duplicate.list_tools().await.is_err());
    }
}
