//! JSON interface, used by the WebAssembly binding and the command line.

use crate::geom::{self, Coil, Geometry};
use crate::rating::{self, Request};
use crate::sizing::{self, SizeRequest};
use serde::Deserialize;
use serde_json::json;

fn parse<'a, T: Deserialize<'a>>(text: &'a str, what: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("invalid {what}: {e}"))
}

/// Default coil.
pub fn default_coil() -> String {
    serde_json::to_string(&Coil::default()).unwrap_or_default()
}

/// Checks a coil: `{ ok, errors, warnings, info }`.
pub fn validate(coil_json: &str) -> String {
    let geometry = parse::<Coil>(coil_json, "coil").map_err(|e| vec![e]).and_then(|c| Geometry::new(&c));
    match geometry {
        Ok(g) => json!({ "ok": true, "errors": [], "warnings": g.warnings(), "info": g.info() }),
        Err(e) => json!({ "ok": false, "errors": e, "warnings": [], "info": null }),
    }
    .to_string()
}

#[derive(Deserialize)]
struct Regular {
    n_rows: usize,
    n_tubes_row: usize,
    n_circuits: usize,
    counterflow: bool,
}

/// Regular circuiting, as a list of circuits.
pub fn regular_circuits(request: &str) -> Result<String, String> {
    let r: Regular = parse(request, "request")?;
    let c = geom::regular_circuits(r.n_rows, r.n_tubes_row, r.n_circuits, r.counterflow)?;
    serde_json::to_string(&c).map_err(|e| e.to_string())
}

/// Computes an operating point. Fields left out take their default value.
pub fn simulate(request: &str) -> Result<String, String> {
    let r: Request = parse(request, "request")?;
    serde_json::to_string(&rating::run(&r)?).map_err(|e| e.to_string())
}

/// Searches the coils that reach a capacity within given limits.
pub fn size(request: &str) -> Result<String, String> {
    let r: SizeRequest = parse(request, "request")?;
    serde_json::to_string(&sizing::size(&r)?).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let v: serde_json::Value = serde_json::from_str(&validate(&default_coil())).unwrap();
        assert_eq!(v["ok"], true);
        let r: serde_json::Value = serde_json::from_str(&simulate("{}").unwrap()).unwrap();
        assert!(r["q_w"].as_f64().unwrap() > 1e4);
        assert_eq!(r["tubes"].as_array().unwrap().len(), 80);
    }

    #[test]
    fn errors_are_reported() {
        assert!(simulate("{").is_err());
        assert!(simulate(r#"{"air_flow": 3}"#).unwrap_err().contains("air_flow"));
        assert!(simulate(r#"{"fluid_t_in_c": -5}"#).unwrap_err().contains("freezing"));
        assert!(validate(r#"{"n_rows": 0}"#).contains("rows"));
        assert!(regular_circuits(r#"{"n_rows":4,"n_tubes_row":20,"n_circuits":30,"counterflow":true}"#).is_err());
    }
}
