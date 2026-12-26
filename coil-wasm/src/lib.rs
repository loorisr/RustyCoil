//! WebAssembly binding of the RustyCoil engine (web interface).
//!
//! All functions exchange JSON strings. The logic is in [`rustycoil::api`],
//! testable natively; the `#[wasm_bindgen]` functions only wrap it.

use rustycoil::api;
use wasm_bindgen::prelude::*;

fn js_err(e: String) -> JsValue {
    JsValue::from_str(&e)
}

/// Default coil (JSON).
#[wasm_bindgen]
pub fn default_coil() -> String {
    api::default_coil()
}

/// Checks a coil: `{ ok, errors, warnings, info }`.
#[wasm_bindgen]
pub fn validate(coil_json: &str) -> String {
    api::validate(coil_json)
}

/// Regular circuiting: `{ n_rows, n_tubes_row, n_circuits, counterflow }` →
/// list of circuits.
#[wasm_bindgen]
pub fn regular_circuits(request_json: &str) -> Result<String, JsValue> {
    api::regular_circuits(request_json).map_err(js_err)
}

/// Computes an operating point (JSON request → JSON result).
#[wasm_bindgen]
pub fn simulate(request_json: &str) -> Result<String, JsValue> {
    api::simulate(request_json).map_err(js_err)
}

/// Searches the coils that reach a capacity within given limits (JSON
/// request → JSON result).
#[wasm_bindgen]
pub fn size(request_json: &str) -> Result<String, JsValue> {
    api::size(request_json).map_err(js_err)
}
