//! Whole-coil checks: balances, analytical solution, convergence with the
//! number of segments, operating modes and a random sweep.

use rustycoil::air;
use rustycoil::fluid::{Fluid, FluidKind, GlycolBasis};
use rustycoil::geom::{regular_circuits, Coil, FinType, Geometry};
use rustycoil::rating::{run, Mode, Output, Request};
use std::f64::consts::PI;

fn coil(nr: usize, nt: usize, nc: usize, counterflow: bool) -> Coil {
    Coil {
        n_rows: nr,
        n_tubes_row: nt,
        circuits: regular_circuits(nr, nt, nc, counterflow).unwrap(),
        ..Coil::default()
    }
}

/// Heating of dry air.
fn heating() -> Request {
    Request { air_t_c: 15.0, air_rh_pct: 40.0, fluid_t_in_c: 60.0, ..Request::default() }
}

/// Relative gap between the heat lost by the air (condensate deducted) and
/// the heat received by the fluid.
fn air_gap(o: &Output) -> f64 {
    let sign = if o.duty == "cooling" { 1.0 } else { -1.0 };
    let m_da = o.air_m_kgs / (1.0 + o.air_w_in);
    let q_air = sign * m_da * (o.air_h_in_kjkg - o.air_h_out_kjkg) * 1e3;
    (q_air - o.q_condensate_w) / o.q_w - 1.0
}

#[test]
fn energy_and_mass_balance() {
    for fin in [FinType::Plain, FinType::Wavy, FinType::Slit, FinType::Louver] {
        for base in [Request::default(), heating()] {
            let r = Request { coil: Coil { fin_type: fin, ..Coil::default() }, ..base };
            let o = run(&r).unwrap();
            assert!(o.converged);
            assert!(air_gap(&o).abs() < 2e-5, "{fin:?} {}: {}", o.duty, air_gap(&o));
            // Fluid side, with the mean specific heat.
            let q_f = o.fluid_m_kgs * o.fluid_cp * (o.fluid_t_out_c - o.fluid_t_in_c).abs();
            assert!((q_f / o.q_w - 1.0).abs() < 1e-3);
            // Water: condensate = humidity lost by the air.
            let m_da = o.air_m_kgs / (1.0 + o.air_w_in);
            let dw = m_da * (o.air_w_in - o.air_w_out) * 3600.0;
            assert!((dw - o.condensate_kgh).abs() <= 2e-5 * o.condensate_kgh + 1e-9, "{dw} {}", o.condensate_kgh);
            // Rows, circuits and tubes add up to the total.
            for sum in [
                o.rows.iter().map(|r| r.q_w).sum::<f64>(),
                o.circuits.iter().map(|c| c.q_w).sum(),
                o.tubes.iter().map(|t| t.q_w).sum(),
                o.tubes.iter().flat_map(|t| &t.segments.as_ref().unwrap().q_w).sum(),
            ] {
                assert!((sum / o.q_w - 1.0).abs() < 1e-5);
            }
        }
    }
}

/// One tube per row, one segment, small temperature difference: N identical
/// cross-flow passes in overall counterflow, both streams mixed between the
/// passes. The effectiveness has a closed form.
#[test]
fn matches_the_analytical_counterflow_solution() {
    for nr in [1, 2, 4, 8] {
        let r = Request {
            coil: Coil { fin_type: FinType::Plain, ..coil(nr, 1, 1, true) },
            air_flow_m3h: 250.0,
            air_t_c: 40.0,
            air_rh_pct: 10.0,
            fluid_t_in_c: 40.4,
            fluid_flow_m3h: 0.15,
            n_segments: 1,
            ..Request::default()
        };
        let o = run(&r).unwrap();
        let g = Geometry::new(&r.coil).unwrap();
        let w = &o.rows[0];
        let l = g.length;
        let ha = w.h_air * (g.areas.tube + w.fin_efficiency * g.areas.fin) * l;
        let wall = (g.d_o / g.d_i).ln() / (2.0 * PI * g.coil.tube_k * l);
        let ua = 1.0 / (1.0 / ha + 1.0 / (o.h_fluid * PI * g.d_i * l) + wall);
        let c_a = o.air_m_kgs / (1.0 + o.air_w_in) * air::cp_moist(o.air_w_in);
        let c_f = o.fluid_m_kgs * o.fluid_cp;
        // One pass, effectiveness on the air, then N passes.
        let c = c_a / c_f;
        let e1 = (1.0 - (-c * (1.0 - (-ua / c_a).exp())).exp()) / c;
        let x = ((1.0 - e1 * c) / (1.0 - e1)).powi(nr as i32);
        let e = if nr == 1 { e1 } else { (x - 1.0) / (x - c) };
        let q = e * c_a * 0.4;
        assert!((o.q_w / q - 1.0).abs() < 2e-3, "{nr} rows: {} vs {q}", o.q_w);
    }
}

