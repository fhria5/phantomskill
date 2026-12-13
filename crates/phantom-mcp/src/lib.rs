//! MCP STDIO server PhantomSkill (blueprint §3): 4 tool, skema portabel
//! ter-strip, stdout hanya protokol. Tidak ada tool sync/override/config:
//! agen tidak boleh mengubah state keamanan.
pub mod service;

use rmcp::{
    handler::server::{router::tool::ToolRouter, tool::ToolCallContext, wrapper::Parameters},
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
        ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    },
    schemars, tool, tool_router, ErrorData as McpError, RoleServer, ServerHandler, ServiceExt,
};
use serde::Deserialize;
use serde_json::{json, Value};
use service::{route_json, skill_json, PhantomService};
use std::sync::Arc;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct RouteParams {
    /// Task description, max 4000 chars.
    task: String,
    /// Optional project directory.
    #[serde(default)]
    #[schemars(extend("type" = "string"))]
    project_path: Option<String>,
    /// Optional context hint, e.g. "frontend, React".
    #[serde(default)]
    #[schemars(extend("type" = "string"))]
    context_hint: Option<String>,
    /// Max skills (default 3, capped by user config).
    #[serde(default)]
    #[schemars(extend("type" = "integer"))]
    max_skills: Option<u32>,
    /// Token budget (default 6000, capped by user config).
    #[serde(default)]
    #[schemars(extend("type" = "integer"))]
    token_budget: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct LoadParams {
    /// 1-3 skill ids from phantom_route/search.
    skill_ids: Vec<String>,
    /// Optional route_id from phantom_route (local feedback attribution).
    #[serde(default)]
    #[schemars(extend("type" = "string"))]
    route_id: Option<String>,
    /// Token budget (default 6000).
    #[serde(default)]
    #[schemars(extend("type" = "integer"))]
    token_budget: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct SearchParams {
    /// Keyword or skill name.
    query: String,
    /// Max results (default 5).
    #[serde(default)]
    #[schemars(extend("type" = "integer"))]
    limit: Option<u32>,
}

fn structured(summary: String, data: Value) -> CallToolResult {
    let mut result = CallToolResult::success(vec![ContentBlock::text(summary)]);
    result.structured_content = Some(data);
    result
}

fn tool_error(msg: String) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(msg)])
}

/// Hasil `phantom_load`: entri error per skill (karantina/tak dikenal/
/// hash beda) menjadikan hasil error MCP (isError), bukan sukses
/// "loaded skills ~0 tokens". Konten skill yang memang lolos tetap
/// disertakan sebagai structuredContent; konten terblokir tidak pernah ada.
fn load_result(data: Value) -> CallToolResult {
    let errors: Vec<String> = data["skills"]
        .as_array()
        .map(|skills| {
            skills
                .iter()
                .filter_map(|s| {
                    s.get("error")
                        .and_then(|e| e.as_str())
                        .map(|e| format!("{}: {e}", s["id"].as_str().unwrap_or("?")))
                })
                .collect()
        })
        .unwrap_or_default();
    if errors.is_empty() {
        let total = data["total_est_tokens"].as_u64().unwrap_or(0);
        structured(format!("loaded skills, ~{total} tokens"), data)
    } else {
        let mut result = tool_error(format!(
            "load blocked for {} skill(s): {}",
            errors.len(),
            errors.join("; ")
        ));
        result.structured_content = Some(data);
        result
    }
}

