//! `core/http` action node: outbound HTTP via the host `http.fetch` interface
//! (ADR-10). Egress + SSRF are enforced host-side.

wit_bindgen::generate!({
    path: "../../wit",
    world: "action-node",
    pub_export_macro: true,
    with: {
        "wasi:clocks/types@0.3.0": generate,
        "wasi:clocks/monotonic-clock@0.3.0": generate,
        "wasi:clocks/system-clock@0.3.0": generate,
    },
});

use exports::meltink::engine::action::{Guest, RoutedItem};
use meltink::engine::http::{self, HttpErrorKind, Request};
use meltink::engine::runtime::{self, ExecutionMeta, LogLevel};
use meltink::engine::types::{ErrorKind, Item, NodeError, NodeSpec, PortSpec};

struct HttpNode;

fn port(name: &str) -> PortSpec {
    PortSpec { name: name.into(), label: name.into(), description: None }
}

#[derive(serde::Deserialize)]
struct Config {
    method: String,
    url: String,
    #[serde(default)]
    headers: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    body: Option<serde_json::Value>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

impl Guest for HttpNode {
    async fn describe() -> NodeSpec {
        NodeSpec {
            id: "core/http".into(),
            version: "0.1.0".into(),
            display_name: "HTTP".into(),
            config_schema_json: r#"{"type":"object","required":["method","url"],"properties":{"method":{"enum":["GET","POST","PUT","PATCH","DELETE"]},"url":{"type":"string"},"headers":{"type":"object"},"body":{},"timeout_ms":{"type":"integer","minimum":1}}}"#.into(),
            input_ports: vec![port("in")],
            output_ports: vec![port("out"), port("error")],
            required_credentials: vec![],
            required_egress: vec![],
        }
    }

    async fn execute(
        _meta: ExecutionMeta,
        config_json: Vec<u8>,
        mut input: wit_bindgen::StreamReader<Item>,
    ) -> Result<wit_bindgen::StreamReader<Result<RoutedItem, NodeError>>, NodeError> {
        let config: Config = serde_json::from_slice(&config_json).map_err(|e| NodeError {
            kind: ErrorKind::InvalidConfig,
            message: format!("core/http: bad config: {e}"),
            retry_after_ms: None,
            item_id: None,
        })?;

        runtime::log(LogLevel::Debug, "core/http executing", None);

        let (mut tx, rx) = wit_stream::new::<Result<RoutedItem, NodeError>>();
        wit_bindgen::spawn_local(async move {
            loop {
                let (_r, items) = input.read(Vec::with_capacity(256)).await;
                if items.is_empty() {
                    break;
                }
                for item in items {
                    let out = do_request(&config, item).await;
                    let _ = tx.write(vec![out]).await;
                }
            }
        });
        Ok(rx)
    }
}

async fn do_request(config: &Config, item: Item) -> Result<RoutedItem, NodeError> {
    let mut headers: Vec<(String, String)> =
        config.headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    // Idempotency: forward the item key on mutating methods (ADR-07).
    if matches!(config.method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE") {
        headers.push(("Idempotency-Key".into(), item.idempotency_key.clone()));
    }
    let body = config
        .body
        .as_ref()
        .map(|v| serde_json::to_vec(v).unwrap_or_default());

    let req = Request {
        method: config.method.clone(),
        url: config.url.clone(),
        headers,
        body,
        timeout_ms: config.timeout_ms,
        max_redirects: Some(0),
    };

    match http::fetch(req).await {
        Ok(resp) => {
            let ct = resp
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| "application/octet-stream".into());
            Ok(RoutedItem {
                port: "out".into(),
                data: Item {
                    id: item.id,
                    idempotency_key: item.idempotency_key,
                    content_type: ct,
                    payload: resp.body,
                    headers: resp.headers,
                },
            })
        }
        Err(e) => {
            let kind = match e.kind {
                HttpErrorKind::Retryable => ErrorKind::Retryable,
                HttpErrorKind::RateLimited => ErrorKind::RateLimited,
                HttpErrorKind::AuthFailed => ErrorKind::AuthFailed,
                HttpErrorKind::InvalidConfig => ErrorKind::InvalidConfig,
                HttpErrorKind::EgressDenied => ErrorKind::Fatal,
                HttpErrorKind::Fatal => ErrorKind::Fatal,
            };
            Err(NodeError {
                kind,
                message: e.message,
                retry_after_ms: e.retry_after_ms,
                item_id: Some(item.id),
            })
        }
    }
}

export!(HttpNode);