#[test]
fn converges_with_the_number_of_segments() {
    for base in [Request::default(), heating()] {
        // Low flow: the fluid temperature changes a lot along each tube.
        let q = |n| run(&Request { n_segments: n, fluid_flow_m3h: 1.5, ..base.clone() }).unwrap().q_w;
        let fine = q(80);
        let gaps: Vec<f64> = [1, 4, 10, 30].iter().map(|&n| (q(n) / fine - 1.0).abs()).collect();
        assert!(gaps[2] < 3e-3 && gaps[3] < 1e-3, "{gaps:?}");
        assert!(gaps[0] < 0.03, "{gaps:?}");
    }
}

#[test]
fn counterflow_beats_parallel_flow() {
    for base in [Request::default(), heating()] {
        let q = |cf| run(&Request { coil: coil(4, 20, 10, cf), ..base.clone() }).unwrap().q_w;
        assert!(q(true) > 1.02 * q(false));
    }
}

#[test]
fn circuits_share_the_pressure_drop() {
    // Circuits of 4, 8 and 12 tubes.
    let mut c = coil(4, 6, 3, true);
    let (a, b) = (c.circuits[0].clone(), c.circuits[2].clone());
    c.circuits = vec![a[..4].to_vec(), c.circuits[1].clone(), [&b[..], &a[4..]].concat()];
    let o = run(&Request { coil: c, air_flow_m3h: 1500.0, fluid_flow_m3h: 1.5, ..Request::default() }).unwrap();
    assert!(o.converged);
    for k in &o.circuits {
        assert!((k.dp_kpa / o.fluid_dp_kpa - 1.0).abs() < 1e-4);
    }
    assert!(o.circuits[0].m_kgh > o.circuits[1].m_kgh && o.circuits[1].m_kgh > o.circuits[2].m_kgh);
    assert!((o.circuits.iter().map(|k| k.m_kgh).sum::<f64>() / 3600.0 - o.fluid_m_kgs).abs() < 1e-9);
}

#[test]
fn blank_tubes_exchange_nothing() {
    let mut c = Coil::default();
    let removed = c.circuits.pop().unwrap();
    let full = run(&Request { fluid_flow_m3h: 5.0, ..Request::default() }).unwrap();
    let o = run(&Request { coil: c, fluid_flow_m3h: 4.5, ..Request::default() }).unwrap();
    assert_eq!(o.info.n_blank, removed.len());
    for t in removed {
        let t = &o.tubes[t - 1];
        assert!(t.q_w == 0.0 && t.circuit == 0 && t.t_out_c.is_none());
    }
    assert!((0.85..0.97).contains(&(o.q_w / full.q_w)));
    assert!(o.messages.iter().any(|m| m.contains("blank")));
}

#[test]
fn modes_reach_their_target() {
    for base in [Request::default(), Request { fluid: FluidKind::Mpg, glycol_pct: 35.0, ..Request::default() }] {
        let ok = |r: &Request| run(r).unwrap();
        let a = ok(&Request { mode: Mode::FluidOut, fluid_t_out_c: 12.0, ..base.clone() });
        assert!((a.fluid_t_out_c - 12.0).abs() < 2e-4 && a.converged);
        let b = ok(&Request { mode: Mode::Capacity, capacity_kw: 22.0, ..base.clone() });
        assert!((b.q_w / 22e3 - 1.0).abs() < 1e-5);
        let c = ok(&Request { mode: Mode::AirOut, air_t_out_c: 15.0, ..base.clone() });
        assert!((c.air_t_out_c - 15.0).abs() < 2e-4);
        // The flow found gives the same point when imposed.
        for o in [a, b, c] {
            let d = ok(&Request { fluid_flow_m3h: o.fluid_flow_m3h, ..base.clone() });
            assert!((d.q_w / o.q_w - 1.0).abs() < 1e-5);
        }
    }
    let h = run(&Request { mode: Mode::AirOut, air_t_out_c: 35.0, ..heating() }).unwrap();
    assert!((h.air_t_out_c - 35.0).abs() < 2e-4 && h.duty == "heating");
    let e = run(&Request { mode: Mode::Capacity, capacity_kw: 200.0, ..Request::default() }).unwrap_err();
    assert!(e.contains("not reached"), "{e}");
    assert!(run(&Request { mode: Mode::FluidOut, fluid_t_out_c: 5.0, ..Request::default() }).is_err());
}

