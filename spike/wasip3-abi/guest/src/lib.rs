wit_bindgen::generate!({
    path: "wit/engine.wit",
    world: "action-node",
    pub_export_macro: true,
});

use exports::spike::engine::action::{Guest, Item, NodeError};
use spike::engine::types::ErrorKind;

struct Spike;

impl Guest for Spike {
    async fn execute(
        _config: Vec<u8>,
        _input: wit_bindgen::StreamReader<Item>,
    ) -> Result<wit_bindgen::StreamReader<Result<Item, NodeError>>, NodeError> {
        Err(NodeError { kind: ErrorKind::Fatal, message: "stub".into() })
    }
}

export!(Spike);
