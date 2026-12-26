//! Sizing: the lightest coils that reach a capacity within limits of
//! pressure drop and velocity.
//!
//! Tubes, fins and pitches are those of the given coil. The rows, the tubes
//! per row, the fin pitch, the regular circuits and the finned length are
//! searched. For given rows, tubes per row, fin pitch and circuits, a longer
//! coil gives more capacity and a lower air pressure drop: the shortest
//! length that satisfies both is found by bisection, and the fluid pressure
//! drop, which rises with the length, is checked there. The circuits that
//! give the shortest coil are kept; between equals, the fewest circuits.

use crate::geom::{regular_circuits, Coil, Geometry, MAX_ROWS, MAX_TUBES_ROW};
use crate::rating::{check_fluid_out, output, Conditions, Mode, Output, Request, MAX_CELLS};
use crate::solver::{Solution, Tolerance, COARSE, FINE};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Request of the JSON interface. A limit left out (`null`) does not apply.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SizeRequest {
    /// Coil (tubes, fins, pitches) and operating point. The capacity to
    /// reach is `capacity_kw`. Mode `flow`: the fluid flow is imposed; mode
    /// `fluid_out`: it is the flow that gives this capacity between the inlet
    /// and outlet temperatures.
    pub case: Request,
    pub air_dp_max_pa: Option<f64>,
    pub fluid_dp_max_kpa: Option<f64>,
    pub fluid_v_min_ms: Option<f64>,
    pub fluid_v_max_ms: Option<f64>,
    pub face_v_max_ms: Option<f64>,
    /// Values to try. Empty: the value of the coil.
    pub n_rows: Vec<usize>,
    pub n_tubes_row: Vec<usize>,
    pub fin_pitch_mm: Vec<f64>,
    pub length_min_mm: f64,
    pub length_max_mm: f64,
    pub length_step_mm: f64,
    /// The fluid enters at the air outlet.
    pub counterflow: bool,
    /// Only circuits of the same number of tubes.
    pub equal_circuits: bool,
    /// Only circuits with both ends on the same side of the coil.
    pub same_side: bool,
}

impl Default for SizeRequest {
    fn default() -> Self {
        SizeRequest {
            case: Request { mode: Mode::FluidOut, ..Request::default() },
            air_dp_max_pa: Some(120.0),
            fluid_dp_max_kpa: Some(30.0),
            fluid_v_min_ms: Some(0.5),
            fluid_v_max_ms: Some(2.0),
            face_v_max_ms: Some(2.5),
            n_rows: (1..=8).collect(),
            n_tubes_row: Vec::new(),
            fin_pitch_mm: Vec::new(),
            length_min_mm: 500.0,
            length_max_mm: 3000.0,
            length_step_mm: 50.0,
            counterflow: true,
            equal_circuits: true,
            same_side: true,
        }
    }
}

/// A coil that satisfies the request.
#[derive(Clone, Debug, Serialize)]
pub struct Design {
    pub n_rows: usize,
    pub n_tubes_row: usize,
    pub fin_pitch_mm: f64,
    pub n_circuits: usize,
    pub tubes_circuit: usize,
    pub length_mm: f64,
    pub height_mm: f64,
    pub depth_mm: f64,
    pub face_area_m2: f64,
    pub area_air_m2: f64,
    pub mass_copper_kg: f64,
    pub mass_fins_kg: f64,
    pub q_w: f64,
    pub shr: f64,
    pub air_t_out_c: f64,
    pub fluid_t_out_c: f64,
    pub air_dp_pa: f64,
    pub fluid_dp_kpa: f64,
    pub fluid_v_ms: f64,
    pub face_velocity_ms: f64,
    pub circuits: Vec<Vec<usize>>,
}

