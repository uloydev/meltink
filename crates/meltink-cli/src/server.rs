//! Axum HTTP server + WebSocket sync for `meltink serve` / `meltink dev`.
//! Endpoints per `docs/07-api-reference.md`.

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use meltink_runtime::Runtime;
use meltink_runtime::host::RuntimeConfig;
use meltink_storage::{ResumeOutcome, SqliteBackend, StateScope};
use serde_json::{Value, json};
use tokio::sync::Mutex;

/// Per-node-port output counts from a stream run.
type NodeCounts = Vec<(String, String, usize)>;

#[derive(rust_embed::RustEmbed)]
#[folder = "../../studio/dist"]
struct StudioAssets;

/// Server shared state.
pub struct AppState {
    /// Project root (workflows/, tests/).
    pub project_dir: PathBuf,
    /// Plugins directory.
    pub plugins_dir: PathBuf,
    /// Durable storage (shared, serialized).
    pub backend: Arc<Mutex<SqliteBackend>>,
    /// Bearer token required when bound to a non-loopback address.
    pub token: Option<String>,
    /// Database path (reopened on a dedicated thread for durable runs).
    pub db_path: String,
    /// Broadcast channel for graph change events (WS fan-out).
    pub events: tokio::sync::broadcast::Sender<String>,
    /// In-memory execution registry (id -> status).
    pub executions: Arc<Mutex<std::collections::BTreeMap<String, Value>>>,
}

/// Configuration for the server.
pub struct ServerConfig {
    /// Bind address (`127.0.0.1:3000`).
    pub bind: String,
    /// Project root.
    pub project_dir: PathBuf,
    /// Plugins directory.
    pub plugins_dir: PathBuf,
    /// Database path.
    pub db_path: String,
    /// Optional bearer token (required for non-loopback binds).
    pub token: Option<String>,
}

/// Build the router.
///
/// # Errors
/// Returns an error if the storage backend cannot be opened.
pub fn build_router(cfg: &ServerConfig) -> anyhow::Result<Router> {
    let backend = SqliteBackend::open(&cfg.db_path)?;
    let (events, _rx) = tokio::sync::broadcast::channel(64);
    let state = Arc::new(AppState {
        project_dir: cfg.project_dir.clone(),
        plugins_dir: cfg.plugins_dir.clone(),
        backend: Arc::new(Mutex::new(backend)),
        token: cfg.token.clone(),
        db_path: cfg.db_path.clone(),
        events,
        executions: Arc::new(Mutex::new(std::collections::BTreeMap::new())),
    });

    // Watch the workflows directory and broadcast graph.loaded on change.
    spawn_watcher(state.clone());

    // AOT warmup (T12.3): pre-compile plugins in the background so the server
    // is immediately ready and the first run is warm.
    {
        let dir = cfg.plugins_dir.clone();
        std::thread::spawn(move || warm_plugins(&dir));
    }

    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/metrics", get(metrics))
        .route("/hooks/{*path}", post(webhook))
        .route("/api/resume/{token}", post(resume))
        .route("/api/workflows", get(list_workflows))
        .route("/api/workflows/{name}", get(get_workflow))
        .route("/api/workflows/{name}/run", post(run_workflow))
        .route("/api/executions", get(list_executions))
        .route("/api/executions/{id}", get(get_execution))
        .route("/api/executions/{id}/replay/{node}", post(replay_node))
        .route("/api/ws/sync", get(ws_sync))
        .fallback(get(static_asset))
        .with_state(state);
    Ok(app)
}

