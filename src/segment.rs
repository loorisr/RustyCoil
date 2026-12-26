//! Heat and mass balance of one segment: a length of tube with its fins,
//! crossed by its share of the air.
//!
//! Along the segment the fluid is mixed and the air is not (each fin gap
//! keeps its own air). With C the capacity rates and UA the conductance,
//!
//! ```text
//! ε_a = 1 − exp(−UA/C_air)
//! Q   = C_f (T_air,in − T_f,in) [1 − exp(−ε_a C_air/C_f)]
//! ```
//!
//! A wet segment uses the same expression on the enthalpy of saturated air
//! (Threlkeld; Braun, Klein & Mitchell 1989): the driving difference is
//! h_air − h_sat(T_f) and the tube-side resistances are multiplied by the
//! slope of the saturation curve. A segment is either dry or wet: the state
//! exchanging the larger heat is kept, as the surface temperature requires.
//!
//! Heat is counted positive from the air to the fluid (cooling).

use crate::air::{self, Air};

/// Inputs of a segment.
#[derive(Clone, Copy, Debug)]
pub struct SegmentIn {
    /// Air inlet temperature (°C) and humidity ratio.
    pub ta: f64,
    pub w: f64,
    /// Dew point of the inlet air (°C).
    pub t_dew: f64,
    /// Dry air flow (kg/s).
    pub m_da: f64,
    /// Fluid inlet temperature (°C) and capacity rate (W/K).
    pub tf: f64,
    pub c_f: f64,
    /// Air coefficient (W/(m² K)), fin area and bare tube area (m²).
    pub h_air: f64,
    pub a_fin: f64,
    pub a_tube: f64,
    /// Tube-side resistance up to the fin collar: fluid film, fouling and
    /// tube wall (K/W).
    pub r_i: f64,
    /// Efficiency of the dry fin.
    pub eta_dry: f64,
    /// Guess of the collar temperature (°C).
    pub ts: f64,
}

/// State of a segment.
#[derive(Clone, Copy, Debug, Default)]
pub struct SegmentOut {
    /// Heat given to the fluid (W).
    pub q: f64,
    /// Sensible part, taken from the air temperature change (W).
    pub q_sens: f64,
    /// Air outlet state.
    pub ta: f64,
    pub w: f64,
    /// Fluid outlet temperature (°C).
    pub tf: f64,
    /// Mean collar temperature (°C).
    pub ts: f64,
    /// Condensate (kg/s).
    pub cond: f64,
    /// Heat carried away by the condensate (W).
    pub q_cond: f64,
    pub wet: bool,
}

/// `(1 − exp(−x))`, accurate for small x.
fn ex(x: f64) -> f64 {
    -(-x).exp_m1()
}

fn dry(s: &SegmentIn) -> SegmentOut {
    let c_a = s.m_da * air::cp_moist(s.w);
    let ha = s.h_air * (s.a_tube + s.eta_dry * s.a_fin);
    let ua = 1.0 / (1.0 / ha + s.r_i);
    let q = s.c_f * (s.ta - s.tf) * ex(ex(ua / c_a) * c_a / s.c_f);
    let tf = s.tf + q / s.c_f;
    SegmentOut {
        q,
        q_sens: q,
        ta: s.ta - q / c_a,
        w: s.w,
        tf,
        ts: 0.5 * (s.tf + tf) + q * s.r_i,
        cond: 0.0,
        q_cond: 0.0,
        wet: false,
    }
}

/// Slope between two points of the saturation enthalpy curve.
fn slope(air: &Air, a: f64, b: f64) -> f64 {
    if (a - b).abs() < 1e-3 {
        air.h_sat(0.5 * (a + b)).1
    } else {
        (air.h_sat(a).0 - air.h_sat(b).0) / (a - b)
    }
}

