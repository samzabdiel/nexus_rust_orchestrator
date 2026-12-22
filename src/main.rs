use axum::{extract::State, http::{HeaderMap, StatusCode}, response::IntoResponse, routing::{get, post}, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{env, sync::{Arc, atomic::{AtomicU64, Ordering}}};

#[derive(Clone)]
struct AppState { orbit_url: Option<String>, client: reqwest::Client, ids: Arc<AtomicU64> }

#[derive(Debug, Deserialize)]
struct RpcRequest {
    jsonrpc: String,
    id: Option<Value>,
    method: String,
    #[serde(default)] params: Value,
}

#[derive(Debug, Serialize)]
struct RpcResponse { jsonrpc: &'static str, id: Value, #[serde(skip_serializing_if="Option::is_none")] result: Option<Value>, #[serde(skip_serializing_if="Option::is_none")] error: Option<Value> }

fn response(id: Value, result: Value) -> Json<RpcResponse> { Json(RpcResponse { jsonrpc: "2.0", id, result: Some(result), error: None }) }
fn error(id: Value, code: i64, message: impl Into<String>) -> Json<RpcResponse> { Json(RpcResponse { jsonrpc: "2.0", id, result: None, error: Some(json!({"code":code,"message":message.into()})) }) }

fn local_tools() -> Value { json!([
    {"name":"text.analyze","description":"Count words, characters and lines in text.","inputSchema":{"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}},
    {"name":"json.pretty","description":"Pretty-print a JSON value as text.","inputSchema":{"type":"object","properties":{"value":{}},"required":["value"]}},
    {"name":"system.info","description":"Return Nexus runtime and platform information.","inputSchema":{"type":"object","properties":{}}}
]) }

async fn mcp_request(state: &AppState, url: &str, method: &str, params: Value) -> Result<Value, String> {
    let init_id = state.ids.fetch_add(1, Ordering::Relaxed);
    let init = json!({"jsonrpc":"2.0","id":init_id,"method":"initialize","params":{
        "protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"nexus-peer","version":"0.1.0"}}});
    state.client.post(url).header("MCP-Protocol-Version", "2025-03-26").header("Accept", "application/json, text/event-stream").json(&init).send().await
        .map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
    let notification = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
    state.client.post(url).header("MCP-Protocol-Version", "2025-03-26").header("Accept", "application/json, text/event-stream").json(&notification).send().await
        .map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
    let id = state.ids.fetch_add(1, Ordering::Relaxed);
    let payload = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
    let value: Value = state.client.post(url).header("MCP-Protocol-Version", "2025-03-26").header("Accept", "application/json, text/event-stream").json(&payload).send().await
        .map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await
        .map_err(|e|e.to_string())?;
    if let Some(err) = value.get("error") { return Err(err.to_string()); }
    Ok(value.get("result").cloned().unwrap_or(Value::Null))
}

async fn orbit_tools(state: &AppState) -> Result<Vec<Value>, String> {
    let Some(url) = &state.orbit_url else { return Ok(vec![]); };
    let value = mcp_request(state, url, "tools/list", json!({})).await?;
    let tools = value.get("tools").and_then(Value::as_array).cloned().unwrap_or_default();
    Ok(tools.into_iter().filter_map(|mut t| {
        let name = t.get("name")?.as_str()?.to_string();
        t["name"] = Value::String(format!("orbit__{}", name));
        Some(t)
    }).collect())
}

async fn call_orbit(state: &AppState, name: &str, args: Value) -> Result<Value, String> {
    let url = state.orbit_url.as_ref().ok_or("Orbit MCP URL is not configured")?;
    let original = name.strip_prefix("orbit__").ok_or("Not an Orbit tool")?;
    let result = mcp_request(state, url, "tools/call", json!({"name":original,"arguments":args})).await?;
    if result.get("isError").and_then(Value::as_bool) == Some(true) {
        return Err(result.pointer("/content/0/text").and_then(Value::as_str).unwrap_or("Orbit capability failed").to_string());
    }
    Ok(result.get("structuredContent").cloned().unwrap_or(result))
}

async fn all_tools(state: &AppState) -> Result<Vec<Value>, String> {
    let mut tools = local_tools().as_array().cloned().unwrap_or_default();
    tools.extend(orbit_tools(state).await?);
    Ok(tools)
}

async fn dispatch(state: &AppState, name: &str, args: Value) -> Result<Value, String> {
    match name {
        "text.analyze" => {
            let text = args.get("text").and_then(Value::as_str).ok_or("text is required")?;
            Ok(json!({"words":text.split_whitespace().count(),"characters":text.chars().count(),"lines":if text.is_empty(){0}else{text.lines().count()}}))
        }
        "json.pretty" => Ok(json!({"text":serde_json::to_string_pretty(args.get("value").ok_or("value is required")?).map_err(|e|e.to_string())?})),
        "system.info" => Ok(json!({"service":"Nexus","language":"Rust","runtime":"Tokio","time_utc":chrono::Utc::now().to_rfc3339(),"os":env::consts::OS,"arch":env::consts::ARCH})),
        n if n.starts_with("orbit__") => call_orbit(state, n, args).await,
        _ => Err(format!("Unknown capability: {name}")),
    }
}

async fn health() -> Json<Value> { Json(json!({"service":"nexus","status":"ok","role":"peer-orchestrator"})) }
async fn capabilities(State(state): State<AppState>) -> impl IntoResponse {
    match all_tools(&state).await { Ok(tools) => (StatusCode::OK, Json(json!({"capabilities":tools}))), Err(e) => (StatusCode::BAD_GATEWAY, Json(json!({"error":e}))) }
}

#[derive(Deserialize)] struct Workflow { tasks: Vec<WorkflowTask> }
#[derive(Deserialize)] struct WorkflowTask { id: String, capability: String, #[serde(default)] args: Value }
async fn run_workflow(State(state): State<AppState>, Json(workflow): Json<Workflow>) -> impl IntoResponse {
    let mut results = serde_json::Map::new();
    for task in workflow.tasks {
        let args = resolve_refs(task.args, &results);
        match dispatch(&state, &task.capability, args.clone()).await {
            Ok(output) => { results.insert(task.id, json!({"status":"done","args":args,"output":output})); }
            Err(e) => { results.insert(task.id, json!({"status":"failed","args":args,"error":e})); break; }
        }
    }
    (StatusCode::OK, Json(json!({"results":results})))
}

fn resolve_refs(value: Value, results: &serde_json::Map<String, Value>) -> Value {
    match value {
        Value::Object(map) => Value::Object(map.into_iter().map(|(k,v)|(k,resolve_refs(v,results))).collect()),
        Value::Array(items) => Value::Array(items.into_iter().map(|v|resolve_refs(v,results)).collect()),
        Value::String(s) if s.starts_with("{{") && s.ends_with("}}") => {
            let path = s.trim_start_matches("{{").trim_end_matches("}}").trim();
            let mut parts = path.split('.');
            let task = parts.next().unwrap_or(""); let field = parts.next().unwrap_or("");
            results.get(task).and_then(|r|r.pointer(&format!("/output/{}",field))).cloned().unwrap_or(Value::String(s))
        }
        other => other,
    }
}


async fn mcp(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RpcRequest>,
) -> axum::response::Response {
    let id = req.id.clone().unwrap_or(Value::Null);

    if req.jsonrpc != "2.0" {
        return (
            StatusCode::BAD_REQUEST,
            error(id, -32600, "Invalid JSON-RPC version"),
        )
            .into_response();
    }

    let result = match req.method.as_str() {
        "initialize" => Ok(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {
                "tools": {
                    "listChanged": false
                }
            },
            "serverInfo": {
                "name": "nexus",
                "version": "0.1.0"
            }
        })),

        "notifications/initialized" => {
            return StatusCode::ACCEPTED.into_response();
        }

        "ping" => Ok(json!({})),

        "tools/list" => {
            all_tools(&state)
                .await
                .map(|tools| json!({"tools": tools}))
        }

        "tools/call" => {
            let name = req.params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("");

            let args = req.params
                .get("arguments")
                .cloned()
                .unwrap_or(json!({}));

            dispatch(&state, name, args)
                .await
                .map(|out| json!({
                    "content": [{
                        "type": "text",
                        "text": out.to_string()
                    }],
                    "structuredContent": out,
                    "isError": false
                }))
        }

        _ => Err(format!("Method not found: {}", req.method)),
    };

    let _ = headers;

    match result {
        Ok(v) => (StatusCode::OK, response(id, v)).into_response(),
        Err(e) => (StatusCode::OK, error(id, -32000, e)).into_response(),
    }
}


#[tokio::main]
async fn main() {
    let state = AppState { orbit_url: env::var("ORBIT_MCP_URL").ok(), client: reqwest::Client::new(), ids: Arc::new(AtomicU64::new(1)) };
    let app = Router::new().route("/health",get(health)).route("/capabilities",get(capabilities)).route("/workflow",post(run_workflow)).route("/mcp",post(mcp)).with_state(state);
    let addr = env::var("NEXUS_ADDR").unwrap_or_else(|_|"127.0.0.1:8100".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("bind Nexus listener");
    println!("Nexus listening on http://{addr}");
    axum::serve(listener,app).await.expect("serve Nexus");
}