/// Run the server until `shutdown` resolves.
///
/// # Errors
/// Returns an error if binding or serving fails.
pub async fn serve(cfg: ServerConfig) -> anyhow::Result<()> {
    let app = build_router(&cfg)?;
    let listener = tokio::net::TcpListener::bind(&cfg.bind).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

async fn static_asset(uri: axum::http::Uri) -> impl IntoResponse {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match StudioAssets::get(path) {
        Some(file) => {
            let mime = match path.rsplit('.').next() {
                Some("js") => "text/javascript",
                Some("css") => "text/css",
                Some("html") => "text/html",
                Some("svg") => "image/svg+xml",
                _ => "application/octet-stream",
            };
            (
                [(axum::http::header::CONTENT_TYPE, mime)],
                file.data.into_owned(),
            )
                .into_response()
        }
        None => {
            // SPA fallback: serve index.html for unknown paths.
            match StudioAssets::get("index.html") {
                Some(file) => (
                    [(axum::http::header::CONTENT_TYPE, "text/html")],
                    file.data.into_owned(),
                )
                    .into_response(),
                None => StatusCode::NOT_FOUND.into_response(),
            }
        }
    }
}

async fn healthz() -> impl IntoResponse {
    StatusCode::OK
}

async fn readyz(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let b = st.backend.lock().await;
    match b.schema_version() {
        Ok(_) => (StatusCode::OK, "ready"),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "not ready"),
    }
}

async fn metrics() -> impl IntoResponse {
    // Minimal Prometheus exposition; real metrics land with tracing (M12).
    "meltink_up 1\n"
}

fn auth_ok(st: &AppState, headers: &HeaderMap) -> bool {
    let Some(token) = &st.token else {
        return true; // loopback dev mode: no token
    };
    headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .is_some_and(|t| t == token)
}

async fn webhook(
    State(st): State<Arc<AppState>>,
    Path(path): Path<String>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    if !auth_ok(&st, &headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    let dedup_key = headers
        .get("idempotency-key")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("")
        .to_string();

    let backend = st.backend.lock().await;
    // Deterministic id per (path, dedup-key) when a dedup key is present, so a
    // replay resolves to the same execution; otherwise a random id.
    let exec_id = if dedup_key.is_empty() {
        format!("exec-{path}-{}", meltink_scheduler::durable::new_token())
    } else {
        format!("exec-{path}-{dedup_key}")
    };
    if !dedup_key.is_empty() {
        match backend.record_inbound(&path, &dedup_key, &exec_id, 72 * 3600) {
            Ok(Some(existing)) => {
                return (
                    StatusCode::ACCEPTED,
                    Json(json!({"duplicate": true, "executionId": existing})),
                )
                    .into_response();
            }
            Ok(None) => {}
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
                    .into_response();
            }
        }
    }
    let _ = backend.set_state(
        StateScope::Execution,
        &exec_id,
        "trigger",
        "body",
        body.as_bytes(),
        None,
    );
    (StatusCode::ACCEPTED, Json(json!({"executionId": exec_id}))).into_response()
}

async fn resume(
    State(st): State<Arc<AppState>>,
    Path(token): Path<String>,
    body: String,
) -> impl IntoResponse {
    // Resume is exempt from bearer auth: the path token is the capability secret.
    let claim = {
        let mut backend = st.backend.lock().await;
        let claim = backend.claim_resume(&token);
        if let Ok(ResumeOutcome::Claimed(t)) = &claim {
            let _ = backend.set_state(
                StateScope::Execution,
                &t.execution_id,
                &t.node_id,
                "resume_payload",
                body.as_bytes(),
                None,
            );
        }
        claim
    };

    match claim {
        Ok(ResumeOutcome::Claimed(t)) => {
            // Continue the durable execution past the wait (fresh thread/backend).
            let exec_id = t.execution_id.clone();
            let db_path = st.db_path.clone();
            let plugins_dir = st.plugins_dir.clone();
            let project = st.project_dir.clone();
            let events = st.events.clone();
            let exec_for_task = exec_id.clone();
            let res = tokio::task::spawn_blocking(move || -> anyhow::Result<&'static str> {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                let mut backend = SqliteBackend::open(&db_path)?;
                let wf = backend
                    .get_state(StateScope::Execution, &exec_for_task, "<exec>", "workflow")
                    .ok()
                    .flatten()
                    .and_then(|b| String::from_utf8(b).ok())
                    .ok_or_else(|| anyhow::anyhow!("workflow name not recorded"))?;
                let path = project.join("workflows").join(format!("{wf}.meltink.yaml"));
                let src = std::fs::read_to_string(&path)?;
                let graph = meltink_core::parse_workflow(&src)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                let resolver = meltink_scheduler::DirResolver { plugins_dir };
                let outcome = rt
                    .block_on(meltink_scheduler::durable::run_durable(
                        &graph,
                        &resolver,
                        meltink_runtime::host::RuntimeConfig::default(),
                        &mut backend,
                        &exec_for_task,
                        Vec::new(),
                    ))
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                Ok(match outcome {
                    meltink_scheduler::durable::DurableOutcome::Completed { .. } => "completed",
                    meltink_scheduler::durable::DurableOutcome::Waiting { .. } => "waiting",
                })
            })
            .await;
            let status = match res {
                Ok(Ok(s)) => s,
                _ => "failed",
            };
            st.executions.lock().await.insert(
                exec_id.clone(),
                json!({"id": exec_id, "workflow": "resumed", "status": status}),
            );
            let _ = events.send(
                json!({"type":"exec.finished","executionId":exec_id,"status":status}).to_string(),
            );
            (
                StatusCode::OK,
                Json(json!({"resumed": true, "executionId": exec_id, "status": status})),
            )
                .into_response()
        }
        Ok(ResumeOutcome::AlreadyFired) => (
            StatusCode::CONFLICT,
            Json(json!({"error":"already resumed"})),
        )
            .into_response(),
        Ok(ResumeOutcome::NotFound) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"unknown token"})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

