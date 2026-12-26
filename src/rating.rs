//! Operating point: request, search of the fluid flow, outputs.

use crate::air::{self, Air};
use crate::fins;
use crate::fluid::{Fluid, FluidKind, GlycolBasis};
use crate::geom::{Coil, Geometry, Info};
use crate::solver::{AirInlet, Factors, Problem, Solution, Tolerance, COARSE, FINE};
use crate::tube::{RE_LAM, RE_TURB};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// What sets the fluid flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Fluid flow imposed.
    #[default]
    Flow,
    /// Fluid outlet temperature imposed.
    FluidOut,
    /// Capacity imposed.
    Capacity,
    /// Air outlet temperature imposed.
    AirOut,
}

/// Meaning of the air volume flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AirFlowBasis {
    /// At the inlet conditions.
    #[default]
    Inlet,
    /// Standard air, 1.2 kg/m³.
    Standard,
}

/// Request of the JSON interface.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Request {
    pub coil: Coil,
    pub mode: Mode,
    pub air_flow_m3h: f64,
    pub air_flow_basis: AirFlowBasis,
    pub air_t_c: f64,
    pub air_rh_pct: f64,
    pub air_p_hpa: f64,
    pub fluid: FluidKind,
    pub glycol_pct: f64,
    pub glycol_basis: GlycolBasis,
    pub fluid_t_in_c: f64,
    /// Volume flow at the inlet temperature (mode `flow`).
    pub fluid_flow_m3h: f64,
    /// Targets of the other modes.
    pub fluid_t_out_c: f64,
    pub capacity_kw: f64,
    pub air_t_out_c: f64,
    /// Segments per tube.
    pub n_segments: usize,
    /// Fouling resistance, on the inside area (m² K/kW).
    pub fouling_m2kkw: f64,
    /// Multipliers of the correlations.
    pub h_air_factor: f64,
    pub dp_air_factor: f64,
    pub h_fluid_factor: f64,
    pub dp_fluid_factor: f64,
    /// Returns the state of every segment.
    pub detail: bool,
}

impl Default for Request {
    fn default() -> Self {
        Request {
            coil: Coil::default(),
            mode: Mode::Flow,
            air_flow_m3h: 5000.0,
            air_flow_basis: AirFlowBasis::Inlet,
            air_t_c: 27.0,
            air_rh_pct: 47.0,
            air_p_hpa: 1013.25,
            fluid: FluidKind::Water,
            glycol_pct: 30.0,
            glycol_basis: GlycolBasis::Mass,
            fluid_t_in_c: 7.0,
            fluid_flow_m3h: 5.0,
            fluid_t_out_c: 12.0,
            capacity_kw: 25.0,
            air_t_out_c: 14.0,
            n_segments: 10,
            fouling_m2kkw: 0.0,
            h_air_factor: 1.0,
            dp_air_factor: 1.0,
            h_fluid_factor: 1.0,
            dp_fluid_factor: 1.0,
            detail: true,
        }
    }
}

/// Largest number of segments per tube and of segments in the coil.
pub const MAX_SEGMENTS: usize = 100;
pub const MAX_CELLS: usize = 40_000;

/// Fluid velocities between which the flow is searched (m/s).
const V_MIN: f64 = 0.005;
const V_MAX: f64 = 4.0;

#[derive(Clone, Debug, Serialize)]
pub struct Output {
    pub converged: bool,
    pub iterations: usize,
    /// "cooling" or "heating" (of the air).
    pub duty: &'static str,
    /// Heat exchanged with the fluid (W), sensible and latent parts; all
    /// positive in cooling and in heating.
    pub q_w: f64,
    pub q_sens_w: f64,
    pub q_lat_w: f64,
    pub shr: f64,

