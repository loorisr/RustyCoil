//! Air-side heat transfer and friction of the fin patterns, and fin
//! efficiency.
//!
//! Heat transfer (Colburn j), the laws of Wang and co-workers:
//! * plain: Wang, Chi & Chang 2000, IJHMT 43, 2693;
//! * wavy: Wang, Jang & Chiou 1999, IJHMT 42, 1919;
//! * slit: Wang, Lee & Sheu 2001, IJHMT 44, 3565;
//! * louver: Wang, Lee, Chang & Lin 1999, IJHMT 42, 1945.
//!
//! Dry friction (Fanning f):
//! * plain: Wang, Chi & Chang 2000;
//! * wavy: Wang et al. 1997, Exp. Thermal Fluid Sci. 14, 174;
//! * slit: plain law × (1 + 0.0105·Re_Dh^0.575), Nakayama & Xu 1983;
//! * louver: Wang, Lee, Chang & Lin 1999.
//!
//! Wet friction, never below the dry one:
//! * plain: Wang, Hsieh & Lin 1997, J. Heat Transfer 119, 109;
//! * wavy: dry × 1.6, Kim 2021, J. Mech. Sci. Technol. 35, 5225;
//! * slit: Wang, Lee, Sheu & Chang 2001, Proc. IMechE C 215, 1111;
//! * louver: Ma, Ding, Zhang & Wang 2007, Int. J. Refrig. 30, 1153.
//!
//! Heat transfer on a wet surface uses the dry coefficient.
//!
//! The Reynolds number is on the collar diameter and the mass velocity in
//! the minimum free flow area. The laws were fitted on coils of few rows:
//! beyond [`max_rows`] the row number is held at that limit.

use crate::geom::{FinType, Geometry};

/// Largest number of rows given to the correlations.
pub fn max_rows(fin: FinType) -> usize {
    match fin {
        FinType::Plain => 6,
        _ => 4,
    }
}

/// Lowest Reynolds number given to the correlations: some exponents
/// diverge below.
const RE_MIN: f64 = 100.0;

struct In {
    re: f64,
    ln_re: f64,
    n: f64,
    fp_dc: f64,
    fp_dh: f64,
    fp_pt: f64,
    fp_pl: f64,
    /// (Fp − tf)/Dc.
    s_dc: f64,
    pt_pl: f64,
    /// Total area / bare tube area.
    ao_at: f64,
}

fn inputs(g: &Geometry, re: f64) -> In {
    let re = re.max(RE_MIN);
    In {
        re,
        ln_re: re.ln(),
        n: g.nr.min(max_rows(g.coil.fin_type)) as f64,
        fp_dc: g.fp / g.d_c,
        fp_dh: g.fp / g.d_h,
        fp_pt: g.fp / g.pt,
        fp_pl: g.fp / g.pl,
        s_dc: (g.fp - g.tf) / g.d_c,
        pt_pl: g.pt / g.pl,
        ao_at: (g.areas.fin + g.areas.tube) / g.areas.tube,
    }
}