fn workflows_dir(st: &AppState) -> PathBuf {
    st.project_dir.join("workflows")
}

async fn list_workflows(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let dir = workflows_dir(&st);
    let mut names = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("yaml")
                && p.to_string_lossy().contains(".meltink.")
                && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
            {
                names.push(stem.trim_end_matches(".meltink").to_string());
            }
        }
    }
    Json(json!({ "workflows": names }))
}

async fn get_workflow(
    State(st): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    let path = workflows_dir(&st).join(format!("{name}.meltink.yaml"));
    match std::fs::read_to_string(&path) {
        Ok(src) => {
            let rev = hash_hex(&src);
            match meltink_core::parse_workflow(&src) {
                Ok(g) => (
                    StatusCode::OK,
                    Json(json!({ "rev": rev, "graph": serde_json::to_value(&g).unwrap_or(Value::Null) })),
                )
                    .into_response(),
                Err(e) => (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({"error": e.to_string()}))).into_response(),
            }
        }
        Err(_) => (StatusCode::NOT_FOUND, Json(json!({"error":"not found"}))).into_response(),
    }
}

async fn run_workflow(
    State(st): State<Arc<AppState>>,
    Path(name): Path<String>,
    body: String,
) -> impl IntoResponse {
    let path = workflows_dir(&st).join(format!("{name}.meltink.yaml"));
    let Ok(src) = std::fs::read_to_string(&path) else {
        return (StatusCode::NOT_FOUND, Json(json!({"error":"not found"}))).into_response();
    };
    let Ok(graph) = meltink_core::parse_workflow(&src) else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error":"invalid workflow"})),
        )
            .into_response();
    };
    let payload = if body.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| v.get("payload").cloned())
            .unwrap_or(Value::Null)
    };
    let exec_id = format!("exec-{name}-{}", meltink_scheduler::durable::new_token());
    let item = meltink_runtime::bindings::meltink::engine::types::Item {
        id: "trigger".into(),
        idempotency_key: "trigger".into(),
        content_type: "application/json".into(),
        payload: serde_json::to_vec(&payload).unwrap_or_default(),
        headers: Vec::new(),
    };

    let plugins_dir = st.plugins_dir.clone();
    let db_path = st.db_path.clone();
    let exec2 = exec_id.clone();
    let events = st.events.clone();
    let wf_name = name.clone();

    // Record + announce start.
    st.executions.lock().await.insert(
        exec_id.clone(),
        json!({"id": exec_id, "workflow": wf_name, "status": "running"}),
    );
    let _ = events
        .send(json!({"type":"exec.started","executionId":exec_id,"workflow":wf_name}).to_string());

    // Runtime/Store and SqliteBackend are !Send; run everything on a dedicated
    // thread with its own current-thread runtime.
    let res = tokio::task::spawn_blocking(
        move || -> anyhow::Result<(bool, NodeCounts, String, Option<String>)> {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let resolver = meltink_scheduler::DirResolver { plugins_dir };
            if graph.mode == meltink_core::Mode::Durable {
                let mut backend = SqliteBackend::open(&db_path)?;
                // Persist the workflow name so the resume endpoint can continue it.
                let _ = backend.set_state(
                    StateScope::Execution,
                    &exec2,
                    "<exec>",
                    "workflow",
                    graph.name.as_bytes(),
                    None,
                );
                let outcome = rt
                    .block_on(meltink_scheduler::durable::run_durable(
                        &graph,
                        &resolver,
                        meltink_runtime::host::RuntimeConfig::default(),
                        &mut backend,
                        &exec2,
                        vec![item],
                    ))
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                let (tag, token) = match outcome {
                    meltink_scheduler::durable::DurableOutcome::Completed { .. } => {
                        ("completed", None)
                    }
                    meltink_scheduler::durable::DurableOutcome::Waiting {
                        resume_token, ..
                    } => ("waiting", resume_token),
                };
                Ok((true, Vec::new(), tag.to_string(), token))
            } else {
                let outputs = rt
                    .block_on(meltink_scheduler::run_stream(
                        &graph,
                        &resolver,
                        meltink_runtime::host::RuntimeConfig::default(),
                        vec![item],
                    ))
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                let counts: Vec<(String, String, usize)> = outputs
                    .iter()
                    .map(|((node, port), items)| (node.clone(), port.clone(), items.len()))
                    .collect();
                Ok((false, counts, "completed".to_string(), None))
            }
        },
    )
    .await;

    let status = if res.is_ok() && res.as_ref().map(|r| r.is_ok()).unwrap_or(false) {
        "completed"
    } else {
        "failed"
    };
    st.executions.lock().await.insert(
        exec_id.clone(),
        json!({"id": exec_id, "workflow": name, "status": status}),
    );
    let _ = st
        .events
        .send(json!({"type":"exec.finished","executionId":exec_id,"status":status}).to_string());

    match res {
        Ok(Ok((durable, counts, outcome, token))) => {
            let mut body = json!({"executionId": exec_id});
            if durable {
                body["outcome"] = json!(outcome);
                if let Some(tk) = token {
                    body["resumeToken"] = json!(tk);
                }
            } else {
                let total: usize = counts.iter().map(|(_, _, n)| *n).sum();
                body["items"] = json!(total);
                // Post-run telemetry so the Studio run drawer has real data.
                for (node, port, n) in &counts {
                    let _ = st.events.send(
                        json!({
                            "type":"exec.item_tapped","executionId":exec_id,
                            "fromNode":node,"port":port,"count":n
                        })
                        .to_string(),
                    );
                    let _ = st.events.send(
                        json!({
                            "type":"exec.node_status","executionId":exec_id,
                            "nodeId":node,"status":"ok"
                        })
                        .to_string(),
                    );
                }
            }
            (StatusCode::ACCEPTED, Json(body)).into_response()
        }
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn replay_node(
    State(st): State<Arc<AppState>>,
    Path((id, node)): Path<(String, String)>,
) -> impl IntoResponse {
    // Resolve the workflow name from the execution registry (dashes in names
    // make id-prefix parsing unreliable).
    let wf_name = {
        let ex = st.executions.lock().await;
        ex.get(&id)
            .and_then(|v| v.get("workflow"))
            .and_then(|w| w.as_str())
            .unwrap_or("")
            .to_string()
    };
    let path = workflows_dir(&st).join(format!("{wf_name}.meltink.yaml"));
    let Ok(src) = std::fs::read_to_string(&path) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"workflow not found"})),
        )
            .into_response();
    };
    let Ok(graph) = meltink_core::parse_workflow(&src) else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error":"invalid workflow"})),
        )
            .into_response();
    };
    let plugins_dir = st.plugins_dir.clone();
    let db_path = st.db_path.clone();
    let exec = id.clone();
    let node2 = node.clone();
    let res = tokio::task::spawn_blocking(move || -> anyhow::Result<usize> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let mut backend = SqliteBackend::open(&db_path)?;
        let resolver = meltink_scheduler::DirResolver { plugins_dir };
        rt.block_on(meltink_scheduler::durable::replay_node(
            &graph,
            &resolver,
            meltink_runtime::host::RuntimeConfig::default(),
            &mut backend,
            &exec,
            &node2,
        ))
        .map_err(|e| anyhow::anyhow!(e.to_string()))
    })
    .await;
    match res {
        Ok(Ok(n)) => (
            StatusCode::ACCEPTED,
            Json(json!({"replayed": node, "items": n})),
        )
            .into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn list_executions(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let ex = st.executions.lock().await;
    let list: Vec<Value> = ex.values().cloned().collect();
    Json(json!({ "executions": list }))
}

async fn get_execution(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let ex = st.executions.lock().await;
    match ex.get(&id) {
        Some(v) => Json(v.clone()).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({"error":"not found"}))).into_response(),
    }
}