#[test]
fn glycol_lowers_the_performance() {
    let o = |fluid, glycol_pct| run(&Request { fluid, glycol_pct, ..Request::default() }).unwrap();
    let (w, e, p) = (o(FluidKind::Water, 0.0), o(FluidKind::Meg, 30.0), o(FluidKind::Mpg, 30.0));
    assert!(w.q_w > e.q_w && e.q_w > p.q_w);
    assert!(w.fluid_dp_kpa < e.fluid_dp_kpa && e.fluid_dp_kpa < p.fluid_dp_kpa);
}

#[test]
fn warnings_are_raised() {
    let has = |r: Request, s: &str| run(&r).unwrap().messages.iter().any(|m| m.contains(s));
    let brine = Request { fluid: FluidKind::Meg, fluid_t_in_c: -8.0, air_t_c: 5.0, air_rh_pct: 85.0, ..Request::default() };
    assert!(has(brine, "Frost"));
    assert!(has(Request { air_flow_m3h: 8000.0, ..Request::default() }, "carry-over"));
    assert!(has(Request { fluid_flow_m3h: 9.0, ..Request::default() }, "erode"));
    assert!(has(Request { fluid_flow_m3h: 0.4, ..Request::default() }, "aminar"));
    assert!(has(Request { air_t_c: -20.0, fluid_t_in_c: 10.0, fluid_flow_m3h: 0.3, ..Request::default() }, "Freezing"));
}

/// Dry air, humid air without condensation, partly wet and fully wet coils.
#[test]
fn dry_and_wet_regimes() {
    for fin in [FinType::Plain, FinType::Wavy, FinType::Slit, FinType::Louver] {
        let at = |rh| {
            let coil = Coil { fin_type: fin, ..Coil::default() };
            let o = run(&Request { coil, air_rh_pct: rh, ..Request::default() }).unwrap();
            assert!(o.converged && air_gap(&o).abs() < 2e-5);
            o
        };
        // Dry air and humid air whose dew point stays below the surface: no
        // condensate, constant humidity ratio, dry friction.
        for rh in [0.0, 25.0] {
            let o = at(rh);
            assert_eq!((o.wet_fraction, o.condensate_kgh, o.q_lat_w, o.shr), (0.0, 0.0, 0.0, 1.0));
            assert!((o.air_w_out - o.air_w_in).abs() < 1e-12 && o.air_t_dew_in_c < o.t_surf_min_c);
            assert_eq!(o.air_dp_pa, o.air_dp_dry_pa);
        }
        // Dry at the air inlet, wet at the air outlet.
        let part = at(42.0);
        assert!((0.05..0.95).contains(&part.wet_fraction), "{fin:?}: {}", part.wet_fraction);
        assert!(part.rows[0].wet_fraction < part.rows[3].wet_fraction);
        assert!(part.t_surf_min_c < part.air_t_dew_in_c && part.air_t_dew_in_c < part.t_surf_max_c);
        // Fully wet.
        let wet = at(80.0);
        assert_eq!(wet.wet_fraction, 1.0);
        assert!(wet.t_surf_max_c < wet.air_t_dew_in_c && wet.rows.iter().all(|r| r.q_lat_w > 0.0));
        // Condensation adds heat and air pressure drop.
        let dry = at(25.0);
        assert!(dry.q_w < part.q_w && part.q_w < wet.q_w);
        for (a, b) in [(&dry, &part), (&part, &wet)] {
            let ratio = |o: &Output| o.air_dp_pa / o.air_dp_dry_pa;
            assert!(ratio(a) < ratio(b) && ratio(b) < 3.0, "{fin:?}: {} {}", ratio(a), ratio(b));
        }
        // Saturated air stays physical, and heating never condenses.
        assert!(at(100.0).air_rh_out_pct < 100.1);
        let hot = run(&Request { air_rh_pct: 95.0, ..heating() }).unwrap();
        assert!(hot.condensate_kgh == 0.0 && hot.q_lat_w == 0.0 && hot.air_dp_pa == hot.air_dp_dry_pa);
    }
}

/// Fluid pressure drop against a hand calculation: isothermal, turbulent and
/// laminar.
#[test]
fn fluid_pressure_drop_by_hand() {
    for (kind, pct, t, flow) in
        [(FluidKind::Water, 0.0, 10.0, 5.0), (FluidKind::Meg, 30.0, 0.0, 6.0), (FluidKind::Mpg, 40.0, -5.0, 2.0)]
    {
        let r = Request {
            fluid: kind,
            glycol_pct: pct,
            fluid_t_in_c: t,
            air_t_c: t + 0.01,
            air_rh_pct: 10.0,
            fluid_flow_m3h: flow,
            ..Request::default()
        };
        let o = run(&r).unwrap();
        let p = Fluid::new(kind, pct, GlycolBasis::Mass).unwrap().props(t);
        let d = (12.7 - 2.0 * 0.41) * 1e-3;
        let v = flow / 3600.0 / 10.0 / (PI / 4.0 * d * d);
        let re = p.rho * v * d / p.mu;
        // Colebrook, or Poiseuille.
        let f = if re < 2300.0 {
            64.0 / re
        } else {
            (0..50).fold(0.02f64, |f, _| (-2.0 * (1.5e-6 / d / 3.7 + 2.51 / (re * f.sqrt())).log10()).powi(-2))
        };
        // 8 tubes of 1 m per circuit.
        let dp = f * 8.0 / d * 0.5 * p.rho * v * v / 1e3;
        assert!((o.fluid_dp_tubes_kpa / dp - 1.0).abs() < 0.03, "Re {re}: {} / {dp}", o.fluid_dp_tubes_kpa);
        assert!((o.fluid_v_ms / v - 1.0).abs() < 1e-3 && o.fluid_dp_bends_kpa > 0.0 && o.fluid_dp_headers_kpa > 0.0);
    }
}