    pub fluid: String,
    pub fluid_t_freeze_c: f64,
    pub fluid_t_in_c: f64,
    pub fluid_t_out_c: f64,
    pub fluid_m_kgs: f64,
    pub fluid_flow_m3h: f64,
    /// Velocities and Reynolds numbers over the circuits and segments.
    pub fluid_v_ms: f64,
    pub fluid_v_max_ms: f64,
    pub fluid_re_min: f64,
    pub fluid_re_max: f64,
    pub fluid_dp_kpa: f64,
    /// Means over the circuits.
    pub fluid_dp_tubes_kpa: f64,
    pub fluid_dp_bends_kpa: f64,
    pub fluid_dp_headers_kpa: f64,
    /// Properties at the mean fluid temperature.
    pub fluid_rho: f64,
    pub fluid_cp: f64,
    pub fluid_k: f64,
    pub fluid_mu: f64,
    /// Mean inside coefficient (W/(m² K)).
    pub h_fluid: f64,

    pub air_m_kgs: f64,
    pub air_w_in: f64,
    pub air_w_out: f64,
    pub air_t_dew_in_c: f64,
    pub air_t_wet_in_c: f64,
    pub air_t_out_c: f64,
    pub air_rh_out_pct: f64,
    pub air_t_wet_out_c: f64,
    pub air_h_in_kjkg: f64,
    pub air_h_out_kjkg: f64,
    pub condensate_kgh: f64,
    /// Enthalpy carried away by the condensate (W, 0 °C liquid reference):
    /// in cooling, air enthalpy drop = `q_w` + `q_condensate_w`.
    pub q_condensate_w: f64,
    pub wet_fraction: f64,
    pub face_velocity_ms: f64,
    /// Air pressure drop, with the wet friction factor on the wet surface.
    pub air_dp_pa: f64,
    /// The same with a fully dry coil, for reference.
    pub air_dp_dry_pa: f64,
    /// Mean dry coefficient (W/(m² K)) and dry fin efficiency.
    pub h_air: f64,
    pub fin_efficiency: f64,
    /// Coldest and hottest surfaces of the collars.
    pub t_surf_min_c: f64,
    pub t_surf_max_c: f64,

