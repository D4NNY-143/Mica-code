use std::sync::Arc;

use async_trait::async_trait;
use mica_domain::chat::{ToolCall, ToolDefinition, ToolOutput};
use mica_domain::skills::{skill_by_name, skill_is_available};
use serde_json::{Value, json};

use crate::engine::{ToolError, ToolExecutor};

#[derive(Clone)]
pub struct SkillTools {
    inner: Arc<dyn ToolExecutor>,
}

impl SkillTools {
    pub fn new(inner: Arc<dyn ToolExecutor>) -> Self {
        Self { inner }
    }

    async fn load(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        let value: Value = serde_json::from_str(&call.arguments)
            .map_err(|error| ToolError::new(format!("skill arguments are not valid JSON: {error}")))?;
        let object = value
            .as_object()
            .ok_or_else(|| ToolError::new("skill arguments must be a JSON object"))?;
        if object.keys().any(|key| key != "name") {
            return Err(ToolError::new("skill accepts only the 'name' argument"));
        }
        let name = object
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::new("missing string argument 'name'"))?;
        let skill = skill_by_name(name)
            .ok_or_else(|| ToolError::new(format!("unknown or invalid skill name '{name}'")))?;
        let tools = self.inner.list_tools().await?;
        if !skill_is_available(skill, &tools) {
            return Err(ToolError::new(format!(
                "skill '{}' is unavailable because its required tools are not in the current catalog",
                skill.name
            )));
        }
        Ok(ToolOutput::text(format!(
            "<skill_content name=\"{}\">\n<skill_instructions>\n{}\n</skill_instructions>\n</skill_content>",
            skill.name,
            skill.instructions.trim()
        )))
    }
}

#[async_trait]
impl ToolExecutor for SkillTools {
    async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
        Ok(vec![ToolDefinition {
            name: "skill".into(),
            description: "Load a built-in skill by exact kebab-case name after checking that its required tools are available. Returns instructions only; no external process or file loader is started.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "minLength": 1,
                        "maxLength": 64,
                        "pattern": "^[a-z0-9]+(?:-[a-z0-9]+)*$"
                    }
                },
                "required": ["name"],
                "additionalProperties": false
            }),
        }])
    }

    async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        if call.name != "skill" {
            return Err(ToolError::new(format!(
                "tool '{}' is not available from the skill loader",
                call.name
            )));
        }
        self.load(call).await
    }

    fn owns_tool(&self, name: &str) -> bool {
        name == "skill"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeTools {
        tools: Vec<ToolDefinition>,
    }

    #[async_trait]
    impl ToolExecutor for FakeTools {
        async fn list_tools(&self) -> Result<Vec<ToolDefinition>, ToolError> {
            Ok(self.tools.clone())
        }

        async fn call_tool(&self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
            Err(ToolError::new(format!("unexpected nested call {}", call.name)))
        }
    }

    fn definition(name: &str) -> ToolDefinition {
        ToolDefinition {
            name: name.into(),
            description: name.into(),
            parameters: json!({"type": "object"}),
        }
    }

    fn call(name: &str) -> ToolCall {
        ToolCall {
            id: "skill-test".into(),
            name: "skill".into(),
            arguments: json!({"name": name}).to_string(),
        }
    }

    #[tokio::test]
    async fn loads_only_available_builtins_and_rejects_invalid_names() {
        let inner = Arc::new(FakeTools {
            tools: vec![definition("office_edit"), definition("exa__web_search_exa")],
        });
        let skills = SkillTools::new(inner);
        assert_eq!(skills.list_tools().await.unwrap().len(), 1);
        assert_eq!(skills.list_tools().await.unwrap()[0].name, "skill");

        let office = skills.call_tool(&call("office")).await.unwrap();
        assert!(office.content.contains("<skill_content name=\"office\">"));
        assert!(office.content.contains("Arbeite ausschließlich"));
        let web = skills.call_tool(&call("web-recherche")).await.unwrap();
        assert!(web.content.contains("Verwende für aktuelle Aussagen"));

        let error = skills.call_tool(&call("pdf")).await.unwrap_err();
        assert!(error.to_string().contains("required tools"));
        let error = skills.call_tool(&call("../secret")).await.unwrap_err();
        assert!(error.to_string().contains("unknown or invalid"));
        let error = skills.call_tool(&call("missing")).await.unwrap_err();
        assert!(error.to_string().contains("unknown or invalid"));
    }

    #[tokio::test]
    async fn web_skill_fails_closed_without_a_web_tool() {
        let skills = SkillTools::new(Arc::new(FakeTools { tools: Vec::new() }));
        let error = skills
            .call_tool(&call("web-recherche"))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("required tools"));
    }

    #[tokio::test]
    async fn real_native_catalog_does_not_imply_web_access() {
        let temp = tempfile::tempdir().unwrap();
        let native = crate::native::NativeTools::new(temp.path().to_path_buf()).unwrap();
        let skills = SkillTools::new(Arc::new(native));
        let error = skills
            .call_tool(&call("web-recherche"))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("unavailable"));
        let chart = skills.call_tool(&call("inline-charts")).await.unwrap();
        assert!(chart.content.contains("skill_instructions"));
    }
}