#[derive(Clone)]
pub struct PhantomServer {
    service: Arc<PhantomService>,
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl PhantomServer {
    pub fn new(service: Arc<PhantomService>) -> Self {
        Self {
            service,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Route a task to best approved skills (metadata only). Returns route_id; call first, then phantom_load chosen ids with that route_id."
    )]
    async fn phantom_route(
        &self,
        Parameters(p): Parameters<RouteParams>,
    ) -> Result<CallToolResult, McpError> {
        if p.task.trim().is_empty() {
            return Ok(tool_error("task must not be empty".into()));
        }
        let task: String = p.task.chars().take(4000).collect();
        let svc = Arc::clone(&self.service);
        let out = tokio::task::spawn_blocking(move || {
            svc.route(
                &task,
                p.project_path.as_deref(),
                p.context_hint.as_deref(),
                p.max_skills.map(|v| v as usize),
                p.token_budget.map(|v| v as usize),
            )
        })
        .await;
        match out {
            Ok(Ok(outcome)) => {
                let summary = match outcome.status.as_str() {
                    "selected" => format!(
                        "selected: {} (~{} tokens). Call phantom_load.",
                        outcome
                            .skills
                            .iter()
                            .map(|s| s.id.as_str())
                            .collect::<Vec<_>>()
                            .join(", "),
                        outcome.total_est_tokens
                    ),
                    "suggestions" => format!(
                        "suggestions: {}. Choose, then phantom_load.",
                        outcome
                            .skills
                            .iter()
                            .map(|s| s.id.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    _ => outcome.reason.clone(),
                };
                Ok(structured(summary, route_json(&outcome)))
            }
            Ok(Err(e)) => Ok(tool_error(format!("route failed: {e}"))),
            Err(e) => Ok(tool_error(format!("route failed: {e}"))),
        }
    }

    #[tool(
        description = "Load full content of 1-3 skills chosen via phantom_route, within token budget. Pass route_id from phantom_route when available."
    )]
    async fn phantom_load(
        &self,
        Parameters(p): Parameters<LoadParams>,
    ) -> Result<CallToolResult, McpError> {
        if p.skill_ids.is_empty() || p.skill_ids.len() > 3 {
            return Ok(tool_error("skill_ids must contain 1-3 ids".into()));
        }
        let svc = Arc::clone(&self.service);
        let out = tokio::task::spawn_blocking(move || {
            svc.load(
                &p.skill_ids,
                p.token_budget.map(|v| v as usize),
                p.route_id.as_deref(),
            )
        })
        .await;
        match out {
            Ok(Ok(data)) => Ok(load_result(data)),
            Ok(Err(e)) => Ok(tool_error(format!("load failed: {e}"))),
            Err(e) => Ok(tool_error(format!("load failed: {e}"))),
        }
    }

    #[tool(description = "Search approved skills by keyword or name. Metadata only.")]
    async fn phantom_search(
        &self,
        Parameters(p): Parameters<SearchParams>,
    ) -> Result<CallToolResult, McpError> {
        if p.query.trim().is_empty() {
            return Ok(tool_error("query must not be empty".into()));
        }
        let limit = p.limit.unwrap_or(5).min(20) as usize;
        let query = p.query.clone();
        let svc = Arc::clone(&self.service);
        let out = tokio::task::spawn_blocking(move || svc.search(&query, limit)).await;
        match out {
            Ok(Ok(skills)) => Ok(structured(
                format!("{} approved skill(s) match '{}'", skills.len(), p.query),
                json!({"query": p.query, "limit": limit,
                       "skills": skills.iter().map(|s| {
                           let mut v = skill_json(s);
                           v["match"] = json!("keyword");
                           v
                       }).collect::<Vec<_>>() }),
            )),
            Ok(Err(e)) => Ok(tool_error(format!("search failed: {e}"))),
            Err(e) => Ok(tool_error(format!("search failed: {e}"))),
        }
    }

    #[tool(
        description = "PhantomSkill health: approved/quarantined counts, sync, scanner/model versions."
    )]
    async fn phantom_status(&self) -> Result<CallToolResult, McpError> {
        match self.service.status() {
            Ok(data) => {
                let summary = format!(
                    "{} approved, {} quarantined, embedding {}",
                    data["skills"]["approved"],
                    data["skills"]["quarantined"],
                    data["embedding"].as_str().unwrap_or("unavailable")
                );
                Ok(structured(summary, data))
            }
            Err(e) => Ok(tool_error(format!("status failed: {e}"))),
        }
    }
}