    pub info: Info,
    pub rows: Vec<Row>,
    pub circuits: Vec<Circuit>,
    pub tubes: Vec<Tube>,
    pub messages: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub row: usize,
    pub t_in_c: f64,
    pub t_out_c: f64,
    pub rh_in_pct: f64,
    pub rh_out_pct: f64,
    pub q_w: f64,
    pub q_sens_w: f64,
    pub q_lat_w: f64,
    pub wet_fraction: f64,
    pub re: f64,
    pub h_air: f64,
    pub fin_efficiency: f64,
    pub dp_pa: f64,
    /// Pressure drop of the row if it were dry.
    pub dp_dry_pa: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Circuit {
    pub circuit: usize,
    pub n_tubes: usize,
    pub inlet_tube: usize,
    pub outlet_tube: usize,
    pub m_kgh: f64,
    /// Flow / mean flow.
    pub flow_ratio: f64,
    pub v_ms: f64,
    pub t_out_c: f64,
    pub q_w: f64,
    pub dp_kpa: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Tube {
    pub tube: usize,
    /// 0 for a blank tube.
    pub circuit: usize,
    /// Rank in the circuit, from 1.
    pub pos: usize,
    pub row: usize,
    pub t_in_c: Option<f64>,
    pub t_out_c: Option<f64>,
    pub re: Option<f64>,
    pub h_fluid: Option<f64>,
    pub q_w: f64,
    pub q_sens_w: f64,
    pub q_lat_w: f64,
    pub t_air_in_c: f64,
    pub t_air_out_c: f64,
    pub rh_air_out_pct: f64,
    pub t_surf_c: Option<f64>,
    pub wet_fraction: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segments: Option<Segments>,
}

/// Segments of a tube, by position from the header side (whatever the flow
/// direction).
#[derive(Clone, Debug, Serialize)]
pub struct Segments {
    /// The fluid enters at the header side.
    pub forward: bool,
    /// Mean fluid temperature.
    pub t_fluid_c: Vec<f64>,
    pub q_w: Vec<f64>,
    pub t_surf_c: Vec<f64>,
    pub t_air_in_c: Vec<f64>,
    pub t_air_out_c: Vec<f64>,
    pub rh_air_out_pct: Vec<f64>,
    pub wet: Vec<u8>,
}

fn round(x: f64, d: i32) -> f64 {
    let k = 10f64.powi(d);
    (x * k).round() / k
}

fn check(r: &Request) -> Result<(), String> {
    let range = |v: f64, lo: f64, hi: f64, name: &str, unit: &str| {
        if v.is_finite() && (lo..=hi).contains(&v) {
            Ok(())
        } else {
            Err(format!("{name} must be between {lo} and {hi} {unit}"))
        }
    };
    if !(r.air_flow_m3h.is_finite() && r.air_flow_m3h > 0.0) {
        return Err("air flow must be > 0".into());
    }
    range(r.air_t_c, -40.0, 80.0, "air temperature", "°C")?;
    range(r.air_rh_pct, 0.0, 100.0, "relative humidity", "%")?;
    range(r.air_p_hpa, 500.0, 1200.0, "atmospheric pressure", "hPa")?;
    range(r.n_segments as f64, 1.0, MAX_SEGMENTS as f64, "number of segments", "per tube")?;
    let cells = r.n_segments * r.coil.n_rows * r.coil.n_tubes_row;
    if cells > MAX_CELLS {
        return Err(format!("{cells} segments in the coil: the limit is {MAX_CELLS}, lower the segments per tube"));
    }
    range(r.fouling_m2kkw, 0.0, 10.0, "fouling resistance", "m²·K/kW")?;
    for (v, name) in [
        (r.h_air_factor, "air heat transfer factor"),
        (r.dp_air_factor, "air pressure drop factor"),
        (r.h_fluid_factor, "fluid heat transfer factor"),
        (r.dp_fluid_factor, "fluid pressure drop factor"),
    ] {
        range(v, 0.05, 20.0, name, "")?;
    }
    Ok(())
}

/// Air state after the last row: temperature and humidity ratio.
fn air_out(p: &Problem, s: &Solution, row: usize) -> (f64, f64) {
    let g = p.geo;
    let (mut h, mut w) = (0.0, 0.0);
    for i in 0..g.nt {
        let (a, b) = g.strip(row, i);
        let share = (b - a) / (g.nt * p.n_seg) as f64;
        for z in 0..p.n_seg {
            let c = &s.cells[(row * g.nt + i) * p.n_seg + z];
            h += share * air::enthalpy(c.ta, c.w);
            w += share * c.w;
        }
    }
    (air::t_of_h(h, w), w)
}

/// Mixed fluid outlet temperature.
fn fluid_out(s: &Solution) -> f64 {
    let m: f64 = s.m_circ.iter().sum();
    s.m_circ.iter().zip(&s.tf_out).map(|(m, t)| m * t).sum::<f64>() / m
}

/// Searches the flow for which `value(solution)` equals `target`, from the
/// highest flow down. `value` is within `tol` of the target at the end.
fn search(
    p: &Problem,
    m_of_v: f64,
    target: f64,
    tol: f64,
    value: impl Fn(&Solution) -> f64,
    fail: impl Fn(f64, f64) -> String,
) -> Result<Solution, String> {
    let run = |m: f64, t: Tolerance, start: Option<&Solution>| {
        let s = p.solve(m, t, start);
        let f = value(&s) - target;
        (s, f)
    };
    let (m_min, m_max) = (V_MIN * m_of_v, V_MAX * m_of_v);
    const STEPS: i32 = 26;
    let ratio = (m_min / m_max).powf(1.0 / STEPS as f64);
    let (mut hi, (mut sol, mut f_hi)) = (m_max, run(m_max, COARSE, None));
    let v_max = f_hi + target;
    let mut lo = hi;
    let mut found = false;
    for k in 1..=STEPS {
        lo = m_max * ratio.powi(k);
        let (s, f) = run(lo, COARSE, Some(&sol));
        sol = s;
        if (f > 0.0) != (f_hi > 0.0) {
            found = true;
            break;
        }
        hi = lo;
        f_hi = f;
    }
    if !found {
        return Err(fail(v_max, f_hi + target));
    }
    // Bracket at the final accuracy, widened if the coarse one was biased.
    let (mut f_lo, mut widen) = (0.0, 0);
    loop {
        let (s, f) = run(lo, FINE, Some(&sol));
        (sol, f_lo) = (s, if f == 0.0 { f_lo } else { f });
        let (s, f) = run(hi, FINE, Some(&sol));
        (sol, f_hi) = (s, f);
        if (f_lo > 0.0) != (f_hi > 0.0) || widen == 4 {
            break;
        }
        widen += 1;
        lo *= 0.97;
        hi *= 1.03;
    }
    // Illinois method.
    for _ in 0..60 {
        let mut m = (lo * f_hi - hi * f_lo) / (f_hi - f_lo);
        if !(m > lo && m < hi) {
            m = 0.5 * (lo + hi);
        }
        let (s, f) = run(m, FINE, Some(&sol));
        sol = s;
        if f.abs() <= tol || (hi - lo) < 1e-9 * hi {
            return Ok(sol);
        }
        if (f > 0.0) == (f_hi > 0.0) {
            hi = m;
            f_hi = f;
            f_lo *= 0.5;
        } else {
            lo = m;
            f_lo = f;
            f_hi *= 0.5;
        }
    }
    Err("the search of the fluid flow did not converge".into())
}

/// Operating conditions of a request, whatever the coil and the fluid flow.
pub(crate) struct Conditions {
    pub fluid: Fluid,
    pub inlet: AirInlet,
    pub tf_in: f64,
    n_seg: usize,
    factors: Factors,
}

impl Conditions {
    pub fn new(r: &Request) -> Result<Self, String> {
        check(r)?;
        let fluid = Fluid::new(r.fluid, r.glycol_pct, r.glycol_basis)?;
        let tf_in = r.fluid_t_in_c;
        if !(tf_in > fluid.t_freeze && tf_in <= fluid.t_max) {
            return Err(format!(
                "fluid inlet temperature must be between the freezing point ({:.1} °C) and {:.0} °C for {}",
                fluid.t_freeze,
                fluid.t_max,
                fluid.label()
            ));
        }
        let air = Air::new(r.air_p_hpa * 100.0);
        let w = air.w_of_rh(r.air_t_c, r.air_rh_pct / 100.0);
        let m_da = r.air_flow_m3h / 3600.0
            * match r.air_flow_basis {
                AirFlowBasis::Inlet => 1.0 / air.v_da(r.air_t_c, w),
                AirFlowBasis::Standard => 1.2 / (1.0 + w),
            };
        Ok(Conditions {
            fluid,
            inlet: AirInlet { air, t: r.air_t_c, w, m_da },
            tf_in,
            n_seg: r.n_segments,
            factors: Factors {
                h_air: r.h_air_factor,
                f_air: r.dp_air_factor,
                h_fluid: r.h_fluid_factor,
                dp_fluid: r.dp_fluid_factor,
                fouling: r.fouling_m2kkw * 1e-3,
            },
        })
    }

    pub fn problem<'a>(&'a self, geo: &'a Geometry) -> Problem<'a> {
        Problem {
            geo,
            fluid: &self.fluid,
            inlet: self.inlet,
            tf_in: self.tf_in,
            n_seg: self.n_seg,
            factors: self.factors,
        }
    }
}

/// Checks that a fluid outlet temperature lies between the two inlets.
pub(crate) fn check_fluid_out(t: f64, tf_in: f64, ta_in: f64) -> Result<(), String> {
    let ok = if tf_in < ta_in { t > tf_in && t < ta_in } else { t < tf_in && t > ta_in };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "fluid outlet temperature must be between the fluid inlet ({tf_in} °C) and the air inlet ({ta_in} °C)"
        ))
    }
}

