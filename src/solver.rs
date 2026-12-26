//! Whole coil at a given fluid flow.
//!
//! Each tube is cut into `n_seg` segments. The fluid is followed along each
//! circuit, changing direction at every bend; the air goes from row to row
//! in the strips of the fin pack (see [`Geometry::strip`]), keeping its
//! position along the tube. The two are iterated until the temperatures no
//! longer change; the flow split between the circuits is iterated at the
//! same time, so that all circuits have the same pressure drop.

use crate::air::{self, Air};
use crate::fins;
use crate::fluid::Fluid;
use crate::geom::Geometry;
use crate::segment::{self, SegmentIn, SegmentOut};
use crate::tube;
use std::f64::consts::PI;

/// Air at the coil inlet.
#[derive(Clone, Copy, Debug)]
pub struct AirInlet {
    pub air: Air,
    pub t: f64,
    pub w: f64,
    /// Dry air flow of the coil (kg/s).
    pub m_da: f64,
}

/// Corrections applied to the correlations.
#[derive(Clone, Copy, Debug)]
pub struct Factors {
    pub h_air: f64,
    pub f_air: f64,
    pub h_fluid: f64,
    pub dp_fluid: f64,
    /// Fouling resistance on the inside area (m² K/W).
    pub fouling: f64,
}

impl Default for Factors {
    fn default() -> Self {
        Factors { h_air: 1.0, f_air: 1.0, h_fluid: 1.0, dp_fluid: 1.0, fouling: 0.0 }
    }
}

/// Problem: everything but the fluid flow.
pub struct Problem<'a> {
    pub geo: &'a Geometry,
    pub fluid: &'a Fluid,
    pub inlet: AirInlet,
    /// Fluid inlet temperature (°C).
    pub tf_in: f64,
    /// Segments per tube.
    pub n_seg: usize,
    pub factors: Factors,
}

/// Pressure drops of a circuit (Pa).
#[derive(Clone, Copy, Debug, Default)]
pub struct CircuitDp {
    pub tubes: f64,
    pub bends: f64,
    pub headers: f64,
}

impl CircuitDp {
    pub fn total(&self) -> f64 {
        self.tubes + self.bends + self.headers
    }
}

/// Solution. Cells are stored by tube, then by position along the tube (not
/// by flow direction).
#[derive(Clone)]
pub struct Solution {
    pub cells: Vec<SegmentOut>,
    /// Air inlet state of each cell (temperature, humidity ratio).
    pub air_in: Vec<(f64, f64)>,
    /// Fluid inlet temperature of each cell.
    pub tf_in: Vec<f64>,
    /// Inside coefficient (W/(m² K)) and Reynolds number of each cell.
    pub h_i: Vec<f64>,
    pub re_i: Vec<f64>,
    /// Mass flow of each circuit (kg/s).
    pub m_circ: Vec<f64>,
    pub dp: Vec<CircuitDp>,
    /// Outlet temperature of each circuit (°C).
    pub tf_out: Vec<f64>,
    /// Air coefficient (W/(m² K)), Reynolds number and dry fin efficiency of
    /// each row.
    pub h_o: Vec<f64>,
    pub re_o: Vec<f64>,
    pub eta: Vec<f64>,
    /// Heat given to the fluid (W).
    pub q: f64,
    pub iterations: usize,
    pub converged: bool,
}

/// Convergence thresholds: cell air temperature (K), relative heat and
/// relative circuit flow.
#[derive(Clone, Copy, Debug)]
pub struct Tolerance {
    pub t: f64,
    pub q: f64,
    pub m: f64,
}

pub const FINE: Tolerance = Tolerance { t: 1e-5, q: 1e-7, m: 1e-6 };
pub const COARSE: Tolerance = Tolerance { t: 1e-2, q: 1e-4, m: 1e-3 };

const MAX_ITER: usize = 500;

/// Strip of the upstream row feeding a strip, with its share of the flow.
struct Feed {
    tube: usize,
    share: f64,
}

/// Per-tube data that do not depend on the iteration.
struct TubeData {
    /// Strip width in pitches.
    width: f64,
    feeds: Vec<Feed>,
}

fn tube_data(g: &Geometry) -> Vec<TubeData> {
    let mut out = Vec::with_capacity(g.n_tubes());
    for r in 0..g.nr {
        for i in 0..g.nt {
            let (lo, hi) = g.strip(r, i);
            let mut feeds = Vec::new();
            if r > 0 {
                for j in i.saturating_sub(1)..(i + 2).min(g.nt) {
                    let (a, b) = g.strip(r - 1, j);
                    let o = hi.min(b) - lo.max(a);
                    if o > 1e-12 {
                        feeds.push(Feed { tube: (r - 1) * g.nt + j, share: o / (hi - lo) });
                    }
                }
            }
            out.push(TubeData { width: hi - lo, feeds });
        }
    }
    out
}

