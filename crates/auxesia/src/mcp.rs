use crate::{
    server::App,
    tools::{self, ErrorKind, Output},
};
use mcpkit_core::{
    capability::{ServerCapabilities, ServerInfo},
    error::McpError,
    types::{
        Content, GetPromptResult, Object, Prompt, Resource, ResourceContents, Tool,
        ToolAnnotations, ToolOutput,
    },
};
use mcpkit_server::{Context, PromptHandler, ResourceHandler, ServerHandler, ToolHandler};
use serde_json::{Map, Value, json};
use std::sync::Weak;

/// Paths that the MCP router serves. Documentation content must not use them.
pub const ROUTES: [&str; 2] = ["/mcp", "/mcp/sse"];

const INSTRUCTIONS: &str = "Call read_guidance to read how this site wants agents to use it. Call search_docs to find documentation, then read_doc with a result URL to read its original Markdown. Search accepts words and double-quoted phrases, and includes pages hidden from navigation. Call list_skills to find a skill, then get_skill to read its SKILL.md instructions and follow them. Read supporting files with read_skill_file. Auxesia publishes documentation and skills. It never runs them.";

/// Exposes published documentation and skills as read-only MCP tools.
pub struct Skills {
    // App owns the router that owns this handler, so a strong reference would be a cycle.
    app: Weak<App>,
}

impl Skills {
    pub fn new(app: Weak<App>) -> Self {
        Self { app }
    }
}

impl ServerHandler for Skills {
    fn server_info(&self) -> ServerInfo {
        ServerInfo::new("auxesia", env!("CARGO_PKG_VERSION"))
    }

    fn capabilities(&self) -> ServerCapabilities {
        ServerCapabilities::new().with_tools()
    }

    fn instructions(&self) -> Option<String> {
        Some(INSTRUCTIONS.into())
    }
}

/// Shared input contract for the MCP listing and the HTTP API description.
pub(crate) fn tool_definitions() -> Vec<Tool> {
    vec![
        Tool::new("read_guidance")
            .description("Read the agent guidance of this documentation site: its title, the site author's introduction, and how to use its pages, skills, MCP tools, and HTTP API.")
            .input_schema(json!({ "type": "object", "properties": {} }))
            .annotations(ToolAnnotations::read_only()),
        Tool::new("list_skills")
            .description("List the skills that this documentation site publishes, with their names, descriptions, and URLs.")
            .input_schema(json!({ "type": "object", "properties": {} }))
            .annotations(ToolAnnotations::read_only()),
        Tool::new("get_skill")
            .description("Get the SKILL.md instructions of a skill and the paths of its supporting files.")
            .with_string_param("name", "Skill slug from list_skills, such as install-auxesia.", true)
            .annotations(ToolAnnotations::read_only()),
        Tool::new("read_skill_file")
            .description("Read one text file from a skill bundle, such as a reference that SKILL.md links to.")
            .with_string_param("name", "Skill slug from list_skills.", true)
            .with_string_param("path", "File path relative to the skill folder, as get_skill lists it.", true)
            .annotations(ToolAnnotations::read_only()),
        Tool::new("search_docs")
            .description("Search all published documentation, including hidden pages. All words and double-quoted phrases must match. Returns titles, URLs, excerpts, and a total count. Use read_doc to read a result.")
            .input_schema(json!({"type":"object", "required":["query"], "properties": {
                "query":{"type":"string", "maxLength":512},
                "limit":{"type":"integer", "minimum":1, "maximum":50, "default":10},
                "offset":{"type":"integer", "minimum":0, "default":0}
            }}))
            .annotations(ToolAnnotations::read_only()),
        Tool::new("read_doc")
            .description("Read a published documentation page as original Markdown, with its title and canonical URL. Accepts a site-relative URL from search_docs or a known page alias. Does not read assets or skill supporting files.")
            .with_string_param("path", "Site-relative page URL, such as /getting-started.md.", true)
            .annotations(ToolAnnotations::read_only()),
    ]
}

impl ToolHandler for Skills {
    async fn list_tools(&self, _: &Context<'_>) -> Result<Vec<Tool>, McpError> {
        Ok(tool_definitions())
    }

    async fn call_tool(
        &self,
        name: &str,
        args: Object,
        _: &Context<'_>,
    ) -> Result<ToolOutput, McpError> {
        let app = self
            .app
            .upgrade()
            .ok_or_else(|| McpError::internal("the server is shutting down"))?;
        let state = app.refresh().await;
        let json = |value: &Value| {
            serde_json::to_string_pretty(value).map_err(|e| McpError::internal(e.to_string()))
        };
        match tools::call(state, name, args).await {
            Ok(Output::Json(value)) => Ok(ToolOutput::text(json(&value)?)),
            Ok(Output::Skill {
                instructions,
                about,
            }) => Ok(ToolOutput::content(vec![
                Content::text(instructions),
                Content::text(json(&about)?),
            ])),
            Ok(Output::File { text, .. }) => Ok(ToolOutput::text(text)),
            Err(error) => match error.kind {
                ErrorKind::UnknownTool => {
                    Err(McpError::invalid_params("tools/call", error.message))
                }
                ErrorKind::Internal => Err(McpError::internal(error.message)),
                ErrorKind::Invalid | ErrorKind::NotFound => Ok(match error.suggestion {
                    Some(suggestion) => {
                        ToolOutput::error_with_suggestion(error.message, suggestion)
                    }
                    None => ToolOutput::error(error.message),
                }),
            },
        }
    }
}

// McpRouter requires these handlers. The server does not advertise prompts or resources.
impl PromptHandler for Skills {
    async fn list_prompts(&self, _: &Context<'_>) -> Result<Vec<Prompt>, McpError> {
        Ok(vec![])
    }

    async fn get_prompt(
        &self,
        name: &str,
        _: Option<Map<String, Value>>,
        _: &Context<'_>,
    ) -> Result<GetPromptResult, McpError> {
        Err(McpError::invalid_params(
            "prompts/get",
            format!("unknown prompt: {name}"),
        ))
    }
}

impl ResourceHandler for Skills {
    async fn list_resources(&self, _: &Context<'_>) -> Result<Vec<Resource>, McpError> {
        Ok(vec![])
    }

    async fn read_resource(
        &self,
        uri: &str,
        _: &Context<'_>,
    ) -> Result<Vec<ResourceContents>, McpError> {
        Err(McpError::resource_not_found(uri))
    }
}