/// Computes an operating point.
pub fn run(r: &Request) -> Result<Output, String> {
    let geo = Geometry::new(&r.coil).map_err(|e| format!("invalid coil: {}", e.join("; ")))?;
    let conditions = Conditions::new(r)?;
    let p = conditions.problem(&geo);
    let (fluid, tf_in, t_in) = (&conditions.fluid, conditions.tf_in, r.air_t_c);

    let rho_in = fluid.props(tf_in).rho;
    // Mass flow for 1 m/s in every circuit.
    let m_of_v = rho_in * PI / 4.0 * geo.d_i * geo.d_i * geo.coil.circuits.len() as f64;
    let cooling = tf_in < t_in;
    let vol = |m: f64| m / rho_in * 3600.0;
    let limits = format!(
        "between {:.3} and {:.2} m³/h ({V_MIN} to {V_MAX} m/s in the tubes)",
        vol(V_MIN * m_of_v),
        vol(V_MAX * m_of_v)
    );
    if r.mode != Mode::Flow && (tf_in - t_in).abs() < 0.05 {
        return Err("the fluid enters at the air temperature: no heat to exchange".into());
    }
    let s = match r.mode {
        Mode::Flow => {
            if !(r.fluid_flow_m3h.is_finite() && r.fluid_flow_m3h > 0.0) {
                return Err("fluid flow must be > 0".into());
            }
            let m = r.fluid_flow_m3h / 3600.0 * rho_in;
            let v = m / m_of_v;
            if !(1e-3..=20.0).contains(&v) {
                return Err(format!("fluid velocity {v:.4} m/s in the tubes: check the flow and the number of circuits"));
            }
            p.solve(m, FINE, None)
        }
        Mode::FluidOut => {
            let t = r.fluid_t_out_c;
            check_fluid_out(t, tf_in, t_in)?;
            search(&p, m_of_v, t, 1e-4, fluid_out, |a, b| {
                format!("fluid outlet temperature {t} °C not reached: it goes from {a:.2} to {b:.2} °C for flows {limits}")
            })?
        }
        Mode::Capacity => {
            let q = r.capacity_kw * 1e3;
            if !(q.is_finite() && q > 0.0) {
                return Err("capacity must be > 0".into());
            }
            search(&p, m_of_v, q, 1e-6 * q, |s| s.q.abs(), |a, b| {
                format!(
                    "capacity {} kW not reached: the coil gives {:.2} to {:.2} kW for flows {limits}",
                    r.capacity_kw,
                    a.min(b) / 1e3,
                    a.max(b) / 1e3
                )
            })?
        }
        Mode::AirOut => {
            let t = r.air_t_out_c;
            let ok = if cooling { t < t_in && t > tf_in } else { t > t_in && t < tf_in };
            if !ok {
                return Err(format!(
                    "air outlet temperature must be between the fluid inlet ({tf_in} °C) and the air inlet ({t_in} °C)"
                ));
            }
            search(&p, m_of_v, t, 1e-4, |s| air_out(&p, s, geo.nr - 1).0, |a, b| {
                format!("air outlet temperature {t} °C not reached: it goes from {a:.2} to {b:.2} °C for flows {limits}")
            })?
        }
    };
    Ok(output(r, &p, &s))
}

