//! Liquid properties: water, MEG and MPG solutions.
//!
//! The polynomials are least-squares fits of CoolProp 8.1:
//! * water: IAPWS-95 at 1 MPa, 0 to 150 °C (max. deviation 0.02 %);
//! * MEG / MPG: `INCOMP::MEG` and `INCOMP::MPG` (Melinder 2010), 5 to 60 %
//!   by mass, freezing point to 100 °C (max. deviation 0.06 % on density,
//!   0.26 % on specific heat, 0.09 % on conductivity, 0.9 % on viscosity).
//!
//! Temperatures in °C, SI units otherwise.

use serde::{Deserialize, Serialize};

/// Fluid circulating in the tubes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FluidKind {
    #[default]
    Water,
    /// Ethylene glycol solution.
    Meg,
    /// Propylene glycol solution.
    Mpg,
}

/// Meaning of the glycol percentage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum GlycolBasis {
    #[default]
    Mass,
    Volume,
}

/// Properties at one temperature.
#[derive(Clone, Copy, Debug)]
pub struct Props {
    /// Density (kg/m³).
    pub rho: f64,
    /// Specific heat (J/(kg K)).
    pub cp: f64,
    /// Thermal conductivity (W/(m K)).
    pub k: f64,
    /// Dynamic viscosity (Pa s).
    pub mu: f64,
}

impl Props {
    pub fn prandtl(&self) -> f64 {
        self.mu * self.cp / self.k
    }
}

/// Fluid at a fixed concentration: the glycol polynomials are reduced once
/// to polynomials of the temperature.
#[derive(Clone, Debug)]
pub struct Fluid {
    pub kind: FluidKind,
    /// Glycol mass fraction (0 for water).
    pub x: f64,
    /// Freezing point (°C).
    pub t_freeze: f64,
    /// Highest temperature of the property fits (°C).
    pub t_max: f64,
    t_ref: f64,
    t_scale: f64,
    rho: [f64; 9],
    cp: [f64; 9],
    k: [f64; 9],
    ln_mu: [f64; 9],
}

type Poly2 = [[f64; 4]; 6];

/// Glycol fits: variables (T − 30)/70 (rows) and (x − 0.3)/0.3 (columns).
struct Glycol {
    freeze: [f64; 6],
    rho: Poly2,
    cp: Poly2,
    k: Poly2,
    ln_mu: Poly2,
}

fn horner(c: &[f64], u: f64) -> f64 {
    c.iter().rev().fold(0.0, |s, a| s * u + a)
}

/// Densities of the pure liquids at 20 °C (kg/m³), for the volume basis.
const RHO_WATER_20: f64 = 998.2;
const RHO_MEG_20: f64 = 1113.0;
const RHO_MPG_20: f64 = 1036.0;

/// Lowest and highest glycol mass fractions of the fits.
pub const X_MIN: f64 = 0.05;
pub const X_MAX: f64 = 0.60;

/// Mass fraction from a percentage by volume (volumes of the pure liquids at
/// 20 °C before mixing).
pub fn mass_fraction_from_volume(kind: FluidKind, vol_pct: f64) -> f64 {
    let rho_g = match kind {
        FluidKind::Water => return 0.0,
        FluidKind::Meg => RHO_MEG_20,
        FluidKind::Mpg => RHO_MPG_20,
    };
    let v = vol_pct / 100.0;
    v * rho_g / (v * rho_g + (1.0 - v) * RHO_WATER_20)
}

impl Fluid {
    /// `pct` is ignored for water.
    pub fn new(kind: FluidKind, pct: f64, basis: GlycolBasis) -> Result<Self, String> {
        if kind == FluidKind::Water {
            return Ok(Fluid {
                kind,
                x: 0.0,
                t_freeze: 0.0,
                t_max: 150.0,
                t_ref: 75.0,
                t_scale: 75.0,
                rho: pad(&WATER_RHO),
                cp: pad(&WATER_CP),
                k: pad(&WATER_K),
                ln_mu: pad(&WATER_LN_MU),
            });
        }
        if !(pct > 0.0 && pct < 100.0) {
            return Err("glycol concentration must be between 0 and 100 %".into());
        }
        let x = match basis {
            GlycolBasis::Mass => pct / 100.0,
            GlycolBasis::Volume => mass_fraction_from_volume(kind, pct),
        };
        if !(X_MIN - 1e-9..=X_MAX + 1e-9).contains(&x) {
            return Err(format!(
                "glycol concentration {:.1} % by mass outside the property range ({:.0} to {:.0} %)",
                x * 100.0,
                X_MIN * 100.0,
                X_MAX * 100.0
            ));
        }
        let g = if kind == FluidKind::Meg { &MEG } else { &MPG };
        let z = (x - 0.3) / 0.3;
        let reduce = |p: &Poly2| {
            let mut c = [0.0; 9];
            for (ci, row) in c.iter_mut().zip(p) {
                *ci = horner(row, z);
            }
            c
        };
        Ok(Fluid {
            kind,
            x,
            t_freeze: horner(&g.freeze, z),
            t_max: 100.0,
            t_ref: 30.0,
            t_scale: 70.0,
            rho: reduce(&g.rho),
            cp: reduce(&g.cp),
            k: reduce(&g.k),
            ln_mu: reduce(&g.ln_mu),
        })
    }