/// Rows, tubes per row and fin pitch without solution, and why.
#[derive(Clone, Debug, Serialize)]
pub struct Rejected {
    pub n_rows: usize,
    pub n_tubes_row: usize,
    pub fin_pitch_mm: f64,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SizeOutput {
    /// Fluid flow of all the designs.
    pub fluid_flow_m3h: f64,
    /// From the lightest to the heaviest.
    pub designs: Vec<Design>,
    pub rejected: Vec<Rejected>,
}

/// Largest number of combinations in one request.
pub const MAX_COMBINATIONS: usize = 2000;
const MAX_LENGTHS: usize = 10_000;

/// Sizes a coil.
pub fn size(r: &SizeRequest) -> Result<SizeOutput, String> {
    let or = |v: &[usize], base: usize| if v.is_empty() { vec![base] } else { v.to_vec() };
    let rows = or(&r.n_rows, r.case.coil.n_rows);
    let tubes = or(&r.n_tubes_row, r.case.coil.n_tubes_row);
    let pitches = if r.fin_pitch_mm.is_empty() { vec![r.case.coil.fin_pitch_mm] } else { r.fin_pitch_mm.clone() };
    let n = rows.len() * tubes.len() * pitches.len();
    if n > MAX_COMBINATIONS {
        return Err(format!("{n} combinations to try: the limit is {MAX_COMBINATIONS}"));
    }
    for (v, max, name) in [(&rows, MAX_ROWS, "rows"), (&tubes, MAX_TUBES_ROW, "tubes per row")] {
        if v.iter().any(|&x| x == 0 || x > max) {
            return Err(format!("number of {name} between 1 and {max}"));
        }
    }
    let search = Search::new(r)?;
    let mut out = SizeOutput { fluid_flow_m3h: search.case.fluid_flow_m3h, designs: Vec::new(), rejected: Vec::new() };
    for &n_rows in &rows {
        for &n_tubes_row in &tubes {
            for &fin_pitch_mm in &pitches {
                match search.best(n_rows, n_tubes_row, fin_pitch_mm) {
                    Ok(d) => out.designs.push(d),
                    Err(reason) => out.rejected.push(Rejected { n_rows, n_tubes_row, fin_pitch_mm, reason }),
                }
            }
        }
    }
    let mass = |d: &Design| d.mass_copper_kg + d.mass_fins_kg;
    out.designs.sort_by(|a, b| mass(a).total_cmp(&mass(b)));
    Ok(out)
}

struct Search<'a> {
    r: &'a SizeRequest,
    /// Case with the fluid flow imposed.
    case: Request,
    conditions: Conditions,
    /// Fluid flow (kg/s) and its volume flow (m³/s) at the inlet.
    m: f64,
    target: f64,
    n_lengths: usize,
}

impl<'a> Search<'a> {
    fn new(r: &'a SizeRequest) -> Result<Self, String> {
        let mut case = Request { detail: false, ..r.case.clone() };
        // Only the point is checked here, not the size of the given coil.
        (case.coil.n_rows, case.coil.n_tubes_row) = (1, 1);
        let conditions = Conditions::new(&case)?;
        let target = case.capacity_kw * 1e3;
        if !(target.is_finite() && target > 0.0) {
            return Err("capacity must be > 0".into());
        }
        for (v, name) in [
            (r.air_dp_max_pa, "air pressure drop limit"),
            (r.fluid_dp_max_kpa, "fluid pressure drop limit"),
            (r.fluid_v_min_ms, "minimum fluid velocity"),
            (r.fluid_v_max_ms, "maximum fluid velocity"),
            (r.face_v_max_ms, "face velocity limit"),
        ] {
            if v.is_some_and(|v| !(v.is_finite() && v > 0.0)) {
                return Err(format!("{name} must be > 0"));
            }
        }
        let (lo, hi, step) = (r.length_min_mm, r.length_max_mm, r.length_step_mm);
        if !([lo, hi, step].iter().all(|v| v.is_finite() && *v > 0.0) && hi >= lo) {
            return Err("finned length: minimum, maximum and step must be > 0, and the maximum not below the minimum".into());
        }
        let n_lengths = ((hi - lo) / step + 1e-9) as usize + 1;
        if n_lengths > MAX_LENGTHS {
            return Err("finned length: the step is too small".into());
        }

        let (t_in, t_air) = (conditions.tf_in, case.air_t_c);
        if (t_in - t_air).abs() < 0.05 {
            return Err("the fluid enters at the air temperature: no heat to exchange".into());
        }
        let rho = conditions.fluid.props(t_in).rho;
        match case.mode {
            Mode::Flow => {
                if !(case.fluid_flow_m3h.is_finite() && case.fluid_flow_m3h > 0.0) {
                    return Err("fluid flow must be > 0".into());
                }
            }
            Mode::FluidOut => {
                let t_out = case.fluid_t_out_c;
                check_fluid_out(t_out, t_in, t_air)?;
                // Mean specific heat (Simpson), then rounded up to 0.1 l/h.
                let cp = |t: f64| conditions.fluid.props(t).cp;
                let mean = (cp(t_in) + 4.0 * cp(0.5 * (t_in + t_out)) + cp(t_out)) / 6.0;
                let v = target / (mean * (t_out - t_in).abs()) / rho * 3600.0;
                case.fluid_flow_m3h = (v * 1e4).ceil() / 1e4;
                case.mode = Mode::Flow;
            }
            _ => return Err("sizing works with an imposed fluid flow or fluid outlet temperature".into()),
        }
        let m = case.fluid_flow_m3h / 3600.0 * rho;
        Ok(Search { r, case, conditions, m, target, n_lengths })
    }

