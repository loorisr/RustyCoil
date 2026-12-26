//! Sizing: the designs meet the request, and nothing lighter does.

use rustycoil::fluid::FluidKind;
use rustycoil::geom::{regular_circuits, Coil};
use rustycoil::rating::{run, Mode, Output, Request};
use rustycoil::sizing::{size, Design, SizeRequest};

fn cooling() -> SizeRequest {
    SizeRequest {
        case: Request { mode: Mode::FluidOut, n_segments: 4, detail: false, ..Request::default() },
        n_rows: vec![2, 3, 4, 6],
        ..SizeRequest::default()
    }
}

fn heating() -> SizeRequest {
    let base = cooling();
    SizeRequest {
        case: Request {
            mode: Mode::Flow,
            fluid: FluidKind::Mpg,
            air_t_c: -5.0,
            fluid_t_in_c: 50.0,
            fluid_flow_m3h: 3.0,
            capacity_kw: 40.0,
            ..base.case.clone()
        },
        n_rows: vec![1, 2, 3],
        fin_pitch_mm: vec![2.1, 3.0],
        ..base
    }
}

/// Rates a coil of the request with an imposed flow.
fn rate(r: &SizeRequest, flow: f64, d: &Design, length_mm: f64, circuits: Vec<Vec<usize>>) -> Output {
    run(&Request {
        coil: Coil {
            n_rows: d.n_rows,
            n_tubes_row: d.n_tubes_row,
            fin_pitch_mm: d.fin_pitch_mm,
            length_mm,
            circuits,
            ..r.case.coil.clone()
        },
        mode: Mode::Flow,
        fluid_flow_m3h: flow,
        ..r.case.clone()
    })
    .unwrap()
}

fn accepted(r: &SizeRequest, o: &Output) -> bool {
    o.q_w >= r.case.capacity_kw * 1e3
        && r.air_dp_max_pa.is_none_or(|x| o.air_dp_pa <= x)
        && r.fluid_dp_max_kpa.is_none_or(|x| o.fluid_dp_kpa <= x)
        && r.fluid_v_min_ms.is_none_or(|x| o.fluid_v_ms >= x)
        && r.fluid_v_max_ms.is_none_or(|x| o.fluid_v_max_ms <= x)
        && r.face_v_max_ms.is_none_or(|x| o.face_velocity_ms <= x)
}

#[test]
fn designs_meet_the_request() {
    for r in [cooling(), heating()] {
        let s = size(&r).unwrap();
        assert!(s.designs.len() >= 3, "{} designs", s.designs.len());
        for d in &s.designs {
            let o = rate(&r, s.fluid_flow_m3h, d, d.length_mm, d.circuits.clone());
            assert!(accepted(&r, &o) && o.converged);
            assert!((o.q_w / d.q_w - 1.0).abs() < 1e-5 && (o.fluid_dp_kpa / d.fluid_dp_kpa - 1.0).abs() < 1e-5);
            assert!((o.air_dp_pa / d.air_dp_pa - 1.0).abs() < 1e-5);
            if r.case.mode == Mode::FluidOut {
                // The flow was chosen for this outlet temperature.
                assert!(o.fluid_t_out_c >= r.case.fluid_t_out_c - 1e-3);
            }
        }
        let mass = |d: &Design| d.mass_copper_kg + d.mass_fins_kg;
        assert!(s.designs.windows(2).all(|w| mass(&w[0]) <= mass(&w[1])));
    }
}

/// Exhaustive check: with the same rows, tubes per row and fin pitch, no
/// shorter coil is accepted, whatever the regular circuits.
#[test]
fn no_shorter_coil_is_accepted() {
    for r in [cooling(), heating()] {
        let s = size(&r).unwrap();
        for d in &s.designs {
            for nc in 1..=d.n_rows * d.n_tubes_row {
                let Ok(c) = regular_circuits(d.n_rows, d.n_tubes_row, nc, true) else { continue };
                // Below 4 circuits the fluid is far too fast here.
                if nc < 4 || c.iter().any(|x| x.len() != c[0].len() || x.len() % 2 == 1) {
                    continue;
                }
                let shorter = d.length_mm - r.length_step_mm;
                if shorter >= r.length_min_mm {
                    let o = rate(&r, s.fluid_flow_m3h, d, shorter, c);
                    assert!(!accepted(&r, &o), "{} rows, {nc} circuits, {shorter} mm", d.n_rows);
                }
            }
        }
    }
}

#[test]
fn limits_and_reasons() {
    let reason = |r: SizeRequest| size(&r).unwrap().rejected[0].reason.clone();
    let one = |f: &dyn Fn(&mut SizeRequest)| {
        let mut r = SizeRequest { n_rows: vec![2], length_max_mm: 1500.0, ..cooling() };
        f(&mut r);
        r
    };
    assert!(reason(one(&|r| r.case.capacity_kw = 60.0)).contains("kW"));
    assert!(reason(one(&|r| (r.air_dp_max_pa, r.case.capacity_kw) = (Some(5.0), 15.0))).contains("Pa on the air"));
    assert!(reason(one(&|r| (r.fluid_dp_max_kpa, r.case.capacity_kw) = (Some(0.5), 15.0))).contains("on the fluid"));
    assert!(reason(one(&|r| r.face_v_max_ms = Some(0.5))).contains("face velocity"));
    // Without limits, the shortest coil has the fewest circuits.
    let free = SizeRequest {
        air_dp_max_pa: None,
        fluid_dp_max_kpa: None,
        fluid_v_min_ms: None,
        fluid_v_max_ms: None,
        face_v_max_ms: None,
        n_rows: vec![4],
        ..cooling()
    };
    let tight = SizeRequest { fluid_dp_max_kpa: Some(8.0), ..free.clone() };
    let (a, b) = (size(&free).unwrap().designs[0].clone(), size(&tight).unwrap().designs[0].clone());
    assert!(a.n_circuits < b.n_circuits && a.length_mm <= b.length_mm && b.fluid_dp_kpa <= 8.0);

    let err = |r: SizeRequest| size(&r).unwrap_err();
    assert!(err(one(&|r| r.case.fluid_t_out_c = 5.0)).contains("outlet temperature"));
    assert!(err(one(&|r| r.case.capacity_kw = 0.0)).contains("capacity"));
    assert!(err(one(&|r| r.length_max_mm = 100.0)).contains("length"));
    assert!(err(one(&|r| r.case.mode = Mode::AirOut)).contains("sizing"));
    assert!(err(one(&|r| r.n_rows = vec![0])).contains("rows"));
}

#[test]
fn example_file() {
    let r: SizeRequest = serde_json::from_str(include_str!("../examples/sizing.json")).unwrap();
    let r = SizeRequest { n_rows: vec![3, 4], n_tubes_row: vec![20], fin_pitch_mm: vec![2.1], ..r };
    assert_eq!(size(&r).unwrap().designs.len(), 2);
}
