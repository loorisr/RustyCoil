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
//! * wavy: Wang, Jang & Chiou 1999;
//! * slit: plain law × (1 + 0.0105·Re_Dh^0.575), Nakayama & Xu 1983;
//! * louver: Wang, Lee, Chang & Lin 1999.
//!
//! Wet friction, never below the dry one:
//! * plain: Wang, Hsieh & Lin 1997, J. Heat Transfer 119, 109;
//! * wavy: dry × 1.6, Kim 2021, J. Mech. Sci. Technol. 35, 5225;
//! * slit: Wang, Lee, Sheu & Chang 2001, Proc. IMechE C 215, 1111;
//! * louver: Ma, Ding, Zhang & Wang 2007, Int. J. Refrig. 30, 1153.
//!
//! The dry friction of an enhanced fin is never below that of a plain one.
//!
//! Heat transfer on a wet surface uses the dry coefficient.
//!
//! The Reynolds number is on the collar diameter and the mass velocity in
//! the minimum free flow area. The laws were fitted on coils of 1 to 6 rows,
//! but beyond 4 those of the enhanced fins fall so fast that adding a row can
//! lower the capacity: the row number is held at [`max_rows`].
//!
//! The slit and louver laws have two Reynolds ranges that do not meet: they
//! are joined progressively ([`join`]).

use crate::geom::{FinType, Geometry};

/// Pattern ratios given to the correlations: outside, they collapse or
/// diverge. Wavy: tangent of the corrugation angle; slit: width / height;
/// louver: height / pitch.
const TAN_WAVE: (f64, f64) = (0.1, 0.6);
const SLIT_RATIO: (f64, f64) = (0.4, 2.25);
const LOUVER_RATIO: (f64, f64) = (0.2, 1.0);

/// Ratio of the fin pattern, as built, and its limits.
fn pattern(g: &Geometry) -> Option<(&'static str, f64, (f64, f64))> {
    let c = &g.coil;
    match c.fin_type {
        FinType::Plain => None,
        FinType::Wavy => Some(("wave height / half wavelength", c.wave_height_mm / c.wave_length_mm, TAN_WAVE)),
        FinType::Slit => Some(("slit width / height", c.slit_width_mm / c.slit_height_mm, SLIT_RATIO)),
        FinType::Louver => Some(("louver height / pitch", c.louver_height_mm / c.louver_pitch_mm, LOUVER_RATIO)),
    }
}

