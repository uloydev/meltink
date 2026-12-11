//! Core of Meltink: `.meltink.yaml` parsing into a comment-preserving CST,
//! compilation to a validated [`GraphIr`], DAG acyclicity checks, and egress
//! policy validation.
//!
//! This crate has **zero internal dependencies** (`draft-doc.md` §8). Contracts:
//! `docs/06-graph-ir-and-logicpatch.md`, `wit/meltink-engine.wit`.

pub mod apply;
pub mod error;
pub mod expr;
pub mod ir;
pub mod parse;
pub mod validate;

pub use apply::apply_patch;
pub use error::CoreError;
pub use ir::{EdgeIr, ErrorKind, GraphIr, Join, Mode, NodeIr, Overflow, RetryPolicy, Settings};
pub use parse::parse_workflow;
pub use validate::{validate, validate_all};