/// Colburn factor j = h/(G cp)·Pr^(2/3).
pub fn colburn_j(g: &Geometry, re: f64) -> f64 {
    let i = inputs(g, re);
    let In { re, ln_re, n, .. } = i;
    match g.coil.fin_type {
        FinType::Plain => {
            if g.nr == 1 {
                0.108
                    * re.powf(-0.29)
                    * i.pt_pl.powf(1.9 - 0.23 * ln_re)
                    * i.fp_dc.powf(-1.084)
                    * i.fp_dh.powf(-0.786)
                    * i.fp_pt.powf(-0.236 + 0.126 * ln_re)
            } else {
                let j1 = -0.361 - 0.042 * n / ln_re + 0.158 * (n * i.fp_dc.powf(0.41)).ln();
                let j2 = -1.224 - 0.076 * (g.pl / g.d_h).powf(1.42) / ln_re;
                let j3 = -0.083 + 0.058 * n / ln_re;
                let j4 = -5.735 + 1.21 * (re / n).ln();
                0.086 * re.powf(j1) * n.powf(j2) * i.fp_dc.powf(j3) * i.fp_dh.powf(j4) * i.fp_pt.powf(-0.93)
            }
        }
        FinType::Wavy => {
            let tan = g.coil.wave_height_mm / g.coil.wave_length_mm;
            let pl_pt = 1.0 / i.pt_pl;
            let j1 = -0.229
                + 0.115 * i.fp_dc.powf(0.6) * (g.pl / g.d_h).powf(0.54) * n.powf(-0.284) * (0.5 * tan).ln();
            let j2 = -0.251 + 0.232 * n.powf(1.37) / (ln_re - 2.303);
            let j3 = -0.439 * i.fp_dh.powf(0.09) * pl_pt.powf(-1.75) * n.powf(-0.93);
            let j4 = 0.502 * (ln_re - 2.54);
            0.324 * re.powf(j1) * i.fp_pl.powf(j2) * tan.powf(j3) * pl_pt.powf(j4) * n.powf(0.428)
        }
        FinType::Slit => {
            let tau = g.coil.slit_width_mm / g.coil.slit_height_mm;
            if n >= 3.0 && re <= 700.0 {
                let j1 = -0.2555 - 0.0487 * n - 0.0312 / i.s_dc;
                let j2 = 0.9703 - 0.0455 * re.sqrt() - 0.4986 * i.pt_pl.ln().powi(2);
                let j3 = 0.2405 + 5.5349 * i.s_dc - 0.003 * re;
                0.9047
                    * re.powf(j1)
                    * i.s_dc.powf(j2)
                    * i.pt_pl.powf(j3)
                    * tau.powf(-0.0305)
                    * n.powf(0.0782)
            } else {
                let q = n / re;
                let j1 = -0.535 + 0.017 * i.pt_pl - 0.0107 * n;
                let j2 = 0.4115 + 5.5756 * q.sqrt() * q.ln() + 24.2028 * q.sqrt();
                let j3 = 0.2646 + 1.0491 * tau * tau.ln() - 0.216 * tau.powi(3);
                let j4 = 0.3749 + 0.0046 * re.sqrt() * ln_re - 0.0433 * re.sqrt();
                1.0691 * re.powf(j1) * i.s_dc.powf(j2) * tau.powf(j3) * n.powf(j4)
            }
        }
        FinType::Louver => {
            let lh_lp = g.coil.louver_height_mm / g.coil.louver_pitch_mm;
            let pl_pt = 1.0 / i.pt_pl;
            if re < 1000.0 {
                let j1 = -0.991 - 0.1055 * pl_pt.powf(3.1) * lh_lp.ln();
                let j2 = -0.7344 + 2.1059 * n.powf(0.55) / (ln_re - 3.2);
                let j3 = 0.08485 * pl_pt.powf(-4.4) * n.powf(-0.68);
                let j4 = -0.1741 * n.ln();
                14.3117
                    * re.powf(j1)
                    * i.fp_dc.powf(j2)
                    * lh_lp.powf(j3)
                    * i.fp_pl.powf(j4)
                    * pl_pt.powf(-1.724)
            } else {
                let j5 = -0.6027 + 0.02593 * (g.pl / g.d_h).powf(0.52) * n.powf(-0.5) * lh_lp.ln();
                let j6 = -0.4776 + 0.40774 * n.powf(0.7) / (ln_re - 4.4);
                let j7 = -0.58655 * i.fp_dh.powf(2.3) * pl_pt.powf(-1.6) * n.powf(-0.65);
                let j8 = 0.0814 * (ln_re - 3.0);
                1.1373 * re.powf(j5) * i.fp_pl.powf(j6) * lh_lp.powf(j7) * pl_pt.powf(j8) * n.powf(0.3545)
            }
        }
    }
}

fn plain_f(i: &In) -> f64 {
    let f1 = -0.764 + 0.739 * i.pt_pl + 0.177 * i.fp_dc - 0.00758 / i.n;
    let f2 = -15.689 + 64.021 / i.ln_re;
    let f3 = 1.696 - 15.695 / i.ln_re;
    0.0267 * i.re.powf(f1) * i.pt_pl.powf(f2) * i.fp_dc.powf(f3)
}