/// Solves a segment. `eta_wet(b)` is the efficiency of a wet fin for the
/// slope ratio b = (dh_sat/dT)/cp.
pub fn solve(air: &Air, s: &SegmentIn, eta_wet: impl Fn(f64) -> f64) -> SegmentOut {
    let d = dry(s);
    // No point of the surface is colder than the entering fluid.
    if s.tf >= s.t_dew || s.ta <= s.tf {
        return d;
    }
    let cp = air::cp_moist(s.w);
    let c_a = s.m_da * cp;
    let h_in = air::enthalpy(s.ta, s.w);
    let hs_f = air.h_sat(s.tf).0;
    if h_in <= hs_f {
        return d;
    }

    let mut q = d.q;
    let mut ts = if s.ts.is_finite() { s.ts } else { d.ts };
    let mut t_eff = ts;
    let mut ntu = 0.0;
    for _ in 0..30 {
        let tf_out = s.tf + q / s.c_f;
        let tf_m = 0.5 * (s.tf + tf_out);
        let b_r = slope(air, ts, tf_m);
        let b_f = slope(air, s.tf, tf_out);
        let eta = eta_wet(air.h_sat(t_eff).1 / cp);
        let ha = s.h_air * (s.a_tube + eta * s.a_fin);
        let ua = 1.0 / (cp / ha + b_r * s.r_i);
        let q_new = s.c_f / b_f * (h_in - hs_f) * ex(ex(ua / s.m_da) * s.m_da * b_f / s.c_f);
        ntu = ha / c_a;
        // Surface seen by the air as a whole: saturated air at t_eff.
        t_eff = air.t_sat_of_h(h_in - q_new / s.m_da / ex(ntu), t_eff);
        ts = 0.5 * (s.tf + s.tf + q_new / s.c_f) + q_new * s.r_i;
        let done = (q_new - q).abs() <= 1e-9 * q_new.abs();
        q = q_new;
        if done {
            break;
        }
    }
    if q <= d.q {
        return d;
    }

    // Outlet air: approach to the surface state. `q` is the enthalpy lost by
    // the air: Q/m = cp (T_in − T_out) + Δw h_v(T_out).
    let vapor = |t: f64| air::H_FG0 + air::CP_V * t;
    let qm = q / s.m_da;
    let mut t_out = t_eff + (s.ta - t_eff) * (-ntu).exp();
    let mut dw = (qm - cp * (s.ta - t_out)) / vapor(t_out);
    if dw <= 0.0 {
        return d;
    }
    if s.w - dw > air.w_sat(t_out) {
        // The straight approach line crosses the saturation curve (inlet air
        // nearly saturated): the air leaves saturated, at the same heat.
        let (mut lo, mut hi) = (t_out, s.ta);
        for _ in 0..60 {
            t_out = 0.5 * (lo + hi);
            dw = (qm - cp * (s.ta - t_out)) / vapor(t_out);
            if s.w - dw > air.w_sat(t_out) {
                lo = t_out;
            } else {
                hi = t_out;
            }
        }
    }
    // The condensate leaves with its own enthalpy, at the surface
    // temperature: the fluid receives the rest.
    let h_cond = if t_eff >= 0.0 { air::CP_W * t_eff } else { -333_400.0 + 2100.0 * t_eff };
    let q_cond = s.m_da * dw * h_cond;
    let q = q - q_cond;
    if q <= d.q {
        return d;
    }
    SegmentOut {
        q,
        q_sens: s.m_da * cp * (s.ta - t_out),
        ta: t_out,
        w: s.w - dw,
        tf: s.tf + q / s.c_f,
        ts,
        cond: s.m_da * dw,
        q_cond,
        wet: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> SegmentIn {
        let air = Air::new(101325.0);
        let w = air.w_of_rh(27.0, 0.5);
        SegmentIn {
            ta: 27.0,
            w,
            t_dew: air.t_dew(w),
            m_da: 0.01,
            tf: 7.0,
            c_f: 600.0,
            h_air: 60.0,
            a_fin: 0.08,
            a_tube: 0.004,
            r_i: 0.03,
            eta_dry: 0.88,
            ts: f64::NAN,
        }
    }

    #[test]
    fn dry_limits() {
        let air = Air::new(101325.0);
        // Hot fluid: heating, dry, balanced.
        let s = SegmentIn { tf: 60.0, ..base() };
        let o = solve(&air, &s, |_| 0.8);
        assert!(!o.wet && o.q < 0.0 && o.ta > 27.0 && o.tf < 60.0);
        assert!((o.q + 0.01 * air::cp_moist(s.w) * (o.ta - s.ta)).abs() < 1e-9);
        // Infinite fluid capacity: Q = C_a ε ΔT.
        let s = SegmentIn { tf: 20.0, c_f: 1e12, ..base() };
        let o = solve(&air, &s, |_| 0.8);
        let c_a = s.m_da * air::cp_moist(s.w);
        let ua = 1.0 / (1.0 / (60.0 * (0.004 + 0.88 * 0.08)) + 0.03);
        assert!((o.q / (c_a * 7.0 * (1.0 - (-ua / c_a).exp())) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn wet_balance_and_limits() {
        let air = Air::new(101325.0);
        let s = base();
        let o = solve(&air, &s, |b| 0.88 - 0.05 * (b - 1.0));
        assert!(o.wet && o.w < s.w && o.q > o.q_sens);
        // Energy balance: the air gives its enthalpy to the fluid and to the
        // condensate, which leaves between the fluid and the air temperatures.
        let dh = air::enthalpy(s.ta, s.w) - air::enthalpy(o.ta, o.w);
        let t_cond = (s.m_da * dh - o.q) / (o.cond * air::CP_W);
        assert!(t_cond > s.tf && t_cond < s.t_dew, "{t_cond}");
        assert!(air.rh(o.ta, o.w) <= 1.0 + 1e-9);
        // Very large exchanger: the air leaves saturated at the fluid
        // temperature.
        let s = SegmentIn { c_f: 1e9, h_air: 1e4, r_i: 1e-6, ..base() };
        let o = solve(&air, &s, |_| 1.0);
        assert!((o.ta - 7.0).abs() < 0.05 && (o.w - air.w_sat(7.0)).abs() < 1e-5);
    }

    #[test]
    fn saturated_inlet_never_supersaturates() {
        let air = Air::new(101325.0);
        for ta in [12.0, 20.0, 30.0] {
            let w = air.w_sat(ta);
            let s = SegmentIn { ta, w, t_dew: ta, tf: 2.0, ..base() };
            let o = solve(&air, &s, |_| 0.75);
            assert!(o.wet && air.rh(o.ta, o.w) < 1.0 + 1e-6);
        }
    }

    /// The heat is continuous when the surface goes through the dew point.
    #[test]
    fn continuous_at_the_dew_point() {
        let air = Air::new(101325.0);
        let mut last: Option<f64> = None;
        for k in 0..2000 {
            let s = SegmentIn { tf: 5.0 + k as f64 * 0.007, ..base() };
            let o = solve(&air, &s, |b| 0.88 - 0.05 * (b - 1.0));
            if let Some(l) = last {
                assert!(o.q < l && l - o.q < 0.02 * l.max(1.0), "jump at tf = {}: {l} -> {}", s.tf, o.q);
            }
            last = Some(o.q);
        }
    }
}