impl Problem<'_> {
    /// Solves the coil for the total fluid flow `m` (kg/s), starting from
    /// `start` when given.
    pub fn solve(&self, m: f64, tol: Tolerance, start: Option<&Solution>) -> Solution {
        let g = self.geo;
        let ns = self.n_seg;
        let n_cells = g.n_tubes() * ns;
        let circuits = &g.coil.circuits;
        let nc = circuits.len();
        let tubes = tube_data(g);
        let inlet = &self.inlet;
        let air = &inlet.air;
        let dl = g.length / ns as f64;
        let a_i = PI * g.d_i * dl;
        let area_i = PI / 4.0 * g.d_i * g.d_i;
        let r_wall = (g.d_o / g.d_i).ln() / (2.0 * PI * g.coil.tube_k * dl);
        let m_strip = inlet.m_da / (g.nt * ns) as f64;
        let a_tube = g.areas.tube * dl;
        let g_max = inlet.m_da * (1.0 + inlet.w) / g.free_area();
        let d_l = g.d_i / g.length;

        let mut s = match start {
            Some(s) if s.cells.len() == n_cells && s.m_circ.len() == nc => {
                let old: f64 = s.m_circ.iter().sum();
                let mut s = s.clone();
                s.m_circ.iter_mut().for_each(|x| *x *= m / old);
                s
            }
            _ => {
                let idle = SegmentOut { ta: inlet.t, w: inlet.w, tf: self.tf_in, ts: self.tf_in, ..Default::default() };
                Solution {
                    cells: vec![idle; n_cells],
                    air_in: vec![(inlet.t, inlet.w); n_cells],
                    tf_in: vec![self.tf_in; n_cells],
                    h_i: vec![0.0; n_cells],
                    re_i: vec![0.0; n_cells],
                    m_circ: vec![m / nc as f64; nc],
                    dp: vec![CircuitDp::default(); nc],
                    tf_out: vec![self.tf_in; nc],
                    h_o: vec![0.0; g.nr],
                    re_o: vec![0.0; g.nr],
                    eta: vec![1.0; g.nr],
                    q: 0.0,
                    iterations: 0,
                    converged: false,
                }
            }
        };
        s.converged = false;
        let blank: Vec<usize> = {
            let mut used = vec![false; g.n_tubes()];
            circuits.iter().flatten().for_each(|t| used[t - 1] = true);
            (0..g.n_tubes()).filter(|&t| !used[t]).collect()
        };

        for it in 1..=MAX_ITER {
            s.iterations = it;
            // Air coefficients, at the mean temperature of each row.
            for r in 0..g.nr {
                let row = r * g.nt * ns..(r + 1) * g.nt * ns;
                let n = (g.nt * ns) as f64;
                let t_m = row.map(|c| 0.5 * (s.air_in[c].0 + s.cells[c].ta)).sum::<f64>() / n;
                let mu = air::viscosity(t_m);
                let cp = air::cp_moist(inlet.w) / (1.0 + inlet.w);
                let pr = mu * cp / air::conductivity(t_m);
                let re = g_max * g.d_c / mu;
                s.re_o[r] = re;
                s.h_o[r] = self.factors.h_air * fins::colburn_j(g, re) * g_max * cp * pr.powf(-2.0 / 3.0);
                s.eta[r] = fins::efficiency(g, s.h_o[r], 1.0);
            }
            // After many iterations, damp a possible dry / wet flip-flop.
            let relax = if it > 80 { 0.5 } else { 1.0 };
            let mut dt_max: f64 = 0.0;

            let air_inlet = |cells: &[SegmentOut], tube: usize, z: usize| -> (f64, f64) {
                let f = &tubes[tube].feeds;
                if f.is_empty() {
                    return (inlet.t, inlet.w);
                }
                let (mut h, mut w) = (0.0, 0.0);
                for u in f {
                    let c = &cells[u.tube * ns + z];
                    h += u.share * air::enthalpy(c.ta, c.w);
                    w += u.share * c.w;
                }
                (air::t_of_h(h, w), w)
            };

            for &t in &blank {
                for z in 0..ns {
                    let (ta, w) = air_inlet(&s.cells, t, z);
                    let c = t * ns + z;
                    dt_max = dt_max.max((s.cells[c].ta - ta).abs());
                    s.air_in[c] = (ta, w);
                    s.cells[c] = SegmentOut { ta, w, tf: f64::NAN, ts: ta, ..Default::default() };
                }
            }

            let mut q_total = 0.0;
            for (k, circuit) in circuits.iter().enumerate() {
                let mc = s.m_circ[k];
                let gm = mc / area_i;
                let mut tf = self.tf_in;
                let mut dp = CircuitDp::default();
                for (pos, &tube_no) in circuit.iter().enumerate() {
                    let t = tube_no - 1;
                    let r = t / g.nt;
                    let a_fin = g.fin_area(tubes[t].width) / ns as f64;
                    let m_da = m_strip * tubes[t].width;
                    let h_o = s.h_o[r];
                    let mut last = (0.0, 0.0);
                    for j in 0..ns {
                        // The fluid enters at one end and comes back.
                        let z = if pos % 2 == 0 { j } else { ns - 1 - j };
                        let c = t * ns + z;
                        let old = s.cells[c];
                        let half = 0.5 * old.q / (mc * self.fluid.props(tf).cp);
                        let p = self.fluid.props(tf + half);
                        let re = gm * g.d_i / p.mu;
                        let pr = p.prandtl();
                        // Wall temperature, from the last inside coefficient.
                        let t_wall = if s.h_i[c] > 0.0 { tf + half + old.q / (s.h_i[c] * a_i) } else { tf };
                        let pr_w = self.fluid.props(t_wall).prandtl();
                        let h_i = self.factors.h_fluid * tube::nusselt(re, pr, d_l, pr / pr_w) * p.k / g.d_i;
                        s.h_i[c] = h_i;
                        s.re_i[c] = re;

                        let (ta, w) = air_inlet(&s.cells, t, z);
                        let input = SegmentIn {
                            ta,
                            w,
                            // The dew point only matters for a fluid colder
                            // than the air.
                            t_dew: if tf < ta { air.t_dew(w) } else { f64::NEG_INFINITY },
                            m_da,
                            tf,
                            c_f: mc * p.cp,
                            h_air: h_o,
                            a_fin,
                            a_tube,
                            r_i: (1.0 / h_i + self.factors.fouling) / a_i + r_wall,
                            eta_dry: s.eta[r],
                            ts: old.ts,
                        };
                        let mut o = segment::solve(air, &input, |b| fins::efficiency(g, h_o, b));
                        if relax < 1.0 {
                            let mix = |a: f64, b: f64| relax * a + (1.0 - relax) * b;
                            o.q = mix(o.q, old.q);
                            o.q_sens = mix(o.q_sens, old.q_sens);
                            o.cond = mix(o.cond, old.cond);
                            o.q_cond = mix(o.q_cond, old.q_cond);
                            o.ta = mix(o.ta, old.ta);
                            o.w = mix(o.w, old.w);
                            o.ts = mix(o.ts, old.ts);
                            o.tf = tf + o.q / input.c_f;
                        }
                        dt_max = dt_max.max((o.ta - old.ta).abs());
                        s.air_in[c] = (ta, w);
                        s.tf_in[c] = tf;
                        s.cells[c] = o;
                        q_total += o.q;
                        tf = o.tf;

                        let dyn_p = 0.5 * gm * gm / p.rho;
                        dp.tubes += tube::friction(re, g.rel_rough) * dl / g.d_i * dyn_p;
                        last = (re, dyn_p);
                    }
                    if let Some(&next) = circuit.get(pos + 1) {
                        let d = g.distance(t, next - 1);
                        dp.bends += tube::bend_loss(last.0, g.rel_rough, g.d_i, d, g.pt) * last.1;
                    } else {
                        dp.headers = tube::K_HEADERS * last.1;
                    }
                }
                let k_dp = self.factors.dp_fluid;
                s.dp[k] = CircuitDp { tubes: k_dp * dp.tubes, bends: k_dp * dp.bends, headers: k_dp * dp.headers };
                s.tf_out[k] = tf;
            }

            // Flow split: the exponent 1/2.5 is stable from the laminar
            // regime (Δp ~ m) to the steepest part of the transition.
            let mut dm_max: f64 = 0.0;
            if nc > 1 {
                let new: Vec<f64> = s.m_circ.iter().zip(&s.dp).map(|(m, dp)| m * dp.total().powf(-0.4)).collect();
                let sum: f64 = new.iter().sum();
                for (old, new) in s.m_circ.iter_mut().zip(new) {
                    let new = new * m / sum;
                    dm_max = dm_max.max((new / *old - 1.0).abs());
                    *old = new;
                }
            }

            let dq = (q_total - s.q).abs();
            s.q = q_total;
            if it > 2 && dt_max < tol.t && dq <= tol.q * q_total.abs().max(1e-6) && dm_max < tol.m {
                s.converged = true;
                break;
            }
        }
        s
    }
}
