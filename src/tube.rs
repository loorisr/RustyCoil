//! Tube side: heat transfer and friction in smooth round tubes.

use std::f64::consts::PI;

/// Limits of the laminar / turbulent transition.
pub const RE_LAM: f64 = 2300.0;
pub const RE_TURB: f64 = 4000.0;

/// Laminar Nusselt number, mean over the length `l` of one tube (constant
/// wall temperature, thermal and hydraulic boundary layers both developing
/// after each bend; VDI Heat Atlas, Gnielinski).
fn nu_laminar(re: f64, pr: f64, d_l: f64) -> f64 {
    let gz = re * pr * d_l;
    let n2 = 1.615 * gz.cbrt();
    let n3 = (2.0 / (1.0 + 22.0 * pr)).powf(1.0 / 6.0) * gz.sqrt();
    (3.66f64.powi(3) + 0.7f64.powi(3) + (n2 - 0.7).powi(3) + n3.powi(3)).cbrt()
}

/// Turbulent Nusselt number, mean over `l` (Gnielinski with the Konakov
/// friction factor).
fn nu_turbulent(re: f64, pr: f64, d_l: f64) -> f64 {
    let f = (1.8 * re.log10() - 1.5).powi(-2);
    let e = f / 8.0;
    e * (re - 1000.0) * pr / (1.0 + 12.7 * e.sqrt() * (pr.cbrt().powi(2) - 1.0)) * (1.0 + d_l.cbrt().powi(2))
}

/// Mean Nusselt number of a tube of diameter / length ratio `d_l`, linearly
/// interpolated between Re 2300 and 4000 (Gnielinski 2013). `pr_ratio` is
/// Pr(fluid) / Pr(wall).
pub fn nusselt(re: f64, pr: f64, d_l: f64, pr_ratio: f64) -> f64 {
    let nu = if re <= RE_LAM {
        nu_laminar(re, pr, d_l)
    } else if re >= RE_TURB {
        nu_turbulent(re, pr, d_l)
    } else {
        let g = (re - RE_LAM) / (RE_TURB - RE_LAM);
        (1.0 - g) * nu_laminar(RE_LAM, pr, d_l) + g * nu_turbulent(RE_TURB, pr, d_l)
    };
    nu * pr_ratio.clamp(0.05, 20.0).powf(0.11)
}

/// Darcy friction factor (Churchill 1977, all regimes). `rel` is the
/// relative roughness.
pub fn friction(re: f64, rel: f64) -> f64 {
    let a = (2.457 * (1.0 / ((7.0 / re).powf(0.9) + 0.27 * rel)).ln()).powi(16);
    let b = (37530.0 / re).powi(16);
    8.0 * ((8.0 / re).powi(12) + (a + b).powf(-1.5)).powf(1.0 / 12.0)
}

/// Loss coefficient of the return bend joining two tubes whose axes are
/// `dist` apart: smooth 180° bend (Ito 1960), not below the friction of its
/// developed length. Beyond `pitch`, the extra distance is straight tube.
pub fn bend_loss(re: f64, rel: f64, d: f64, dist: f64, pitch: f64) -> f64 {
    let r = 0.5 * dist.min(1.05 * pitch);
    let straight = dist - 2.0 * r;
    let rd = (r / d).max(1.0);
    let alpha = 1.0 + 5.06 * rd.powf(-4.52);
    let k = 0.776 * alpha * rd.powf(0.84) * re.max(100.0).powf(-0.17);
    let f = friction(re, rel);
    k.max(f * PI * r / d) + f * straight / d
}

/// Entrance and exit losses of a circuit (header to tube, tube to header).
pub const K_HEADERS: f64 = 1.5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friction_limits() {
        assert!((friction(500.0, 0.0) / (64.0 / 500.0) - 1.0).abs() < 1e-3);
        // Moody chart: smooth tube at Re = 1e5, f = 0.0180.
        assert!((friction(1e5, 0.0) - 0.0180).abs() < 3e-4);
        // Pressure drop (f Re²) rises with the flow through the transition.
        let mut last = 0.0;
        for i in 0..400 {
            let re = 500.0 * 1.01f64.powi(i);
            let v = friction(re, 1e-4) * re * re;
            assert!(v > last);
            last = v;
        }
    }

    #[test]
    fn nusselt_limits() {
        // Long tube, laminar: 3.66.
        assert!((nusselt(100.0, 7.0, 1e-7, 1.0) - 3.66).abs() < 0.02);
        // Dittus-Boelter (n = 0.4) at Re = 5e4, Pr = 5 within 15 %.
        let db = 0.023 * 5e4f64.powf(0.8) * 5f64.powf(0.4);
        assert!((nusselt(5e4, 5.0, 1e-6, 1.0) / db - 1.0).abs() < 0.15);
        // Continuous at both ends of the transition.
        for re in [RE_LAM, RE_TURB] {
            let (a, b) = (nusselt(re - 1e-6, 9.0, 0.01, 1.0), nusselt(re + 1e-6, 9.0, 0.01, 1.0));
            assert!((a / b - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn bend_order_of_magnitude() {
        let k = bend_loss(2e4, 1e-4, 0.0117, 0.03175, 0.03175);
        assert!((0.2..0.6).contains(&k), "{k}");
        assert!(bend_loss(2e4, 1e-4, 0.0117, 0.3, 0.03175) > k);
    }
}