/// Fanning friction factor of a dry row.
pub fn friction_dry(g: &Geometry, re: f64) -> f64 {
    let i = inputs(g, re);
    let In { re, ln_re, n, .. } = i;
    match g.coil.fin_type {
        FinType::Plain => plain_f(&i),
        FinType::Wavy => 16.67 * n.powf(0.098) * i.ao_at.powf(-0.096) * ln_re.powf(-2.64),
        FinType::Slit => plain_f(&i) * (1.0 + 0.0105 * (re * g.d_h / g.d_c).powf(0.575)),
        FinType::Louver => {
            let lh_lp = g.coil.louver_height_mm / g.coil.louver_pitch_mm;
            let pl_pt = 1.0 / i.pt_pl;
            let dh_dc = g.d_h / g.d_c;
            let ln_a = i.ao_at.ln();
            if g.nr == 1 {
                let f1 = 0.1691 + 4.4118 * i.fp_pl.powf(-0.3) * lh_lp.powi(-2) * pl_pt.ln() * i.fp_pt.powi(3);
                let f2 = -2.6642 - 14.3809 / ln_re;
                let f3 = -0.6816 * i.fp_pl.ln();
                let f4 = 6.4668 * i.fp_pt.powf(1.7) * ln_a;
                0.00317
                    * re.powf(f1)
                    * i.fp_pl.powf(f2)
                    * dh_dc.powf(f3)
                    * lh_lp.powf(f4)
                    * ln_a.powf(-6.0483)
            } else {
                let f5 = 0.1395 - 0.0101 * i.fp_pl.powf(0.58) * lh_lp.powi(-2) * ln_a * pl_pt.powf(1.9);
                let f6 = -6.4367 / ln_re;
                let f7 = 0.07191 * ln_re;
                let f8 = -2.0585 * i.fp_pt.powf(1.67) * ln_re;
                let f9 = 0.1036 * pl_pt.ln();
                // The logarithm term diverges near Re = 55.
                0.06393
                    * re.powf(f5)
                    * i.fp_dc.powf(f6)
                    * dh_dc.powf(f7)
                    * lh_lp.powf(f8)
                    * n.powf(f9)
                    * (ln_re - 4.0).powf(-1.093)
            }
        }
    }
}

/// Fanning friction factor of a fully wet row.
pub fn friction_wet(g: &Geometry, re: f64) -> f64 {
    let dry = friction_dry(g, re);
    let i = inputs(g, re);
    let In { re, ln_re, n, .. } = i;
    let wet = match g.coil.fin_type {
        FinType::Plain => {
            28.209 * re.powf(-0.5653) * n.powf(-0.1026) * i.fp_dc.powf(-1.3405) * i.ao_at.powf(-1.3343)
        }
        FinType::Wavy => 1.6 * dry,
        FinType::Slit => {
            // The condensate-rate term of the exponent (below 0.03) is left out.
            let f1 = -0.3021 + 3.2065 / re.sqrt();
            let f2 = -0.2756 - 0.0044 * ln_re - 0.0013 * i.s_dc;
            let tau = g.coil.slit_width_mm / g.coil.slit_height_mm;
            0.501 * re.powf(f1) * i.s_dc.powf(f2) * i.pt_pl.powf(-1.1858) * n.powf(0.06) * tau.powf(-0.07162)
        }
        // Relative humidity term taken at 60 % (less than 1 % effect).
        FinType::Louver => {
            5.5335
                * re.powf(-0.5581)
                * i.s_dc.powf(-0.313)
                * i.pt_pl.powf(0.3379)
                * 60f64.powf(0.0045)
                * n.powf(-0.1844)
        }
    };
    wet.max(dry)
}

/// Fin efficiency (Schmidt). `h` is the air coefficient, `b` the ratio of
/// the driving slope to the dry one: 1 on a dry fin, (dh_sat/dT)/cp on a
/// wet one.
pub fn efficiency(g: &Geometry, h: f64, b: f64) -> f64 {
    let m = (2.0 * h * b / (g.coil.fin_k * g.tf)).sqrt();
    let phi = (g.r_eq - 1.0) * (1.0 + 0.35 * g.r_eq.ln());
    let x = m * 0.5 * g.d_c * phi;
    if x < 1e-6 {
        1.0
    } else {
        x.tanh() / x
    }
}

