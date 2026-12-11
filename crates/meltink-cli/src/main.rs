//! The `meltink` binary. Contract: `docs/26-cli-reference.md`.
//!
//! MVP command surface is built incrementally; `validate` lands in M1.

use std::io::Write;

mod server;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("--version" | "-V") => {
            let _ = writeln!(std::io::stdout(), "meltink {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--help" | "-h") => {
            usage();
            ExitCode::SUCCESS
        }
        Some("validate") => validate(&args[1..]),
        Some("run") => run(&args[1..]),
        Some("plugin") => plugin(&args[1..]),
        Some("test") => test(&args[1..]),
        Some("serve") => serve(&args[1..], false),
        Some("dev") => serve(&args[1..], true),
        Some(other) => {
            let _ = writeln!(std::io::stderr(), "unknown command: {other}");
            usage();
            ExitCode::from(2)
        }
    }
}

fn usage() {
    let _ = writeln!(
        std::io::stdout(),
        "meltink {}\n\nusage:\n  meltink validate <workflow.yaml> [--allow <host>]...\n  meltink run <workflow.yaml> [--payload <json|@file>] [--plugins <dir>]\n  meltink plugin lock [--plugins <dir>] [--out meltink.lock]\n  meltink test [<fixture.yaml>...] [--plugins <dir>]\n  meltink serve [--bind <addr>] [--token <t>] [--db <path>] [--plugins <dir>]\n  meltink dev [--bind <addr>]\n  meltink --version",
        env!("CARGO_PKG_VERSION")
    );
}

fn serve(args: &[String], dev: bool) -> ExitCode {
    let mut bind = "127.0.0.1:3000".to_string();
    let mut token: Option<String> = None;
    let mut db = ".meltink/state.db".to_string();
    let mut plugins = meltink_scheduler::default_plugins_dir();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--bind" => {
                if let Some(v) = it.next() {
                    bind = v.clone();
                }
            }
            "--token" => {
                if let Some(v) = it.next() {
                    token = Some(v.clone());
                }
            }
            "--db" => {
                if let Some(v) = it.next() {
                    db = v.clone();
                }
            }
            "--plugins" => {
                if let Some(v) = it.next() {
                    plugins = std::path::PathBuf::from(v);
                }
            }
            other => {
                let _ = writeln!(std::io::stderr(), "unknown flag: {other}");
                return ExitCode::from(2);
            }
        }
    }
    // Refuse non-loopback bind without a token (fail closed).
    let is_loopback =
        bind.starts_with("127.0.0.1") || bind.starts_with("localhost") || bind.starts_with("[::1]");
    if !is_loopback && token.is_none() {
        let _ = writeln!(
            std::io::stderr(),
            "refusing non-loopback bind without --token"
        );
        return ExitCode::from(2);
    }
    if let Some(parent) = std::path::Path::new(&db).parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let cfg = server::ServerConfig {
        bind,
        project_dir: std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")),
        plugins_dir: plugins,
        db_path: db,
        token,
    };
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "runtime: {e}");
            return ExitCode::from(1);
        }
    };
    let _ = writeln!(
        std::io::stdout(),
        "meltink {} listening on {}",
        if dev { "dev" } else { "serve" },
        cfg.bind
    );
    match rt.block_on(server::serve(cfg)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "server error: {e}");
            ExitCode::from(1)
        }
    }
}

