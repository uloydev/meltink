//! Wasmtime host for Meltink plugins.
//!
//! Instantiates WASI 0.3 components, enforces memory limits, and exposes the
//! `meltink:engine` imports. Outbound HTTP is host-provided (ADR-10); egress and
//! SSRF enforcement live in `http` (T2.5-T2.7).

use std::path::Path;

use wasmtime::component::{Component, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

pub mod guard;
pub mod host;
pub mod run;

use host::{HostState, RuntimeConfig};

/// Generated bindings for the frozen `meltink:engine` contract.
#[allow(missing_docs)]
pub mod bindings {
    wasmtime::component::bindgen!({
        path: "../../wit/",
        world: "action-node",
        with: {
            "wasi": wasmtime_wasi::p3::bindings,
        },
    });
}

/// Errors from the runtime.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RuntimeError {
    /// A Wasmtime-level failure.
    #[error("wasmtime: {0}")]
    Wasmtime(#[from] wasmtime::Error),
    /// The component could not be read.
    #[error("cannot read component {path}: {source}")]
    Io {
        /// Path attempted.
        path: String,
        /// Underlying IO error.
        source: std::io::Error,
    },
    /// The guest returned a `node-error` from `describe`/`execute`.
    #[error("node error: {0}")]
    Node(String),
    /// The per-execution memory limit was exceeded.
    #[error("memory limit exceeded")]
    OutOfMemory,
}

/// A configured runtime: one Wasmtime [`Engine`] shared across executions.
pub struct Runtime {
    engine: Engine,
    config: RuntimeConfig,
}

impl Runtime {
    /// Build a runtime with epoch interruption enabled and the given limits.
    ///
    /// # Errors
    /// Fails if the Wasmtime config or engine cannot be created.
    pub fn new(config: RuntimeConfig) -> Result<Self, RuntimeError> {
        let mut cfg = Config::new();
        cfg.wasm_component_model(true);
        cfg.wasm_component_model_async(true);
        cfg.epoch_interruption(true);
        cfg.consume_fuel(false);
        let engine = Engine::new(&cfg)?;
        // Epoch ticker (T2.3): bump the epoch every 10ms so a per-call deadline
        // traps runaway guest loops. The ticker owns its own Engine clone.
        {
            let ticker_engine = engine.clone();
            std::thread::Builder::new()
                .name("meltink-epoch".into())
                .spawn(move || {
                    loop {
                        // Dedicated ticker thread, not the async runtime: a real
                        // sleep is correct here (wakes every 10ms).
                        #[allow(clippy::disallowed_methods)]
                        std::thread::sleep(std::time::Duration::from_millis(10));
                        ticker_engine.increment_epoch();
                    }
                })
                .map_err(|e| RuntimeError::Wasmtime(wasmtime::Error::from(e)))?;
        }
        Ok(Self { engine, config })
    }

    /// The shared engine (for the epoch ticker, T2.3).
    #[must_use]
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Compile a component from a file, using the AOT cache when available (T2.4).
    ///
    /// # Errors
    /// Fails if the file cannot be read or the component does not compile.
    pub fn load_component(&self, path: &Path) -> Result<Component, RuntimeError> {
        // AOT cache (T2.4): key by the SHA-256 of the wasm bytes; store compiled
        // artifacts under `.meltink/cache/`. On miss, compile and populate.
        let bytes = std::fs::read(path).map_err(|source| RuntimeError::Io {
            path: path.display().to_string(),
            source,
        })?;
        let key = sha256_hex(&bytes);
        let cache_dir = std::path::PathBuf::from(".meltink/cache");
        let cache_path = cache_dir.join(format!("{key}.cwasm"));

        if let Ok(compiled) = std::fs::read(&cache_path) {
            // SAFETY: `compiled` was produced by `Component::serialize` from a
            // component compiled by this same Wasmtime version into this cache
            // dir. Deserializing untrusted bytes is UB, but the cache is local
            // and version-keyed by the digest; a version mismatch fails closed.
            #[allow(unsafe_code)]
            let deserialized = unsafe { Component::deserialize(&self.engine, &compiled) };
            if let Ok(c) = deserialized {
                return Ok(c);
            }
        }

        let component = Component::new(&self.engine, &bytes).map_err(RuntimeError::Wasmtime)?;
        // Populate the cache best-effort; failure to write is not fatal.
        if std::fs::create_dir_all(&cache_dir).is_ok()
            && let Ok(serialized) = component.serialize()
        {
            let _ = std::fs::write(&cache_path, serialized);
        }
        Ok(component)
    }

    /// Instantiate a component into a fresh per-execution store.
    ///
    /// # Errors
    /// Fails if the component's imports are not satisfied or instantiation traps.
    pub async fn instantiate(&self, component: &Component) -> Result<Instance, RuntimeError> {
        let state = HostState::new(&self.config)?;
        let mut store = Store::new(&self.engine, state);
        store.limiter(|s| &mut s.limits);
        // Per-call deadline: the ticker fires every 10ms, so a deadline of N
        // ticks bounds a call to ~N*10ms. Default 30s.
        let ticks = (self.config.timeout_ms / 10).max(1);
        store.set_epoch_deadline(ticks);

        let mut linker: Linker<HostState> = Linker::new(&self.engine);
        wasmtime_wasi::p3::add_to_linker(&mut linker)?;
        bindings::meltink::engine::runtime::add_to_linker::<HostState, HostState>(
            &mut linker,
            get_host_state,
        )?;
        bindings::meltink::engine::credentials::add_to_linker::<HostState, HostState>(
            &mut linker,
            get_host_state,
        )?;
        bindings::meltink::engine::http::add_to_linker::<HostState, HostState>(
            &mut linker,
            get_host_state,
        )?;
        bindings::meltink::engine::expr::add_to_linker::<HostState, HostState>(
            &mut linker,
            get_host_state,
        )?;

        let bindings =
            bindings::ActionNode::instantiate_async(&mut store, component, &linker).await?;
        Ok(Instance { store, bindings })
    }
}

/// Hex SHA-256 of a byte slice (AOT cache key).
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

/// Identity accessor used as the linker's store-data getter.
fn get_host_state(s: &mut HostState) -> &mut HostState {
    s
}

/// A live component instance with its own store.
pub struct Instance {
    store: Store<HostState>,
    bindings: bindings::ActionNode,
}

impl Instance {
    /// Call the guest's `describe` to fetch its node spec.
    ///
    /// # Errors
    /// Fails if the guest traps or returns an error.
    pub async fn describe(&mut self) -> Result<host::NodeSpec, RuntimeError> {
        let action = self.bindings.meltink_engine_action();
        let store = &mut self.store;
        let res = store
            .run_concurrent(async |accessor| action.call_describe(accessor).await)
            .await
            .map_err(RuntimeError::Wasmtime)?;
        res.map_err(RuntimeError::Wasmtime)
    }

    /// Access the store (for the scheduler's stream bridge, T2.10).
    pub fn store(&mut self) -> &mut Store<HostState> {
        &mut self.store
    }

    /// Drain captured guest log records.
    pub fn take_logs(&mut self) -> Vec<host::LogRecord> {
        self.store.data_mut().take_logs()
    }

    /// Run a node over `items`, collecting every routed item or per-item error.
    ///
    /// # Errors
    /// Returns [`RuntimeError::Node`] if the guest rejects the whole stream, or
    /// [`RuntimeError::Wasmtime`] on a trap.
    #[allow(clippy::disallowed_types)] // short non-async critical sections only
    pub async fn run_execute(
        &mut self,
        meta: bindings::meltink::engine::runtime::ExecutionMeta,
        config_json: Vec<u8>,
        items: Vec<bindings::meltink::engine::types::Item>,
    ) -> Result<Vec<run::NodeOutput>, RuntimeError> {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, Mutex};

        type Routed = bindings::meltink::engine::types::RoutedItem;
        let collected: Arc<Mutex<Vec<Result<Routed, host::NodeError>>>> =
            Arc::new(Mutex::new(Vec::new()));
        let done = Arc::new(AtomicBool::new(false));
        let setup_err: Arc<Mutex<Option<host::NodeError>>> = Arc::new(Mutex::new(None));
        let action = self.bindings.meltink_engine_action();
        let store = &mut self.store;

        let input =
            wasmtime::component::StreamReader::<bindings::meltink::engine::types::Item>::new(
                &mut *store,
                items,
            )
            .map_err(RuntimeError::Wasmtime)?;

        let out = collected.clone();
        let done_flag = done.clone();
        let err_slot = setup_err.clone();
        let out_len = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let last_len = Arc::new(std::sync::atomic::AtomicUsize::new(0));

        store
            .run_concurrent(async |accessor| {
                let outer = action
                    .call_execute(accessor, meta.clone(), config_json.clone(), input)
                    .await?;
                let reader = match outer {
                    Ok(r) => r,
                    Err(e) => {
                        if let Ok(mut g) = err_slot.lock() {
                            *g = Some(e);
                        }
                        return Ok::<(), wasmtime::Error>(());
                    }
                };
                accessor.with(|mut access| {
                    reader.pipe(
                        &mut access,
                        run::CollectConsumer::new(out, done_flag.clone(), out_len.clone()),
                    )
                })?;
                // Completion: the guest writes its output then ends. The stream
                // end signal is not reliably delivered by this Wasmtime version,
                // so we drive the store and stop once output has been observed
                // and the guest has gone quiet for a bounded number of yields.
                // Completion is detected by wall clock, not spin count, because
                // guest tasks may await async host calls (e.g. expr.eval) for an
                // unpredictable number of event-loop turns before first output.
                let start = tokio::time::Instant::now();
                let mut last_change = start;
                let mut seen = false;
                while !done_flag.load(Ordering::SeqCst) {
                    tokio::task::yield_now().await;
                    let len = out_len.load(Ordering::SeqCst);
                    if len != last_len.load(Ordering::SeqCst) {
                        last_len.store(len, Ordering::SeqCst);
                        last_change = tokio::time::Instant::now();
                        seen = true;
                    }
                    if seen && last_change.elapsed() > std::time::Duration::from_millis(150) {
                        break;
                    }
                    if start.elapsed() > std::time::Duration::from_secs(30) {
                        break;
                    }
                }
                Ok(())
            })
            .await
            .map_err(RuntimeError::Wasmtime)?
            .map_err(RuntimeError::Wasmtime)?;

        if let Ok(g) = setup_err.lock()
            && let Some(e) = g.as_ref()
        {
            return Err(RuntimeError::Node(e.message.clone()));
        }

        let items = collected.lock().map(|g| g.clone()).unwrap_or_default();
        let mut outputs = Vec::with_capacity(items.len());
        for r in items {
            match r {
                Ok(routed) => outputs.push(run::NodeOutput::Item {
                    port: routed.port,
                    item: routed.data,
                }),
                Err(e) => outputs.push(run::NodeOutput::Error(e)),
            }
        }
        Ok(outputs)
    }
}

/// Convenience: build a `WasiCtx` + `ResourceTable` pair for a store.
pub(crate) fn wasi_ctx() -> (WasiCtx, ResourceTable) {
    (WasiCtx::builder().build(), ResourceTable::new())
}

impl WasiView for HostState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}