/// Remarks on the validity of the correlations at the Reynolds number `re`.
pub fn warnings(g: &Geometry, re: f64) -> Vec<String> {
    let mut w = Vec::new();
    let fin = g.coil.fin_type;
    // Ranges of the coils tested by Wang and co-workers.
    let mut chk = |name: &str, v: f64, lo: f64, hi: f64, unit: &str| {
        if v < lo * 0.99 || v > hi * 1.01 {
            w.push(format!("{name} {v:.2}{unit} (tested {lo} to {hi})"));
        }
    };
    chk("tube collar diameter", g.d_c * 1e3, 6.35, if fin == FinType::Slit { 10.5 } else { 13.6 }, " mm");
    chk("transverse pitch", g.pt * 1e3, 17.7, 31.75, " mm");
    chk("row pitch", g.pl * 1e3, 12.4, 27.5, " mm");
    chk("fin pitch", g.fp * 1e3, 1.19, if fin == FinType::Plain { 8.7 } else { 3.6 }, " mm");
    let mut out = Vec::new();
    if !w.is_empty() {
        out.push(format!("{} fin correlation extrapolated: {}.", capital(fin.label()), w.join(", ")));
    }
    if !(300.0..=10000.0).contains(&re) {
        out.push(format!("Air Reynolds number {re:.0} outside the tested range (300 to 10000)."));
    }
    if g.nr > max_rows(fin) {
        out.push(format!(
            "{} rows: the {} fin correlations are applied with {} rows, the largest number tested.",
            g.nr,
            fin.label(),
            max_rows(fin)
        ));
    }
    if fin == FinType::Slit {
        out.push("Slit fin: the dry air pressure drop is an estimate (plain fin with a slit factor).".into());
    }
    out
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|a| a.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Coil;

    fn geo(fin: FinType, nr: usize) -> Geometry {
        let mut c = Coil { fin_type: fin, n_rows: nr, ..Coil::default() };
        c.circuits = crate::geom::regular_circuits(nr, c.n_tubes_row, 10, true).unwrap();
        Geometry::new(&c).unwrap()
    }

    const FINS: [FinType; 4] = [FinType::Plain, FinType::Wavy, FinType::Slit, FinType::Louver];

    /// j values of the RustEvap port of EVAP-COND (tested there against
    /// EVAP), 3 rows, 3/8" tube, Re ≈ 1703.6.
    #[test]
    fn j_matches_rustevap() {
        let coil = |fin| Coil {
            tube_od_mm: 9.52,
            pt_mm: 25.4,
            pl_mm: 22.0,
            fin_pitch_mm: 1.6,
            fin_thick_mm: 0.1,
            length_mm: 1200.0,
            n_rows: 3,
            fin_type: fin,
            circuits: vec![vec![1]],
            ..Coil::default()
        };
        // h in W/(m² K) at 80 m³/min, air at mu, cp, k below.
        let (mu, cp, k, m) = (1.7228956465924662e-5, 1006.4755129199048, 0.023908398948694507, 0.05326632385663239);
        for (fin, h_ref) in [(FinType::Slit, 62.69044163730986), (FinType::Louver, 100.81005741832713)] {
            let g = Geometry::new(&coil(fin)).unwrap();
            let gg = m / (g.areas.free * g.length);
            let re = g.d_c * gg / mu;
            let h = colburn_j(&g, re) * gg * cp / (mu * cp / k).powf(2.0 / 3.0);
            // The area convention of EVAP (Do or Dc) moves Dh by about 1 %.
            assert!((h / h_ref - 1.0).abs() < 5e-3, "{fin:?}: {h} vs {h_ref}");
        }
    }

    #[test]
    fn laws_are_sane() {
        for fin in FINS {
            for nr in [1, 2, 4, 8] {
                let g = geo(fin, nr);
                let mut last = f64::INFINITY;
                for re in [500.0, 800.0, 1200.0, 2000.0, 4000.0, 7000.0] {
                    let (j, f, fw) = (colburn_j(&g, re), friction_dry(&g, re), friction_wet(&g, re));
                    assert!((0.003..0.06).contains(&j), "{fin:?} {nr} rows Re {re}: j = {j}");
                    // Chilton-Colburn analogy: j does not exceed f/2.
                    assert!(j < 0.6 * f && f < 0.3, "{fin:?} {nr} rows Re {re}: j = {j}, f = {f}");
                    assert!(fw >= f && fw < 3.0 * f, "{fin:?} {nr} rows Re {re}: f = {f}, wet {fw}");
                    assert!(f < last);
                    last = f;
                }
            }
        }
    }

    /// The louver friction agrees with an independent law, convex louvers of
    /// Wang, Chen & Jang 1996 (Re ≥ 1000).
    #[test]
    fn louver_friction_cross_check() {
        let g = geo(FinType::Louver, 4);
        let i = inputs(&g, 3000.0);
        for re in [1000.0f64, 2000.0, 4000.0, 7000.0] {
            let f96 = 2.486 * i.ao_at.powf(-0.06) * i.fp_dc.powf(-0.0798) * re.powf(-0.461);
            let r = friction_dry(&g, re) / f96;
            assert!((0.95..1.35).contains(&r), "Re {re}: ratio {r}");
        }
    }

    #[test]
    fn enhanced_fins_beat_plain_fins() {
        let j = |f| colburn_j(&geo(f, 4), 3000.0);
        assert!(j(FinType::Wavy) > j(FinType::Plain));
        assert!(j(FinType::Slit) > j(FinType::Plain));
        assert!(j(FinType::Louver) > j(FinType::Plain));
    }

    #[test]
    fn fin_efficiency_limits() {
        let g = geo(FinType::Plain, 4);
        assert!((efficiency(&g, 1e-9, 1.0) - 1.0).abs() < 1e-6);
        let dry = efficiency(&g, 60.0, 1.0);
        let wet = efficiency(&g, 60.0, 2.5);
        assert!((0.75..0.95).contains(&dry) && wet < dry && wet > 0.55, "{dry} {wet}");
    }
}