async fn ws_sync(State(st): State<Arc<AppState>>, ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, st))
}

async fn handle_ws(mut socket: WebSocket, st: Arc<AppState>) {
    // Send the current workflow graph(s) on connect.
    let dir = workflows_dir(&st);
    let mut graphs = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.to_string_lossy().contains(".meltink.")
                && let Ok(src) = std::fs::read_to_string(&p)
                && let Ok(g) = meltink_core::parse_workflow(&src)
            {
                let name = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("wf")
                    .to_string();
                graphs.push(json!({
                    "type": "graph.loaded",
                    "workflow": name,
                    "rev": hash_hex(&src),
                    "graph": serde_json::to_value(&g).unwrap_or(Value::Null),
                }));
            }
        }
    }
    for g in graphs {
        let _ = socket.send(Message::Text(g.to_string().into())).await;
    }
    let mut rx = st.events.subscribe();
    loop {
        tokio::select! {
            ev = rx.recv() => {
                if let Ok(text) = ev
                    && socket.send(Message::Text(text.into())).await.is_err()
                {
                    break;
                }
            }
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        if let Some(reply) = handle_client_command(&st, text.as_str())
                            && socket.send(Message::Text(reply.into())).await.is_err()
                        {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

#[allow(clippy::disallowed_methods)] // std thread, not the async runtime
/// Pre-compile resolvable plugins to populate the AOT cache (T12.3).
fn warm_plugins(plugins_dir: &std::path::Path) {
    let resolver = meltink_scheduler::DirResolver {
        plugins_dir: plugins_dir.to_path_buf(),
    };
    let known = [
        "core/log@0.1.0",
        "core/switch@0.1.0",
        "core/http@0.1.0",
        "core/code-js@0.1.0",
        "core/json@0.1.0",
        "core/emit@0.1.0",
        "core/template@0.1.0",
        "core/dedupe@0.1.0",
        "core/filter@0.1.0",
        "core/delay@0.1.0",
        "core/assert@0.1.0",
        "core/set@0.1.0",
        "core/slack@0.1.0",
        "core/discord@0.1.0",
        "core/llm@0.1.0",
    ];
    use meltink_scheduler::PluginResolver;
    let Ok(rt) = Runtime::new(RuntimeConfig::default()) else {
        return;
    };
    for uses in known {
        if let Some(path) = resolver.resolve(uses) {
            let _ = rt.load_component(&path); // compiles + writes cwasm cache
        }
    }
}

fn spawn_watcher(st: Arc<AppState>) {
    use notify::{RecursiveMode, Watcher};
    let dir = workflows_dir(&st);
    let _ = std::fs::create_dir_all(&dir);
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = match notify::recommended_watcher(tx) {
            Ok(w) => w,
            Err(_) => return,
        };
        if watcher.watch(&dir, RecursiveMode::NonRecursive).is_err() {
            return;
        }
        while let Ok(res) = rx.recv() {
            if res.is_err() {
                continue;
            }
            // Debounce: drain any queued events. Dedicated watcher thread, not
            // the async runtime, so a real sleep is correct.
            #[allow(clippy::disallowed_methods)]
            std::thread::sleep(std::time::Duration::from_millis(100));
            while rx.try_recv().is_ok() {}
            // Re-read all workflows and broadcast.
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if !p.to_string_lossy().contains(".meltink.") {
                        continue;
                    }
                    if let Ok(src) = std::fs::read_to_string(&p) {
                        if let Ok(g) = meltink_core::parse_workflow(&src) {
                            let name = p
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("wf")
                                .to_string();
                            let ev = json!({
                                "type": "graph.loaded",
                                "workflow": name,
                                "rev": hash_hex(&src),
                                "graph": serde_json::to_value(&g).unwrap_or(Value::Null),
                            });
                            let _ = st.events.send(ev.to_string());
                        } else if let Err(err) = meltink_core::parse_workflow(&src) {
                            let name = p
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("wf")
                                .to_string();
                            let ev = json!({"type":"graph.error","workflow":name,"message":err.to_string()});
                            let _ = st.events.send(ev.to_string());
                        }
                    }
                }
            }
        }
    });
}

