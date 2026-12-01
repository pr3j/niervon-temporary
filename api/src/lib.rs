//! niervon-api — the bridge crate between the Flutter app and the
//! tested `niervon-core` / `niervon-storage` engine.
//!
//! Everything the bridge scans lives in the [`api`] module (see
//! `api.rs` for the design rules); this root module is just the
//! facade `flutter_rust_bridge_codegen` hooks into (`rust_input:
//! crate::api`), plus the generated glue it injects.

#![allow(non_snake_case, non_camel_case_types)]

pub mod api;

mod frb_generated;

pub use api::*;
