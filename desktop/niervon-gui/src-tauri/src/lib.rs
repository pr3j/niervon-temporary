// NOTE: The Tauri entry point lives in main.rs (single source of truth for
// the invoke_handler list). This lib target only re-exports the backend
// modules so `cargo check` covers them without a divergent second handler.
pub mod commands;
pub mod license;
pub mod state;