/// Pseudo-random operating points and coils: converged, balanced and within
/// the limits set by the inlet states.
#[test]
fn random_sweep() {
    let mut seed = 12345u64;
    let mut rnd = |lo: f64, hi: f64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        lo + (hi - lo) * ((seed >> 33) as f64 / (1u64 << 31) as f64)
    };
    let fins = [FinType::Plain, FinType::Wavy, FinType::Slit, FinType::Louver];
    let tubes = [(9.52, 25.4, 22.0), (12.7, 31.75, 27.5), (15.88, 38.1, 33.0), (7.0, 21.0, 12.7)];
    let mut wet = 0;
    for k in 0..300 {
        let (nr, nt) = (rnd(1.0, 8.99) as usize, rnd(2.0, 24.0) as usize);
        let nc = (rnd(1.0, nt as f64 + 0.99) as usize).max(nr * nt / 24).clamp(1, nt);
        let (od, pt, pl) = tubes[rnd(0.0, 3.99) as usize];
        let c = Coil {
            tube_od_mm: od,
            pt_mm: pt,
            pl_mm: pl,
            length_mm: rnd(300.0, 2500.0),
            fin_type: fins[k % 4],
            fin_pitch_mm: rnd(1.6, 4.0),
            ..coil(nr, nt, nc, rnd(0.0, 1.0) > 0.3)
        };
        let g = Geometry::new(&c).unwrap();
        let fluid = [FluidKind::Water, FluidKind::Meg, FluidKind::Mpg][rnd(0.0, 2.99) as usize];
        let v = rnd(0.1, 2.5);
        let cooling = rnd(0.0, 1.0) > 0.4;
        let glycol_pct = rnd(10.0, 50.0);
        let t_freeze = Fluid::new(fluid, glycol_pct, GlycolBasis::Mass).unwrap().t_freeze;
        let r = Request {
            mode: Mode::Flow,
            air_flow_m3h: g.face_area() * rnd(0.8, 4.0) * 3600.0,
            air_t_c: if cooling { rnd(15.0, 45.0) } else { rnd(-15.0, 25.0) },
            air_rh_pct: rnd(5.0, 100.0),
            air_p_hpa: rnd(800.0, 1030.0),
            fluid,
            glycol_pct,
            fluid_t_in_c: if cooling { rnd((t_freeze + 1.0).max(-10.0), 14.0) } else { rnd(35.0, 90.0) },
            fluid_flow_m3h: v * PI / 4.0 * g.d_i * g.d_i * nc as f64 * 3600.0,
            n_segments: rnd(1.0, 12.0) as usize,
            coil: c,
            ..Request::default()
        };
        let o = run(&r).unwrap_or_else(|e| panic!("case {k}: {e}"));
        let ctx = || format!("case {k}: {} it, {}", o.iterations, serde_json::to_string(&r).unwrap());
        assert!(o.converged, "{}", ctx());
        assert!(o.q_w > 0.0 && o.q_sens_w > 0.0 && o.q_lat_w > -1e-6 * o.q_w, "{}", ctx());
        assert!(air_gap(&o).abs() < 1e-4, "gap {} {}", air_gap(&o), ctx());
        let (lo, hi) = (r.air_t_c.min(r.fluid_t_in_c), r.air_t_c.max(r.fluid_t_in_c));
        for t in &o.tubes {
            for x in [Some(t.t_air_out_c), t.t_out_c, t.t_surf_c].into_iter().flatten() {
                assert!(x >= lo - 1e-6 && x <= hi + 1e-6, "tube {}: {x} {}", t.tube, ctx());
            }
        }
        assert!(o.air_rh_out_pct < 100.5 && o.air_dp_pa > 0.0 && o.fluid_dp_kpa > 0.0, "{}", ctx());
        wet += (o.condensate_kgh > 0.0) as u32;
    }
    assert!(wet > 80, "{wet} wet cases");
}