    /// Properties at `t` (°C), taken at the nearest limit outside the range.
    pub fn props(&self, t: f64) -> Props {
        let u = (t.clamp(self.t_freeze, self.t_max) - self.t_ref) / self.t_scale;
        Props {
            rho: horner(&self.rho, u),
            cp: horner(&self.cp, u),
            k: horner(&self.k, u),
            mu: horner(&self.ln_mu, u).exp(),
        }
    }

    pub fn label(&self) -> String {
        match self.kind {
            FluidKind::Water => "Water".into(),
            FluidKind::Meg => format!("MEG {:.1} % by mass", self.x * 100.0),
            FluidKind::Mpg => format!("MPG {:.1} % by mass", self.x * 100.0),
        }
    }
}

fn pad(c: &[f64]) -> [f64; 9] {
    let mut o = [0.0; 9];
    o[..c.len()].copy_from_slice(c);
    o
}

const WATER_RHO: [f64; 7] = [975.2430062, -44.74906051, -14.66291589, 2.335260018, -1.233448124, 0.9039436179, -0.5398223503];
const WATER_CP: [f64; 8] = [4191.214997, 50.15621416, 46.57082519, 13.04201345, 4.617750236, -7.532420488, 17.62073709, -10.40428993];
const WATER_K: [f64; 7] = [0.6640453325, 0.05444201569, -0.04167542302, 0.004430637502, -0.0008132331, 0.003578825804, -0.002682284328];
const WATER_LN_MU: [f64; 9] = [-7.881528227, -0.9800040694, 0.3414195392, -0.1224766184, 0.05283411747, -0.02268927952, 0.01235584001, -0.01565221095, 0.008355235573];

const MEG: Glycol = Glycol {
    freeze: [-14.57577786, -23.56747455, -11.83549023, -2.060827536, 0.8109530946, 0.027702],
    rho: [
        [1033.740959, 39.56905962, -0.3641114539, -1.909567809],
        [-32.19117111, -14.30047908, 2.054982185, 0.9756070118],
        [-13.4321577, 6.529839436, -2.040938431, -0.4273538203],
        [1.634463654, 0.178199152, 1.435193734, 0.0],
        [0.0003262341737, -0.01707659101, 0.0, 0.0],
        [-0.006495657059, 0.0, 0.0, 0.0],
    ],
    cp: [
        [3746.488133, -533.3080294, -84.60540313, 32.58086527],
        [201.2961985, 225.8917368, 4.1685054, -9.198044009],
        [-20.52749891, -65.26598711, 24.79186432, -16.80254822],
        [-4.856596924, 3.556203216, -22.36045158, 0.0],
        [0.07146688253, -0.1845206312, 0.0, 0.0],
        [-0.01671844651, 0.0, 0.0, 0.0],
    ],
    k: [
        [0.4741478004, -0.1287265703, 0.01466911178, 0.001441630069],
        [0.06341493339, -0.03239327394, 0.00639880707, -0.004069884322],
        [-0.005627484073, 0.01695501281, -0.01619032973, 0.004570598191],
        [-0.000899389178, -0.001269312314, 0.0007233056754, 0.0],
        [-1.783829985e-05, 3.117812323e-05, 0.0, 0.0],
        [6.249798688e-06, 0.0, 0.0, 0.0],
    ],
    ln_mu: [
        [-6.415252175, 0.7537938399, 0.01791546645, 0.003129726825],
        [-1.821875064, -0.2586553528, 0.07279756901, 0.005288458575],
        [0.8879085555, 0.1647439104, 0.05666947132, 0.05246409561],
        [-0.258831521, -0.1570238488, -0.1990766705, 0.0],
        [0.0001889823551, -0.0002146183521, 0.0, 0.0],
        [1.447759828e-06, 0.0, 0.0, 0.0],
    ],
};

