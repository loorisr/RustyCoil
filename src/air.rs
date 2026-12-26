//! Moist air. Temperatures in °C, pressures in Pa, enthalpies in J per kg of
//! dry air (0 °C dry air and liquid water as references).

use crate::T0;

/// Gas constant of dry air (J/(kg K)).
pub const R_DA: f64 = 287.042;
/// Specific heats of dry air and of water vapor (J/(kg K)).
pub const CP_DA: f64 = 1006.0;
pub const CP_V: f64 = 1860.0;
/// Enthalpy of vaporization at 0 °C (J/kg).
pub const H_FG0: f64 = 2_501_000.0;
/// Specific heat of liquid water, for the condensate (J/(kg K)).
pub const CP_W: f64 = 4186.0;
/// Ratio of the molar masses of water and dry air.
const EPS: f64 = 0.621945;

/// Saturation pressure over water, or over ice below 0 °C (Hyland and
/// Wexler, ASHRAE Handbook).
pub fn p_sat(t: f64) -> f64 {
    let tk = t + T0;
    let ln = if t >= 0.0 {
        -5.800_220_6e3 / tk + 1.391_499_3 - 4.864_023_9e-2 * tk + 4.176_476_8e-5 * tk * tk
            - 1.445_209_3e-8 * tk * tk * tk
            + 6.545_967_3 * tk.ln()
    } else {
        -5.674_535_9e3 / tk + 6.392_524_7 - 9.677_843e-3 * tk
            + 6.221_570_1e-7 * tk * tk
            + 2.074_782_5e-9 * tk.powi(3)
            - 9.484_024e-13 * tk.powi(4)
            + 4.163_501_9 * tk.ln()
    };
    ln.exp()
}

/// d(ln p_sat)/dT.
fn dln_p_sat(t: f64) -> f64 {
    let tk = t + T0;
    if t >= 0.0 {
        5.800_220_6e3 / (tk * tk) - 4.864_023_9e-2 + 2.0 * 4.176_476_8e-5 * tk
            - 3.0 * 1.445_209_3e-8 * tk * tk
            + 6.545_967_3 / tk
    } else {
        5.674_535_9e3 / (tk * tk) - 9.677_843e-3
            + 2.0 * 6.221_570_1e-7 * tk
            + 3.0 * 2.074_782_5e-9 * tk * tk
            - 4.0 * 9.484_024e-13 * tk.powi(3)
            + 4.163_501_9 / tk
    }
}

/// Enhancement factor of the saturation pressure in air (Buck).
fn enhancement(p: f64) -> f64 {
    let hpa = p / 100.0;
    1.0016 + 3.15e-6 * hpa - 0.074 / hpa
}

/// Moist air at a fixed total pressure.
#[derive(Clone, Copy, Debug)]
pub struct Air {
    pub p: f64,
    f: f64,
}

impl Air {
    pub fn new(p: f64) -> Self {
        Air { p, f: enhancement(p) }
    }

    /// Humidity ratio at saturation (kg/kg dry air).
    pub fn w_sat(&self, t: f64) -> f64 {
        let pv = (self.f * p_sat(t)).min(0.9 * self.p);
        EPS * pv / (self.p - pv)
    }

    /// Saturated-air enthalpy and its slope dh/dT.
    pub fn h_sat(&self, t: f64) -> (f64, f64) {
        let pv = (self.f * p_sat(t)).min(0.9 * self.p);
        let w = EPS * pv / (self.p - pv);
        let dw = w * self.p / (self.p - pv) * dln_p_sat(t);
        (enthalpy(t, w), CP_DA + w * CP_V + dw * (H_FG0 + CP_V * t))
    }

    /// Temperature of saturated air of enthalpy `h`, from the guess `t`.
    pub fn t_sat_of_h(&self, h: f64, t: f64) -> f64 {
        let mut t = t.clamp(-60.0, 80.0);
        for _ in 0..40 {
            let (hs, d) = self.h_sat(t);
            let dt = ((h - hs) / d).clamp(-15.0, 15.0);
            t = (t + dt).clamp(-90.0, 90.0);
            if dt.abs() < 1e-10 {
                break;
            }
        }
        t
    }

    /// Humidity ratio from the relative humidity (0 to 1).
    pub fn w_of_rh(&self, t: f64, rh: f64) -> f64 {
        let pv = rh * self.f * p_sat(t);
        EPS * pv / (self.p - pv)
    }

    /// Relative humidity (0 to 1).
    pub fn rh(&self, t: f64, w: f64) -> f64 {
        let pv = self.p * w / (EPS + w);
        pv / (self.f * p_sat(t))
    }

