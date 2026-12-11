//! Host state and `meltink:engine` import implementations.

use std::collections::BTreeMap;
use std::sync::Arc;

use wasmtime::StoreLimits;
use wasmtime::component::{Access, Accessor, HasData, ResourceTable};
use wasmtime_wasi::WasiCtx;

use crate::{RuntimeError, bindings};

pub use bindings::meltink::engine::types::{ErrorKind, NodeError, NodeSpec, PortSpec};

/// A map of URL -> (status, body) used to stub HTTP in offline tests.
pub type HttpMock = std::collections::BTreeMap<String, (u16, Vec<u8>)>;

/// Runtime configuration for one execution's store.
#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    /// Per-store linear-memory cap in bytes.
    pub memory_bytes: usize,
    /// Per-node state quota in bytes (enforced by `set-state`).
    pub state_quota_bytes: usize,
    /// Allowed egress hosts (pre-DNS allowlist).
    pub egress_allow: Arc<Vec<String>>,
    /// Whether to allow non-allowlisted hosts (dev only).
    pub allow_all_egress: bool,
    /// Mocked HTTP responses for offline tests: URL -> (status, body).
    pub http_mock: Option<Arc<HttpMock>>,
    /// Per-call execution timeout in milliseconds (epoch deadline).
    pub timeout_ms: u64,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            memory_bytes: 64 * 1024 * 1024,
            state_quota_bytes: 1024 * 1024,
            egress_allow: Arc::new(Vec::new()),
            allow_all_egress: false,
            http_mock: None,
            timeout_ms: 30_000,
        }
    }
}

/// Per-execution host state.
pub struct HostState {
    pub(crate) wasi: WasiCtx,
    pub(crate) table: ResourceTable,
    pub(crate) limits: StoreLimits,
    config: Arc<RuntimeConfig>,
    state: BTreeMap<String, Vec<u8>>,
    logs: Vec<LogRecord>,
}

/// A captured log line from a guest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRecord {
    /// Level as a string (`debug`/`info`/`warn`/`error`).
    pub level: String,
    /// Message.
    pub message: String,
    /// Optional structured fields (JSON text).
    pub fields: Option<String>,
}

impl HostState {
    /// Create host state for a fresh store.
    ///
    /// # Errors
    /// Fails if the WASI context cannot be built.
    pub fn new(config: &RuntimeConfig) -> Result<Self, RuntimeError> {
        let (wasi, table) = crate::wasi_ctx();
        let limits = wasmtime::StoreLimitsBuilder::new()
            .memory_size(config.memory_bytes)
            .build();
        Ok(Self {
            wasi,
            table,
            limits,
            config: Arc::new(config.clone()),
            state: BTreeMap::new(),
            logs: Vec::new(),
        })
    }

    /// Drain captured log records.
    pub fn take_logs(&mut self) -> Vec<LogRecord> {
        std::mem::take(&mut self.logs)
    }

    /// The configured egress allowlist.
    #[must_use]
    pub fn egress_allow(&self) -> &[String] {
        &self.config.egress_allow
    }

    /// Whether non-allowlisted egress is permitted (dev only).
    #[must_use]
    pub fn allow_all_egress(&self) -> bool {
        self.config.allow_all_egress
    }
}

// --- sync host trait (runtime.log) ---

impl bindings::meltink::engine::runtime::Host for HostState {
    fn log(
        &mut self,
        level: bindings::meltink::engine::runtime::LogLevel,
        message: String,
        fields_json: Option<String>,
    ) {
        self.logs.push(LogRecord {
            level: format!("{level:?}").to_lowercase(),
            message,
            fields: fields_json,
        });
    }
}

// --- async host traits (store-access) ---

impl<T> bindings::meltink::engine::runtime::HostWithStore<T> for HostState
where
    T: 'static,
{
    async fn get_state(
        accessor: &Accessor<T, Self>,
        key: String,
        _scope: bindings::meltink::engine::runtime::StateScope,
    ) -> Result<Option<Vec<u8>>, String> {
        accessor.with(|mut access| {
            let me: &mut Self = access.get();
            Ok(me.state.get(&key).cloned())
        })
    }

    async fn set_state(
        accessor: &Accessor<T, Self>,
        key: String,
        value: Vec<u8>,
        _scope: bindings::meltink::engine::runtime::StateScope,
        _ttl_seconds: Option<u64>,
    ) -> Result<bool, String> {
        accessor.with(|mut access| {
            let me: &mut Self = access.get();
            if value.len() > me.config.state_quota_bytes {
                return Ok(false);
            }
            me.state.insert(key, value);
            Ok(true)
        })
    }
}

impl<T> bindings::meltink::engine::credentials::HostWithStore<T> for HostState
where
    T: 'static,
{
    async fn get_secret(
        _accessor: &Accessor<T, Self>,
        _alias: String,
    ) -> Result<String, bindings::meltink::engine::credentials::CredError> {
        // Credentials are wired in M3 (vault). Deny for now.
        Err(bindings::meltink::engine::credentials::CredError::Unauthorized)
    }

    async fn get_oauth_token(
        _accessor: &Accessor<T, Self>,
        _alias: String,
    ) -> Result<
        bindings::meltink::engine::credentials::OauthToken,
        bindings::meltink::engine::credentials::CredError,
    > {
        Err(bindings::meltink::engine::credentials::CredError::Unauthorized)
    }
}

impl<T> bindings::meltink::engine::http::HostWithStore<T> for HostState
where
    T: 'static,
{
    async fn fetch(
        accessor: &Accessor<T, Self>,
        req: bindings::meltink::engine::http::Request,
    ) -> Result<bindings::meltink::engine::http::Response, bindings::meltink::engine::http::HttpError>
    {
        // Egress + SSRF + real request land in T2.5-T2.7.
        let _ = accessor;
        Err(bindings::meltink::engine::http::HttpError {
            kind: bindings::meltink::engine::http::HttpErrorKind::EgressDenied,
            message: format!("http.fetch not yet wired for {}", req.url),
            retry_after_ms: None,
        })
    }
}

/// Marker impl for the `types` interface (no functions).
impl bindings::meltink::engine::types::Host for HostState {}

/// Host-evaluated JSONata (ADR-11). Deterministic, no JS.
impl bindings::meltink::engine::expr::Host for HostState {
    fn eval(&mut self, source: String, data_json: String) -> Result<String, String> {
        let item: serde_json::Value =
            serde_json::from_str(&data_json).map_err(|e| format!("invalid item json: {e}"))?;
        let bindings = meltink_scripting::Bindings {
            item,
            exec: serde_json::Value::Null,
            state: serde_json::Value::Null,
        };
        let out = meltink_scripting::eval(&source, &bindings).map_err(|e| e.to_string())?;
        serde_json::to_string(&out).map_err(|e| e.to_string())
    }
}

// Empty sync supertraits required alongside the async `HostWithStore` impls.
impl bindings::meltink::engine::credentials::Host for HostState {}
impl bindings::meltink::engine::http::Host for HostState {}

impl HasData for HostState {
    type Data<'a> = &'a mut HostState;
}

fn _assert_access(_a: Access<'_, HostState, HostState>) {}