fn test(args: &[String]) -> ExitCode {
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    let mut plugins_dir = meltink_scheduler::default_plugins_dir();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--plugins" => {
                if let Some(p) = it.next() {
                    plugins_dir = std::path::PathBuf::from(p);
                }
            }
            other if other.starts_with('-') => {
                let _ = writeln!(std::io::stderr(), "unknown flag: {other}");
                return ExitCode::from(2);
            }
            other => files.push(std::path::PathBuf::from(other)),
        }
    }
    if files.is_empty() {
        // Default: tests/*.test.yaml
        if let Ok(rd) = std::fs::read_dir("tests") {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("yaml")
                    && p.to_string_lossy().contains(".test.")
                {
                    files.push(p);
                }
            }
        }
    }
    if files.is_empty() {
        let _ = writeln!(std::io::stderr(), "no fixtures found (tests/*.test.yaml)");
        return ExitCode::from(2);
    }

    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "runtime: {e}");
            return ExitCode::from(1);
        }
    };

    let mut passed = 0usize;
    let mut failed = 0usize;
    for f in &files {
        match rt.block_on(meltink_test::run_fixture(f, &plugins_dir)) {
            Ok(n) => {
                passed += n;
                let _ = writeln!(std::io::stdout(), "ok: {} ({n} cases)", f.display());
            }
            Err(e) => {
                failed += 1;
                let _ = writeln!(std::io::stderr(), "FAIL: {}: {e}", f.display());
            }
        }
    }
    let _ = writeln!(
        std::io::stdout(),
        "{passed} cases passed, {failed} fixtures failed"
    );
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(3)
    }
}

fn plugin(args: &[String]) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("lock") => plugin_lock(&args[1..]),
        _ => {
            let _ = writeln!(
                std::io::stderr(),
                "usage: meltink plugin lock [--plugins <dir>] [--out <file>]"
            );
            ExitCode::from(2)
        }
    }
}

fn plugin_lock(args: &[String]) -> ExitCode {
    let mut plugins_dir = meltink_scheduler::default_plugins_dir();
    let mut out_path = std::path::PathBuf::from("meltink.lock");
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--plugins" => {
                if let Some(p) = it.next() {
                    plugins_dir = std::path::PathBuf::from(p);
                }
            }
            "--out" => {
                if let Some(p) = it.next() {
                    out_path = std::path::PathBuf::from(p);
                }
            }
            other => {
                let _ = writeln!(std::io::stderr(), "unknown flag: {other}");
                return ExitCode::from(2);
            }
        }
    }

    // Known built-in plugins -> (uses id, artifact path).
    let known = [
        ("core/log@0.1.0", "node-log", "node_log.wasm"),
        ("core/switch@0.1.0", "node-switch", "node_switch.wasm"),
        ("core/http@0.1.0", "node-http", "node_http.wasm"),
        ("core/code-js@0.1.0", "node-code-js", "node_code_js.wasm"),
    ];
    let mut lf = meltink_scheduler::lockfile::LockFile::default();
    for (uses, dir, wasm) in known {
        let path = plugins_dir
            .join(dir)
            .join("target/wasm32-wasip3/debug")
            .join(wasm);
        if !path.exists() {
            continue;
        }
        match meltink_scheduler::lockfile::LockFile::hash_file(&path) {
            Ok(sha) => {
                lf.plugins.insert(
                    uses.to_string(),
                    meltink_scheduler::lockfile::LockEntry {
                        version: "0.1.0".into(),
                        sha256: sha,
                    },
                );
            }
            Err(e) => {
                let _ = writeln!(std::io::stderr(), "cannot hash {}: {e}", path.display());
                return ExitCode::from(1);
            }
        }
    }
    match std::fs::write(&out_path, lf.to_toml()) {
        Ok(()) => {
            let _ = writeln!(
                std::io::stdout(),
                "wrote {} ({} plugins)",
                out_path.display(),
                lf.plugins.len()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            let _ = writeln!(
                std::io::stderr(),
                "cannot write {}: {e}",
                out_path.display()
            );
            ExitCode::from(1)
        }
    }
}

