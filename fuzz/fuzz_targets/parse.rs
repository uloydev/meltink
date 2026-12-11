#![no_main]
//! Fuzz the workflow parser + validator: arbitrary input must never panic.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(graph) = meltink_core::parse_workflow(text) {
            let _ = meltink_core::validate_all(&graph, &[]);
        }
    }
});