/// Strip kunci skema verbose (blueprint §3.1): $schema/title/default/format/
/// additionalProperties/minimum dibuang rekursif dari inputSchema.
fn strip_schema(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for key in [
                "$schema",
                "title",
                "default",
                "format",
                "additionalProperties",
                "minimum",
            ] {
                map.remove(key);
            }
            for v in map.values_mut() {
                strip_schema(v);
            }
        }
        Value::Array(items) => {
            for v in items {
                strip_schema(v);
            }
        }
        _ => {}
    }
}

pub fn stripped_tools(server: &PhantomServer) -> Vec<Tool> {
    server
        .tool_router
        .list_all()
        .into_iter()
        .map(|mut tool| {
            let mut schema = Value::Object(tool.input_schema.as_ref().clone());
            strip_schema(&mut schema);
            if let Value::Object(map) = schema {
                tool.input_schema = Arc::new(map);
            }
            tool.output_schema = None;
            tool
        })
        .collect()
}

impl ServerHandler for PhantomServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("phantomskill", env!("CARGO_PKG_VERSION")))
            .with_instructions("Call phantom_route first with the task, then phantom_load the chosen skill ids with the returned route_id. Only security-approved skills are returned.")
    }

    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: rmcp::service::RequestContext<RoleServer>,
    ) -> impl std::future::Future<Output = Result<ListToolsResult, McpError>> + Send + '_ {
        let tools = stripped_tools(self);
        std::future::ready(Ok(ListToolsResult {
            tools,
            ..Default::default()
        }))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        stripped_tools(self).into_iter().find(|t| t.name == name)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: rmcp::service::RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let ctx = ToolCallContext::new(self, request, context);
        self.tool_router.call(ctx).await
    }
}

/// Jalankan server MCP STDIO (dipanggil `phantomskill mcp serve`).
pub async fn serve_stdio(service: Arc<PhantomService>) -> Result<(), Box<dyn std::error::Error>> {
    eprintln!("[phantomskill] MCP STDIO server starting (logs to stderr)");
    let server = PhantomServer::new(service);
    let running = server.serve(rmcp::transport::stdio()).await?;
    running.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_names_are_phantom_prefixed() {
        // Nama tool terdaftar harus sama dengan README/dokumen.
        let names: Vec<String> = PhantomServer::tool_router()
            .list_all()
            .iter()
            .map(|t| t.name.to_string())
            .collect();
        for want in [
            "phantom_route",
            "phantom_load",
            "phantom_search",
            "phantom_status",
        ] {
            assert!(names.iter().any(|n| n == want), "{names:?}");
        }
        assert!(
            !names.iter().any(|n| n.contains("phantomskill_")),
            "{names:?}"
        );
    }

    #[test]
    fn load_quarantined_is_mcp_error_without_content() {
        let data = json!({
            "skills": [{"id": "r/jahat",
                        "error": "skill is quarantined and cannot be loaded"}],
            "token_budget": 6000, "total_est_tokens": 0,
        });
        let result = load_result(data);
        assert_eq!(result.is_error, Some(true));
        let text = serde_json::to_string(&result).unwrap();
        assert!(text.contains("quarantined"), "{text}");
        assert!(!text.contains("loaded skills"), "{text}");
        assert!(
            result.structured_content.as_ref().unwrap()["skills"][0]
                .get("content")
                .is_none(),
            "{text}"
        );
    }

    #[test]
    fn load_success_stays_success() {
        let data = json!({
            "skills": [{"id": "r/pdf", "content": "isi", "est_tokens": 3}],
            "token_budget": 6000, "total_est_tokens": 3,
        });
        let result = load_result(data);
        assert_eq!(result.is_error, Some(false));
    }
}
