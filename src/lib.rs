//! Splitscreen Workspace – przepisane z Electrona na Rust.
//!
//! Moduły "czystej logiki" (bez GUI) są w pełni testowalne:
//! `ot`, `protocol`, `model`, `expr`, `calc`, `layout`, `jsnum`.
pub mod app;
pub mod calc;
pub mod expr;
pub mod graph;
pub mod jsnum;
pub mod layout;
pub mod model;
pub mod net;
pub mod ot;
pub mod paint;
pub mod protocol;
pub mod server;
pub mod theme;