/// Handle a client→server WS command. Returns an optional reply message.
fn handle_client_command(st: &AppState, text: &str) -> Option<String> {
    let msg: Value = serde_json::from_str(text).ok()?;
    let typ = msg.get("type").and_then(|t| t.as_str())?;
    match typ {
        "graph.save_layout" => {
            let wf = msg.get("workflow").and_then(|w| w.as_str())?;
            let layout = msg.get("layout")?;
            let dir = workflows_dir(st).join(".layout");
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join(format!("{wf}.layout.json"));
            let body = serde_json::to_string_pretty(layout).ok()?;
            if std::fs::write(&path, body).is_ok() {
                Some(json!({"type":"layout.saved","workflow":wf}).to_string())
            } else {
                Some(
                    json!({"type":"graph.error","workflow":wf,"message":"layout write failed"})
                        .to_string(),
                )
            }
        }
        "graph.patch_logic" => {
            let wf = msg.get("workflow").and_then(|w| w.as_str())?;
            let base_rev = msg.get("baseRev").and_then(|r| r.as_str()).unwrap_or("");
            let path = workflows_dir(st).join(format!("{wf}.meltink.yaml"));
            let current = std::fs::read_to_string(&path).ok()?;
            let current_rev = hash_hex(&current);
            if base_rev != current_rev {
                // Reject stale patches so the client reloads a fresh snapshot.
                return Some(
                    json!({
                        "type":"graph.patch_rejected","workflow":wf,
                        "reason":"rev_mismatch","baseRev":base_rev,"currentRev":current_rev
                    })
                    .to_string(),
                );
            }
            // Apply the patch to the CST, validate, then write atomically.
            let patch = msg.get("patch").cloned().unwrap_or(Value::Null);
            match meltink_core::apply_patch(&current, &patch) {
                Ok(updated) => match meltink_core::parse_workflow(&updated) {
                    Ok(g) => {
                        let _ = meltink_core::validate_all(&g, &[]);
                        let tmp = path.with_extension("yaml.tmp");
                        if std::fs::write(&tmp, &updated).is_ok()
                            && std::fs::rename(&tmp, &path).is_ok()
                        {
                            let new_rev = hash_hex(&updated);
                            let _ = st.events.send(
                                json!({
                                    "type":"graph.loaded","workflow":wf,"rev":new_rev,
                                    "graph": serde_json::to_value(&g).unwrap_or(Value::Null)
                                })
                                .to_string(),
                            );
                            Some(
                                json!({"type":"graph.saved","workflow":wf,"rev":new_rev})
                                    .to_string(),
                            )
                        } else {
                            Some(
                                json!({"type":"graph.patch_rejected","workflow":wf,"reason":"invalid_graph","detail":"write failed"})
                                    .to_string(),
                            )
                        }
                    }
                    Err(e) => Some(
                        json!({"type":"graph.patch_rejected","workflow":wf,"reason":"invalid_graph","detail":e.to_string()})
                            .to_string(),
                    ),
                },
                Err(e) => Some(
                    json!({"type":"graph.patch_rejected","workflow":wf,"reason":"invalid_graph","detail":e.to_string()})
                        .to_string(),
                ),
            }
        }
        _ => None,
    }
}

fn hash_hex(s: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    hex::encode(h.finalize())
}
