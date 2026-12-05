#![allow(dead_code)]
//! Application Intelligence MCP — local-first investigation platform.
//!
//! The crate is deliberately layered: `model` defines what may be recorded,
//! `store` persists it, the tool modules implement the seven MCP tools, and
//! `mcp` binds them to the protocol.

pub mod approval;
pub mod coverage;
pub mod deadline;
pub mod error;
pub mod export;
pub mod ids;
pub mod ingest;
pub mod inspect;
pub mod integrations;
pub mod limits;
pub mod mcp;
pub mod model;
mod package_state;
pub mod project;
pub mod search;
pub mod store;
pub mod validate;