/// Latent heat of some segments (W): exactly zero, without sign, when dry.
fn latent(cells: &[crate::segment::SegmentOut], sign: f64) -> f64 {
    cells.iter().map(|c| sign * (c.q - c.q_sens)).sum::<f64>() + 0.0
}

pub(crate) fn output(r: &Request, p: &Problem, s: &Solution) -> Output {
    let (g, air, inlet) = (p.geo, &p.inlet.air, &p.inlet);
    let ns = p.n_seg;
    let circuits = &g.coil.circuits;
    let m: f64 = s.m_circ.iter().sum();
    let area_i = PI / 4.0 * g.d_i * g.d_i;
    let a_i = PI * g.d_i * g.length / ns as f64;
    let sign = if p.tf_in <= inlet.t { 1.0 } else { -1.0 };
    let tf_out = fluid_out(s);
    let pm = p.fluid.props(0.5 * (p.tf_in + tf_out));

    // Rows, with the air pressure drop (Kays & London, without entrance and
    // exit coefficients, as in the reduction of the friction data).
    let g_max = inlet.m_da * (1.0 + inlet.w) / g.free_area();
    let sigma = g.free_area() / g.face_area();
    let ratio = (g.areas.fin + g.areas.tube) / g.areas.free;
    let mut rows = Vec::with_capacity(g.nr);
    let mut st = (inlet.t, inlet.w);
    for k in 0..g.nr {
        let cells = &s.cells[k * g.nt * ns..(k + 1) * g.nt * ns];
        let sum = |f: &dyn Fn(&crate::segment::SegmentOut) -> f64| cells.iter().map(f).sum::<f64>();
        let q = sum(&|c| c.q);
        let q_sens = sum(&|c| c.q_sens);
        let wet = sum(&|c| c.wet as u8 as f64) / cells.len() as f64;
        let out = air_out(p, s, k);
        let (v0, v1) = (1.0 / air.rho(st.0, st.1), 1.0 / air.rho(out.0, out.1));
        let (fd, fw) = (fins::friction_dry(g, s.re_o[k]), fins::friction_wet(g, s.re_o[k]));
        let dp = |f: f64| {
            let friction = p.factors.f_air * f * ratio * 0.5 * (v0 + v1);
            0.5 * g_max * g_max * ((1.0 + sigma * sigma) * (v1 - v0) + friction)
        };
        rows.push(Row {
            row: k + 1,
            t_in_c: st.0,
            t_out_c: out.0,
            rh_in_pct: 100.0 * air.rh(st.0, st.1),
            rh_out_pct: 100.0 * air.rh(out.0, out.1),
            q_w: sign * q,
            q_sens_w: sign * q_sens,
            q_lat_w: latent(cells, sign),
            wet_fraction: wet,
            re: s.re_o[k],
            h_air: s.h_o[k],
            fin_efficiency: s.eta[k],
            dp_pa: dp(fd + wet * (fw - fd)),
            dp_dry_pa: dp(fd),
        });
        st = out;
    }
    let (ta_out, w_out) = st;

    let mut place = vec![(0usize, 0usize); g.n_tubes()];
    for (k, c) in circuits.iter().enumerate() {
        for (i, &t) in c.iter().enumerate() {
            place[t - 1] = (k + 1, i + 1);
        }
    }
    let mean = |it: &mut dyn Iterator<Item = f64>| {
        let (n, sum) = it.fold((0.0, 0.0), |(n, a), v| (n + 1.0, a + v));
        sum / n
    };
    let tubes: Vec<Tube> = (0..g.n_tubes())
        .map(|t| {
            let range = t * ns..(t + 1) * ns;
            let cells = &s.cells[range.clone()];
            let (circuit, pos) = place[t];
            let live = circuit > 0;
            let forward = pos % 2 == 1;
            let (first, last) = if forward { (t * ns, (t + 1) * ns - 1) } else { ((t + 1) * ns - 1, t * ns) };
            let opt = |v: f64| live.then_some(v);
            let q: f64 = cells.iter().map(|c| c.q).sum();
            let q_sens: f64 = cells.iter().map(|c| c.q_sens).sum();
            let (h, w) = (
                mean(&mut cells.iter().map(|c| air::enthalpy(c.ta, c.w))),
                mean(&mut cells.iter().map(|c| c.w)),
            );
            let t_air = air::t_of_h(h, w);
            Tube {
                tube: t + 1,
                circuit,
                pos,
                row: t / g.nt + 1,
                t_in_c: opt(s.tf_in[first]),
                t_out_c: opt(s.cells[last].tf),
                re: opt(mean(&mut s.re_i[range.clone()].iter().copied())),
                h_fluid: opt(mean(&mut s.h_i[range.clone()].iter().copied())),
                q_w: sign * q,
                q_sens_w: sign * q_sens,
                q_lat_w: latent(cells, sign),
                t_air_in_c: mean(&mut s.air_in[range.clone()].iter().map(|a| a.0)),
                t_air_out_c: t_air,
                rh_air_out_pct: 100.0 * air.rh(t_air, w),
                t_surf_c: opt(mean(&mut cells.iter().map(|c| c.ts))),
                wet_fraction: mean(&mut cells.iter().map(|c| c.wet as u8 as f64)),
                segments: (r.detail && live).then(|| Segments {
                    forward,
                    t_fluid_c: range.clone().map(|c| round(0.5 * (s.tf_in[c] + s.cells[c].tf), 4)).collect(),
                    q_w: cells.iter().map(|c| round(sign * c.q, 3)).collect(),
                    t_surf_c: cells.iter().map(|c| round(c.ts, 3)).collect(),
                    t_air_in_c: s.air_in[range.clone()].iter().map(|a| round(a.0, 3)).collect(),
                    t_air_out_c: cells.iter().map(|c| round(c.ta, 3)).collect(),
                    rh_air_out_pct: cells.iter().map(|c| round(100.0 * air.rh(c.ta, c.w), 2)).collect(),
                    wet: cells.iter().map(|c| c.wet as u8).collect(),
                }),
            }
        })
        .collect();

    let nc = circuits.len() as f64;
    let circuits_out: Vec<Circuit> = circuits
        .iter()
        .enumerate()
        .map(|(k, c)| Circuit {
            circuit: k + 1,
            n_tubes: c.len(),
            inlet_tube: c[0],
            outlet_tube: c[c.len() - 1],
            m_kgh: s.m_circ[k] * 3600.0,
            flow_ratio: s.m_circ[k] * nc / m,
            v_ms: s.m_circ[k] / (pm.rho * area_i),
            t_out_c: s.tf_out[k],
            q_w: sign * c.iter().flat_map(|t| &s.cells[(t - 1) * ns..t * ns]).map(|c| c.q).sum::<f64>(),
            dp_kpa: s.dp[k].total() / 1e3,
        })
        .collect();

    let live: Vec<usize> = circuits.iter().flatten().flat_map(|t| (t - 1) * ns..t * ns).collect();
    let fold = |f: &dyn Fn(usize) -> f64| {
        live.iter().map(|&c| f(c)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
    };
    let (re_min, re_max) = fold(&|c| s.re_i[c]);
    let (ts_min, ts_max) = fold(&|c| s.cells[c].ts);
    // Inside wall temperature, from the mean fluid temperature.
    let (tw_min, _) =
        fold(&|c| 0.5 * (s.tf_in[c] + s.cells[c].tf) + s.cells[c].q / (s.h_i[c] * a_i));
    let frost = live.iter().any(|&c| s.cells[c].wet && s.cells[c].ts < 0.0);
    let wet_fraction = live.iter().filter(|&&c| s.cells[c].wet).count() as f64 / live.len() as f64;
    let q_sens: f64 = s.cells.iter().map(|c| c.q_sens).sum();
    let v_mean = m / nc / (pm.rho * area_i);
    let v_max = circuits_out.iter().map(|c| c.v_ms).fold(0.0, f64::max);
    let face_velocity = inlet.m_da * air.v_da(inlet.t, inlet.w) / g.face_area();

    let mut msg = Vec::new();
    if !s.converged {
        msg.push(format!("The calculation did not converge after {} iterations: treat the result with care.", s.iterations));
    }
    if tw_min < p.fluid.t_freeze {
        msg.push(format!(
            "Freezing risk: the tube wall goes down to {tw_min:.1} °C, below the freezing point of the fluid ({:.1} °C).",
            p.fluid.t_freeze
        ));
    } else if p.tf_in - p.fluid.t_freeze < 3.0 {
        msg.push(format!(
            "The fluid enters less than 3 K above its freezing point ({:.1} °C).",
            p.fluid.t_freeze
        ));
    }
    if frost {
        msg.push(format!(
            "Frost: the wet surface goes down to {ts_min:.1} °C. The growth of the frost layer is not modeled; the result is that of a clean coil."
        ));
    }
    if wet_fraction > 0.0 && face_velocity > 2.5 {
        msg.push(format!(
            "Face velocity {face_velocity:.2} m/s on a wet coil: condensate carry-over is possible above about 2.5 m/s."
        ));
    }
    if v_max > 2.0 {
        msg.push(format!("Fluid velocity {v_max:.2} m/s: above about 2 m/s, copper tubes may erode."));
    }
    if re_max < RE_LAM {
        msg.push(format!("Laminar flow in the tubes (Re {re_min:.0} to {re_max:.0}): low heat transfer."));
    } else if re_min < RE_TURB {
        msg.push(format!(
            "Laminar or transitional flow in part of the tubes (Re {re_min:.0} to {re_max:.0}): larger uncertainty."
        ));
    }
    msg.extend(fins::warnings(g, s.re_o[0]));
    msg.extend(g.warnings());

    let dp_mean = |f: &dyn Fn(&crate::solver::CircuitDp) -> f64| s.dp.iter().map(f).sum::<f64>() / nc / 1e3;
    let nr = g.nr as f64;
    Output {
        converged: s.converged,
        iterations: s.iterations,
        duty: if sign > 0.0 { "cooling" } else { "heating" },
        q_w: sign * s.q,
        q_sens_w: sign * q_sens,
        q_lat_w: latent(&s.cells, sign),
        shr: if wet_fraction > 0.0 { q_sens / s.q } else { 1.0 },
        fluid: p.fluid.label(),
        fluid_t_freeze_c: p.fluid.t_freeze,
        fluid_t_in_c: p.tf_in,
        fluid_t_out_c: tf_out,
        fluid_m_kgs: m,
        fluid_flow_m3h: m / p.fluid.props(p.tf_in).rho * 3600.0,
        fluid_v_ms: v_mean,
        fluid_v_max_ms: v_max,
        fluid_re_min: re_min,
        fluid_re_max: re_max,
        fluid_dp_kpa: dp_mean(&|d| d.total()),
        fluid_dp_tubes_kpa: dp_mean(&|d| d.tubes),
        fluid_dp_bends_kpa: dp_mean(&|d| d.bends),
        fluid_dp_headers_kpa: dp_mean(&|d| d.headers),
        fluid_rho: pm.rho,
        fluid_cp: pm.cp,
        fluid_k: pm.k,
        fluid_mu: pm.mu,
        h_fluid: live.iter().map(|&c| s.h_i[c]).sum::<f64>() / live.len() as f64,
        air_m_kgs: inlet.m_da * (1.0 + inlet.w),
        air_w_in: inlet.w,
        air_w_out: w_out,
        air_t_dew_in_c: air.t_dew(inlet.w),
        air_t_wet_in_c: air.t_wet(inlet.t, inlet.w),
        air_t_out_c: ta_out,
        air_rh_out_pct: 100.0 * air.rh(ta_out, w_out),
        air_t_wet_out_c: air.t_wet(ta_out, w_out),
        air_h_in_kjkg: air::enthalpy(inlet.t, inlet.w) / 1e3,
        air_h_out_kjkg: air::enthalpy(ta_out, w_out) / 1e3,
        condensate_kgh: s.cells.iter().map(|c| c.cond).sum::<f64>() * 3600.0,
        q_condensate_w: s.cells.iter().map(|c| c.q_cond).sum(),
        wet_fraction,
        face_velocity_ms: face_velocity,
        air_dp_pa: rows.iter().map(|r| r.dp_pa).sum(),
        air_dp_dry_pa: rows.iter().map(|r| r.dp_dry_pa).sum(),
        h_air: s.h_o.iter().sum::<f64>() / nr,
        fin_efficiency: s.eta.iter().sum::<f64>() / nr,
        t_surf_min_c: ts_min,
        t_surf_max_c: ts_max,
        info: g.info(),
        rows,
        circuits: circuits_out,
        tubes,
        messages: msg,
    }
}