    fn length(&self, k: usize) -> f64 {
        self.r.length_min_mm + k as f64 * self.r.length_step_mm
    }

    /// Regular circuits to try, from the fewest.
    fn circuits(&self, nr: usize, nt: usize) -> Vec<Vec<Vec<usize>>> {
        let numbers = (1..=nt).chain((2..=nr).map(|k| k * nt));
        numbers
            .filter_map(|nc| regular_circuits(nr, nt, nc, self.r.counterflow).ok())
            .filter(|c| !self.r.equal_circuits || c.iter().all(|x| x.len() == c[0].len()))
            .filter(|c| !self.r.same_side || c.iter().all(|x| x.len() % 2 == 0))
            .collect()
    }

    /// Lightest coil of these rows, tubes per row and fin pitch, or the
    /// reason why there is none.
    fn best(&self, nr: usize, nt: usize, fin_pitch_mm: f64) -> Result<Design, String> {
        let r = self.r;
        let cells = nr * nt * self.case.n_segments;
        if cells > MAX_CELLS {
            return Err(format!("{cells} segments in the coil: the limit is {MAX_CELLS}"));
        }
        // What stopped the numbers of circuits tried so far.
        let mut too_slow = false;
        let (mut too_fast, mut q_max, mut air, mut fluid) = (false, None::<f64>, None::<f64>, None::<f64>);
        let mut face = None;
        // Best design so far and rank of its length.
        let mut best: Option<(usize, Design)> = None;
        for circuits in self.circuits(nr, nt) {
            let nc = circuits.len();
            let coil = Coil { n_rows: nr, n_tubes_row: nt, fin_pitch_mm, circuits, ..self.case.coil.clone() };
            let solve = |k: usize, tol: Tolerance, start: Option<&Solution>| -> Result<(Coil, Output, Solution), String> {
                let coil = Coil { length_mm: self.length(k), ..coil.clone() };
                let geo = Geometry::new(&coil).map_err(|e| e.join("; "))?;
                let p = self.conditions.problem(&geo);
                let s = p.solve(self.m, tol, start);
                let o = output(&self.case, &p, &s);
                Ok((coil, o, s))
            };
            // A coarse solution is enough to decide away from the limits.
            let near = |v: f64, limit: Option<f64>| limit.is_some_and(|x| (v / x - 1.0).abs() < 0.01);
            let at = |k: usize, start: Option<&Solution>| -> Result<(Coil, Output, Solution), String> {
                let x = solve(k, COARSE, start)?;
                if near(x.1.q_w.abs(), Some(self.target)) || near(x.1.air_dp_pa, r.air_dp_max_pa) {
                    return solve(k, FINE, Some(&x.2));
                }
                Ok(x)
            };
            // Velocity at the inlet, a little different from the mean one.
            let d_i = (coil.tube_od_mm - 2.0 * coil.tube_wall_mm) * 1e-3;
            let v = self.case.fluid_flow_m3h / 3600.0 / (nc as f64 * PI / 4.0 * d_i * d_i);
            if r.fluid_v_max_ms.is_some_and(|max| v > 1.05 * max) || v > 20.0 {
                too_fast = true;
                continue;
            }
            if r.fluid_v_min_ms.is_some_and(|min| v < 0.95 * min) {
                too_slow = true;
                break;
            }

            let long_enough = |o: &Output| {
                o.q_w.abs() >= self.target
                    && r.air_dp_max_pa.is_none_or(|max| o.air_dp_pa <= max)
                    && r.face_v_max_ms.is_none_or(|max| o.face_velocity_ms <= max)
            };
            // Only a coil shorter than the best one is of interest.
            let mut hi = match best {
                Some((0, _)) => break,
                Some((k, _)) => k - 1,
                None => self.n_lengths - 1,
            };
            let mut found = at(hi, None)?;
            if !long_enough(&found.1) {
                if best.is_some() {
                    continue;
                }
                let o = &found.1;
                if r.face_v_max_ms.is_some_and(|max| o.face_velocity_ms > max) {
                    face = Some(o.face_velocity_ms);
                    break;
                }
                if o.q_w.abs() < self.target {
                    q_max = Some(q_max.unwrap_or(0.0).max(o.q_w.abs()));
                } else {
                    air = Some(air.unwrap_or(f64::INFINITY).min(o.air_dp_pa));
                }
                continue;
            }
            let mut lo = 0;
            while lo < hi {
                let mid = (lo + hi) / 2;
                let x = at(mid, Some(&found.2))?;
                if long_enough(&x.1) {
                    (found, hi) = (x, mid);
                } else {
                    lo = mid + 1;
                }
            }
            let (coil, o, _) = solve(hi, FINE, Some(&found.2))?;
            if r.fluid_v_max_ms.is_some_and(|max| o.fluid_v_max_ms > max) {
                too_fast = true;
                continue;
            }
            if r.fluid_v_min_ms.is_some_and(|min| o.fluid_v_ms < min) {
                too_slow = true;
                break;
            }
            if r.fluid_dp_max_kpa.is_some_and(|max| o.fluid_dp_kpa > max) {
                fluid = Some(fluid.unwrap_or(f64::INFINITY).min(o.fluid_dp_kpa));
                continue;
            }
            let design = Design {
                n_rows: nr,
                n_tubes_row: nt,
                fin_pitch_mm,
                n_circuits: nc,
                tubes_circuit: o.info.max_tubes_circuit,
                length_mm: coil.length_mm,
                height_mm: o.info.height_mm,
                depth_mm: o.info.depth_mm,
                face_area_m2: o.info.face_area_m2,
                area_air_m2: o.info.area_air_m2,
                mass_copper_kg: o.info.mass_copper_kg,
                mass_fins_kg: o.info.mass_fins_kg,
                q_w: o.q_w,
                shr: o.shr,
                air_t_out_c: o.air_t_out_c,
                fluid_t_out_c: o.fluid_t_out_c,
                air_dp_pa: o.air_dp_pa,
                fluid_dp_kpa: o.fluid_dp_kpa,
                fluid_v_ms: o.fluid_v_ms,
                face_velocity_ms: o.face_velocity_ms,
                circuits: coil.circuits,
            };
            best = Some((hi, design));
        }
        if let Some((_, d)) = best {
            return Ok(d);
        }
        let l = self.length(self.n_lengths - 1);
        if let Some(v) = face {
            return Err(format!("face velocity {v:.2} m/s with {l:.0} mm"));
        }
        let mut why = Vec::new();
        if let Some(q) = q_max {
            why.push(format!("at most {:.2} kW with {l:.0} mm", q / 1e3));
        }
        if let Some(dp) = air {
            why.push(format!("at least {dp:.0} Pa on the air with {l:.0} mm"));
        }
        if let Some(dp) = fluid {
            why.push(format!("at least {dp:.1} kPa on the fluid"));
        }
        if too_fast {
            why.push(format!("fluid too fast{}", if why.is_empty() { "" } else { " with fewer circuits" }));
        }
        if too_slow {
            why.push(format!("fluid too slow{}", if why.is_empty() { "" } else { " with more circuits" }));
        }
        if why.is_empty() {
            why.push("no regular circuits of this kind".into());
        }
        Err(why.join("; "))
    }
}