fn run(args: &[String]) -> ExitCode {
    let mut file: Option<&str> = None;
    let mut payload: Option<String> = None;
    let mut plugins: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--payload" => match it.next() {
                Some(p) => payload = Some(p.clone()),
                None => {
                    let _ = writeln!(std::io::stderr(), "--payload requires a value");
                    return ExitCode::from(2);
                }
            },
            "--plugins" => match it.next() {
                Some(p) => plugins = Some(p.clone()),
                None => {
                    let _ = writeln!(std::io::stderr(), "--plugins requires a value");
                    return ExitCode::from(2);
                }
            },
            other if other.starts_with('-') => {
                let _ = writeln!(std::io::stderr(), "unknown flag: {other}");
                return ExitCode::from(2);
            }
            other => file = Some(other),
        }
    }

    let Some(file) = file else {
        let _ = writeln!(std::io::stderr(), "run: missing workflow path");
        return ExitCode::from(2);
    };

    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "cannot read {file}: {e}");
            return ExitCode::from(2);
        }
    };
    let graph = match meltink_core::parse_workflow(&src) {
        Ok(g) => g,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "error: {e}");
            return ExitCode::from(3);
        }
    };

    // Build the initial trigger item from --payload (inline JSON or @file).
    let body = match payload {
        Some(p) => {
            let text = if let Some(path) = p.strip_prefix('@') {
                match std::fs::read_to_string(path) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = writeln!(std::io::stderr(), "cannot read payload {path}: {e}");
                        return ExitCode::from(2);
                    }
                }
            } else {
                p
            };
            serde_json::from_str::<serde_json::Value>(&text).unwrap_or(serde_json::Value::Null)
        }
        None => serde_json::json!({}),
    };
    let item = meltink_runtime::bindings::meltink::engine::types::Item {
        id: "trigger-1".into(),
        idempotency_key: "trigger-1".into(),
        content_type: "application/json".into(),
        payload: serde_json::to_vec(&body).unwrap_or_default(),
        headers: Vec::new(),
    };

    let resolver = meltink_scheduler::DirResolver {
        plugins_dir: plugins.map_or_else(
            meltink_scheduler::default_plugins_dir,
            std::path::PathBuf::from,
        ),
    };
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "runtime: {e}");
            return ExitCode::from(1);
        }
    };
    let result = rt.block_on(meltink_scheduler::run_stream(
        &graph,
        &resolver,
        meltink_runtime::host::RuntimeConfig::default(),
        vec![item],
    ));
    match result {
        Ok(outputs) => {
            let total: usize = outputs.values().map(Vec::len).sum();
            let _ = writeln!(
                std::io::stdout(),
                "ok: {} ({} items across {} node-ports)",
                graph.name,
                total,
                outputs.len()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "error: {e}");
            ExitCode::from(1)
        }
    }
}

fn validate(args: &[String]) -> ExitCode {
    let mut file: Option<&str> = None;
    let mut allow: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--allow" => match it.next() {
                Some(h) => allow.push(h.clone()),
                None => {
                    let _ = writeln!(std::io::stderr(), "--allow requires a host");
                    return ExitCode::from(2);
                }
            },
            other if other.starts_with('-') => {
                let _ = writeln!(std::io::stderr(), "unknown flag: {other}");
                return ExitCode::from(2);
            }
            other => file = Some(other),
        }
    }

    let Some(file) = file else {
        let _ = writeln!(std::io::stderr(), "validate: missing workflow path");
        return ExitCode::from(2);
    };

    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "cannot read {file}: {e}");
            return ExitCode::from(2);
        }
    };

    match meltink_core::parse_workflow(&src) {
        Ok(graph) => {
            let errors = meltink_core::validate_all(&graph, &allow);
            if errors.is_empty() {
                let _ = writeln!(
                    std::io::stdout(),
                    "ok: {file} ({} nodes)",
                    graph.nodes.len()
                );
                ExitCode::SUCCESS
            } else {
                for e in &errors {
                    let _ = writeln!(std::io::stderr(), "error: {e}");
                }
                ExitCode::from(3)
            }
        }
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "error: {e}");
            ExitCode::from(3)
        }
    }
}