const MPG: Glycol = Glycol {
    freeze: [-12.78910406, -19.44149984, -9.421748241, -5.903282867, -2.803006681, 0.355995],
    rho: [
        [1018.946317, 23.67629951, -2.672441464, -3.990242427],
        [-36.26046734, -20.39666441, 0.5566618147, 5.114860268],
        [-13.7974382, 8.315148578, -1.818939734, -0.8433151162],
        [4.689377455, -1.422998155, 0.981031664, 0.0],
        [-0.01243690122, 0.01599210423, 0.0, 0.0],
        [-0.005172423392, 0.0, 0.0, 0.0],
    ],
    cp: [
        [3881.150674, -389.7335908, -112.7168482, 1.867231696],
        [188.283897, 119.698615, -26.60791133, 36.88851037],
        [-5.554473457, -24.43917908, 48.13937829, -14.68304389],
        [-3.830795001, 17.23516274, -15.10147806, 0.0],
        [-0.1740823502, -0.1258644838, 0.0, 0.0],
        [-0.1060486934, 0.0, 0.0, 0.0],
    ],
    k: [
        [0.4525210841, -0.1433684059, 0.01811497652, -0.001840593059],
        [0.05661629055, -0.03642215818, 0.01041885881, -0.006141983877],
        [0.000118455382, 0.01366935863, -0.02142076794, 0.00913350415],
        [-0.002037276662, 0.001414716189, 0.002983193491, 0.0],
        [-1.705501823e-05, 1.686447297e-05, 0.0, 0.0],
        [-7.574316278e-06, 0.0, 0.0, 0.0],
    ],
    ln_mu: [
        [-6.163334435, 1.013499571, 0.04501683875, -0.02794890803],
        [-2.210606015, -0.8883573422, 0.00474548662, 0.2188571468],
        [1.277992688, 0.6598876065, -0.05571331046, -0.2064522824],
        [-0.4751811354, -0.1908946452, -0.01347876686, 0.0],
        [-0.0002396951533, 0.0003178491747, 0.0, 0.0],
        [-7.641787544e-05, 0.0, 0.0, 0.0],
    ],
};

#[cfg(test)]
mod tests {
    use super::*;

    fn check(f: &Fluid, t: f64, r: [f64; 4], tol: f64) {
        let p = f.props(t);
        for (a, b) in [p.rho, p.cp, p.k, p.mu].iter().zip(r) {
            assert!((a / b - 1.0).abs() < tol, "{} at {t}: {a} vs {b}", f.label());
        }
    }

    #[test]
    fn water_matches_coolprop() {
        let w = Fluid::new(FluidKind::Water, 0.0, GlycolBasis::Mass).unwrap();
        check(&w, 5.0, [1000.41, 4201.19, 0.568423, 0.00151689], 2e-4);
        check(&w, 20.0, [998.618, 4181.25, 0.598541, 0.00100132], 2e-4);
        check(&w, 60.0, [983.589, 4182.96, 0.65147, 0.000466251], 2e-4);
        check(&w, 140.0, [926.481, 4280.69, 0.682944, 0.000196808], 2e-4);
    }

    #[test]
    fn glycols_match_coolprop() {
        let f = |k, c| Fluid::new(k, c, GlycolBasis::Mass).unwrap();
        check(&f(FluidKind::Meg, 30.0), -5.0, [1046.31, 3642.65, 0.441062, 0.00525412], 5e-3);
        check(&f(FluidKind::Meg, 30.0), 10.0, [1041.81, 3688.51, 0.455508, 0.002983], 5e-3);
        check(&f(FluidKind::Meg, 50.0), 60.0, [1040.49, 3503.15, 0.413786, 0.00137492], 5e-3);
        check(&f(FluidKind::Mpg, 30.0), 5.0, [1029.89, 3816.29, 0.432416, 0.00556938], 1e-2);
        check(&f(FluidKind::Mpg, 40.0), -10.0, [1046.4, 3608.6, 0.381887, 0.0222414], 1e-2);
        check(&f(FluidKind::Mpg, 25.0), 80.0, [985.43, 4060.66, 0.519632, 0.000628013], 1e-2);
    }

    #[test]
    fn freezing_points() {
        let f = |k, c| Fluid::new(k, c, GlycolBasis::Mass).unwrap().t_freeze;
        assert!((f(FluidKind::Meg, 30.0) + 14.58).abs() < 0.02);
        assert!((f(FluidKind::Meg, 50.0) + 35.99).abs() < 0.02);
        assert!((f(FluidKind::Mpg, 40.0) + 20.57).abs() < 0.02);
    }

    #[test]
    fn volume_basis() {
        // 30 % MEG by volume is about 32 % by mass.
        let f = Fluid::new(FluidKind::Meg, 30.0, GlycolBasis::Volume).unwrap();
        assert!((f.x - 0.3233).abs() < 1e-3);
        assert!(Fluid::new(FluidKind::Meg, 70.0, GlycolBasis::Mass).is_err());
        assert!(Fluid::new(FluidKind::Mpg, 2.0, GlycolBasis::Mass).is_err());
    }
}