    /// Dew point (frost point below 0 °C).
    pub fn t_dew(&self, w: f64) -> f64 {
        if w <= 1e-9 {
            return -90.0;
        }
        let target = (self.p * w / (EPS + w) / self.f).ln();
        let mut t = 10.0;
        for _ in 0..60 {
            let dt = ((target - p_sat(t).ln()) / dln_p_sat(t)).clamp(-20.0, 20.0);
            t = (t + dt).clamp(-90.0, 99.0);
            if dt.abs() < 1e-10 {
                break;
            }
        }
        t
    }

    /// Thermodynamic wet-bulb temperature.
    pub fn t_wet(&self, t: f64, w: f64) -> f64 {
        let h = enthalpy(t, w);
        let (mut lo, mut hi) = (self.t_dew(w).min(t), t);
        for _ in 0..60 {
            let m = 0.5 * (lo + hi);
            let ws = self.w_sat(m);
            let hl = if m >= 0.0 { CP_W * m } else { -333_400.0 + 2100.0 * m };
            if enthalpy(m, ws) - (ws - w) * hl > h {
                hi = m;
            } else {
                lo = m;
            }
        }
        0.5 * (lo + hi)
    }

    /// Volume of moist air per kg of dry air (m³/kg).
    pub fn v_da(&self, t: f64, w: f64) -> f64 {
        R_DA * (t + T0) * (1.0 + w / EPS) / self.p
    }

    /// Density of moist air (kg/m³).
    pub fn rho(&self, t: f64, w: f64) -> f64 {
        (1.0 + w) / self.v_da(t, w)
    }
}

/// Enthalpy (J/kg dry air).
pub fn enthalpy(t: f64, w: f64) -> f64 {
    CP_DA * t + w * (H_FG0 + CP_V * t)
}

/// Temperature from enthalpy and humidity ratio.
pub fn t_of_h(h: f64, w: f64) -> f64 {
    (h - w * H_FG0) / (CP_DA + w * CP_V)
}

/// Specific heat per kg of dry air.
pub fn cp_moist(w: f64) -> f64 {
    CP_DA + w * CP_V
}

/// Dynamic viscosity (Sutherland, Pa s).
pub fn viscosity(t: f64) -> f64 {
    let tk = t + T0;
    1.458e-6 * tk * tk.sqrt() / (tk + 110.4)
}

/// Thermal conductivity (W/(m K)).
pub fn conductivity(t: f64) -> f64 {
    0.02436 + 7.4e-5 * t
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference values: CoolProp `HAPropsSI` at 101325 Pa
    /// (t, rh, w, h, dew point, wet bulb, density of moist air).
    const REF: [[f64; 7]; 5] = [
        [27.0, 0.47, 0.010512, 53969.0, 14.739, 19.005, 1.16909],
        [35.0, 0.40, 0.014200, 71638.0, 19.391, 23.930, 1.13621],
        [12.0, 0.95, 0.0083234, 33061.0, 11.225, 11.552, 1.23236],
        [0.0, 0.80, 0.0030283, 7571.0, -2.683, -1.158, 1.29074],
        [-10.0, 0.90, 0.0014452, -6470.0, -11.182, -10.324, 1.34125],
    ];

    #[test]
    fn matches_coolprop() {
        let a = Air::new(101325.0);
        for [t, rh, w, h, td, tw, rho] in REF {
            let w1 = a.w_of_rh(t, rh);
            assert!((w1 / w - 1.0).abs() < 1.5e-3, "w at {t}: {w1} vs {w}");
            assert!((enthalpy(t, w1) - h).abs() < 80.0, "h at {t}: {}", enthalpy(t, w1));
            assert!((a.t_dew(w1) - td).abs() < 0.02, "dew at {t}: {}", a.t_dew(w1));
            assert!((a.t_wet(t, w1) - tw).abs() < 0.05, "wet bulb at {t}: {}", a.t_wet(t, w1));
            assert!((a.rho(t, w1) / rho - 1.0).abs() < 1e-3);
            assert!((a.rh(t, w1) - rh).abs() < 1e-12);
        }
        assert!((viscosity(27.0) / 1.8448e-5 - 1.0).abs() < 3e-3);
        assert!((conductivity(27.0) / 0.026376 - 1.0).abs() < 3e-3);
    }

    #[test]
    fn saturation_slope_and_inverse() {
        let a = Air::new(95000.0);
        for t in [-20.0, -3.0, 4.0, 15.0, 33.0] {
            let (h, d) = a.h_sat(t);
            let e = 1e-4;
            let num = (a.h_sat(t + e).0 - a.h_sat(t - e).0) / (2.0 * e);
            assert!((num / d - 1.0).abs() < 1e-6);
            assert!((a.t_sat_of_h(h, 10.0) - t).abs() < 1e-8);
        }
    }
}