/// Joins two laws around the Reynolds number `at` where one takes over from
/// the other: geometric mean with a weight going smoothly from `low` at
/// `at`/1.6 to `high` at 1.6·`at`.
fn join(re: f64, at: f64, low: impl Fn() -> f64, high: impl Fn() -> f64) -> f64 {
    let x = 0.5 + (re / at).ln() / (2.0 * 1.6f64.ln());
    if x <= 0.0 {
        low()
    } else if x >= 1.0 {
        high()
    } else {
        let s = x * x * (3.0 - 2.0 * x);
        low().powf(1.0 - s) * high().powf(s)
    }
}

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
    /// Ratio of the fin pattern (see [`pattern`]), held within its limits.
    pattern: f64,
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
        pattern: pattern(g).map_or(1.0, |(_, v, (lo, hi))| v.clamp(lo, hi)),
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
            let tan = i.pattern;
            let pl_pt = 1.0 / i.pt_pl;
            let j1 = -0.229
                + 0.115 * i.fp_dc.powf(0.6) * (g.pl / g.d_h).powf(0.54) * n.powf(-0.284) * (0.5 * tan).ln();
            let j2 = -0.251 + 0.232 * n.powf(1.37) / (ln_re - 2.303);
            let j3 = -0.439 * i.fp_dh.powf(0.09) * pl_pt.powf(-1.75) * n.powf(-0.93);
            let j4 = 0.502 * (ln_re - 2.54);
            0.324 * re.powf(j1) * i.fp_pl.powf(j2) * tan.powf(j3) * pl_pt.powf(j4) * n.powf(0.428)
        }
        FinType::Slit => {
            let tau = i.pattern;
            let high = || {
                let q = n / re;
                let j1 = -0.535 + 0.017 * i.pt_pl - 0.0107 * n;
                let j2 = 0.4115 + 5.5756 * q.sqrt() * q.ln() + 24.2028 * q.sqrt();
                let j3 = 0.2646 + 1.0491 * tau * tau.ln() - 0.216 * tau.powi(3);
                let j4 = 0.3749 + 0.0046 * re.sqrt() * ln_re - 0.0433 * re.sqrt();
                1.0691 * re.powf(j1) * i.s_dc.powf(j2) * tau.powf(j3) * n.powf(j4)
            };
            let low = || {
                let j1 = -0.2555 - 0.0487 * n - 0.0312 / i.s_dc;
                let j2 = 0.9703 - 0.0455 * re.sqrt() - 0.4986 * i.pt_pl.ln().powi(2);
                let j3 = 0.2405 + 5.5349 * i.s_dc - 0.003 * re;
                0.9047
                    * re.powf(j1)
                    * i.s_dc.powf(j2)
                    * i.pt_pl.powf(j3)
                    * tau.powf(-0.0305)
                    * n.powf(0.0782)
            };
            if n >= 3.0 {
                join(re, 700.0, low, high)
            } else {
                high()
            }
        }
        FinType::Louver => {
            let lh_lp = i.pattern;
            let pl_pt = 1.0 / i.pt_pl;
            let low = || {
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
            };
            let high = || {
                let j5 = -0.6027 + 0.02593 * (g.pl / g.d_h).powf(0.52) * n.powf(-0.5) * lh_lp.ln();
                let j6 = -0.4776 + 0.40774 * n.powf(0.7) / (ln_re - 4.4);
                let j7 = -0.58655 * i.fp_dh.powf(2.3) * pl_pt.powf(-1.6) * n.powf(-0.65);
                let j8 = 0.0814 * (ln_re - 3.0);
                1.1373 * re.powf(j5) * i.fp_pl.powf(j6) * lh_lp.powf(j7) * pl_pt.powf(j8) * n.powf(0.3545)
            };
            join(re, 1000.0, low, high)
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
    let plain = plain_f(&i);
    let f = match g.coil.fin_type {
        FinType::Plain => plain,
        FinType::Wavy => {
            let tan = i.pattern;
            let ln_a = i.ao_at.ln();
            let f1 = 0.4604 - 0.01336 * i.fp_pl.powf(0.58) * ln_a * tan.powf(-1.5);
            let f2 = 3.247 * i.fp_pt.powf(1.4) * ln_a;
            let f3 = -20.113 / ln_re;
            0.01915
                * re.powf(f1)
                * tan.powf(f2)
                * i.fp_pl.powf(f3)
                * ln_a.powf(-5.35)
                * (g.d_h / g.d_c).powf(1.3796)
                * n.powf(-0.0916)
        }
        FinType::Slit => plain * (1.0 + 0.0105 * (re * g.d_h / g.d_c).powf(0.575)),
        FinType::Louver => {
            let lh_lp = i.pattern;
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
    };
    f.max(plain)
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
            let tau = i.pattern;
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
    let mut chk = |name: &str, v: f64, (lo, hi): (f64, f64), source: &str| {
        if v < lo * 0.99 || v > hi * 1.01 {
            let range = if lo == hi { format!("{lo}") } else { format!("{lo} to {hi}") };
            w.push(format!("{name} {v:.2} mm ({source} {range})"));
        }
    };
    // Ranges of the tested coils (mm): collar diameter, tube pitch, row
    // pitch, fin pitch. Plain: Wang, Chi & Chang 2000; wavy: table of
    // Madhavan 2015; slit and louver: table of Nasuta 2017, except the fin
    // pitch.
    let (dc, pt, pl, fp) = match fin {
        FinType::Plain => ((6.35, 13.6), (17.7, 31.75), (12.4, 27.5), (1.19, 8.7)),
        FinType::Wavy => ((8.58, 10.38), (25.4, 25.4), (19.05, 19.05), (1.21, 3.66)),
        FinType::Slit => ((7.52, 16.4), (20.0, 39.0), (12.7, 33.0), (1.19, 3.6)),
        FinType::Louver => ((6.9, 10.4), (17.7, 25.4), (12.7, 22.0), (1.19, 3.6)),
    };
    chk("tube collar diameter", g.d_c * 1e3, dc, "tested");
    chk("tube pitch", g.pt * 1e3, pt, "tested");
    chk("row pitch", g.pl * 1e3, pl, "tested");
    let source = if matches!(fin, FinType::Slit | FinType::Louver) { "usual" } else { "tested" };
    chk("fin pitch", g.fp * 1e3, fp, source);
    if fin == FinType::Wavy {
        chk("wave height", g.coil.wave_height_mm, (1.18, 1.68), "tested");
    }
    let mut out = Vec::new();
    if !w.is_empty() {
        out.push(format!("{} fin correlation extrapolated: {}.", capital(fin.label()), w.join(", ")));
    }
    if let Some((name, v, (lo, hi))) = pattern(g) {
        if v < lo || v > hi {
            out.push(format!(
                "{} fin: {name} of {v:.2}, held at {} in the correlations, which are not usable beyond.",
                capital(fin.label()),
                v.clamp(lo, hi)
            ));
        }
    }
    if !(300.0..=10000.0).contains(&re) {
        out.push(format!("Air Reynolds number {re:.0} outside the tested range (300 to 10000)."));
    }
    if g.nr > max_rows(fin) {
        out.push(format!(
            "{} rows: the {} fin correlations are applied with {} rows, their limit of use.",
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

    /// Joining the two Reynolds ranges leaves no jump, and the coefficient
    /// (j·Re) keeps rising with the air flow.
    #[test]
    fn no_jump_between_reynolds_ranges() {
        for fin in FINS {
            for nr in 1..=4 {
                let g = geo(fin, nr);
                let h = |k: i32| {
                    let re = 200.0 * 1.01f64.powi(k);
                    re * colburn_j(&g, re)
                };
                for k in 0..360 {
                    let r = h(k + 1) / h(k);
                    assert!((0.999..1.05).contains(&r), "{fin:?} {nr} rows, step {k}: {r}");
                }
            }
        }
    }

    /// Any pattern dimension gives usable coefficients, with a message when
    /// it leaves the range of the laws.
    #[test]
    fn pattern_dimensions() {
        let at = |c: Coil| {
            let g = Geometry::new(&c).unwrap();
            let held = warnings(&g, 3000.0).iter().any(|w| w.contains("held at"));
            (colburn_j(&g, 3000.0), friction_dry(&g, 3000.0), held)
        };
        let plain = at(Coil { fin_type: FinType::Plain, ..Coil::default() });
        for fin in [FinType::Wavy, FinType::Slit, FinType::Louver] {
            for k in [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 4.0] {
                let mut c = Coil { fin_type: fin, ..Coil::default() };
                c.wave_height_mm *= k;
                c.slit_height_mm *= k;
                c.louver_height_mm *= k;
                let (j, f, held) = at(c);
                assert!(j > 0.7 * plain.0 && f >= plain.1, "{fin:?} × {k}: j = {j}, f = {f}");
                let out = match fin {
                    FinType::Slit => k < 1.0,
                    FinType::Louver => k < 0.3 || k > 1.75,
                    _ => k < 0.3 || k > 2.5,
                };
                assert_eq!(held, out, "{fin:?} × {k}");
            }
        }
        // A higher wave costs pressure drop as well as it adds heat transfer.
        let wave = |h| at(Coil { wave_height_mm: h, ..Coil::default() });
        assert!(wave(1.68).0 > 1.1 * wave(1.18).0 && wave(1.68).1 > 1.1 * wave(1.18).1);
    }

    /// The wavy friction agrees with an independent law, Wang et al. 1997, on
    /// the coils tested in 1999.
    #[test]
    fn wavy_friction_cross_check() {
        for (fp, wave) in [(1.7, 1.18), (1.7, 1.58), (3.1, 1.18), (3.1, 1.58)] {
            let g = Geometry::new(&Coil {
                tube_od_mm: 9.52,
                pt_mm: 25.4,
                pl_mm: 19.05,
                fin_pitch_mm: fp,
                wave_height_mm: wave,
                ..Coil::default()
            })
            .unwrap();
            let i = inputs(&g, 1000.0);
            for re in [600.0f64, 1000.0, 2000.0, 4000.0] {
                let f97 = 16.67 * i.n.powf(0.098) * i.ao_at.powf(-0.096) * re.ln().powf(-2.64);
                let r = friction_dry(&g, re) / f97;
                assert!((0.75..1.3).contains(&r), "Fp {fp}, wave {wave}, Re {re}: ratio {r}");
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
