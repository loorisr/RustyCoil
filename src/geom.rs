//! Coil geometry, circuits, areas and masses.
//!
//! Tubes are numbered from 1, row after row: tube = (row − 1)·n_tubes_row + i.
//! Air enters at row 1. Rows are staggered by half a pitch.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Fin pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FinType {
    Plain,
    #[default]
    Wavy,
    Slit,
    Louver,
}

impl FinType {
    pub fn label(self) -> &'static str {
        match self {
            FinType::Plain => "plain",
            FinType::Wavy => "wavy",
            FinType::Slit => "slit",
            FinType::Louver => "louver",
        }
    }
}

/// Coil description (JSON units: mm, W/(m K)).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Coil {
    /// Copper tube: outside diameter (mm), wall thickness (mm),
    /// conductivity, inside roughness (µm).
    pub tube_od_mm: f64,
    pub tube_wall_mm: f64,
    pub tube_k: f64,
    pub roughness_um: f64,
    /// Transverse pitch, across the air (mm).
    pub pt_mm: f64,
    /// Longitudinal pitch, along the air (mm).
    pub pl_mm: f64,
    /// Finned length of a tube (mm).
    pub length_mm: f64,
    pub n_rows: usize,
    pub n_tubes_row: usize,
    /// Aluminum fin.
    pub fin_type: FinType,
    pub fin_pitch_mm: f64,
    pub fin_thick_mm: f64,
    pub fin_k: f64,
    /// Wavy fin: wave height and projected half wavelength (mm).
    pub wave_height_mm: f64,
    pub wave_length_mm: f64,
    /// Slit fin: slit height and width (mm).
    pub slit_height_mm: f64,
    pub slit_width_mm: f64,
    /// Louver fin: louver height and major louver pitch (mm).
    pub louver_height_mm: f64,
    pub louver_pitch_mm: f64,
    /// Circuits in parallel between the two headers: tube numbers in the
    /// flow direction of the fluid. A tube in no circuit is a blank tube.
    pub circuits: Vec<Vec<usize>>,
}

impl Default for Coil {
    fn default() -> Self {
        Coil {
            tube_od_mm: 12.7,
            tube_wall_mm: 0.41,
            tube_k: 340.0,
            roughness_um: 1.5,
            pt_mm: 31.75,
            pl_mm: 27.5,
            length_mm: 1000.0,
            n_rows: 4,
            n_tubes_row: 20,
            fin_type: FinType::Wavy,
            fin_pitch_mm: 2.1,
            fin_thick_mm: 0.12,
            fin_k: 220.0,
            wave_height_mm: 1.18,
            wave_length_mm: 4.76,
            slit_height_mm: 0.99,
            slit_width_mm: 2.2,
            louver_height_mm: 1.4,
            louver_pitch_mm: 2.4,
            circuits: regular_circuits(4, 20, 10, true).unwrap_or_default(),
        }
    }
}

/// Densities for the masses (kg/m³).
const RHO_CU: f64 = 8940.0;
const RHO_AL: f64 = 2710.0;

/// Limits on the coil size, to keep the computing time bounded.
pub const MAX_ROWS: usize = 20;
pub const MAX_TUBES_ROW: usize = 120;

/// Regular circuiting.
///
/// * `nc` ≤ tubes per row: each circuit takes a group of neighboring tubes
///   and snakes from row to row;
/// * `nc` = k × tubes per row: k rows are fed, each circuit runs straight
///   through every k-th row.
///
/// `counterflow`: the fluid enters at the last row (air outlet side).
pub fn regular_circuits(nr: usize, nt: usize, nc: usize, counterflow: bool) -> Result<Vec<Vec<usize>>, String> {
    if nr == 0 || nt == 0 {
        return Err("the coil needs at least one row and one tube per row".into());
    }
    if nc == 0 || nc > nr * nt {
        return Err(format!("number of circuits between 1 and {} (tubes in the coil)", nr * nt));
    }
    // `k`: rank of the row in the fluid direction.
    let row = |k: usize| if counterflow { nr - 1 - k } else { k };
    if nc <= nt {
        return Ok((0..nc)
            .map(|c| {
                let (c0, c1) = (c * nt / nc, (c + 1) * nt / nc);
                (0..nr)
                    .flat_map(|k| {
                        let mut cols: Vec<usize> = (c0..c1).map(|i| row(k) * nt + i + 1).collect();
                        if k % 2 == 1 {
                            cols.reverse();
                        }
                        cols
                    })
                    .collect()
            })
            .collect());
    }
    if nc % nt != 0 {
        return Err(format!(
            "{nc} circuits: above {nt} (tubes per row), the number of circuits must be a multiple of {nt}"
        ));
    }
    let fed = nc / nt;
    Ok((0..nt)
        .flat_map(|i| (0..fed).map(move |j| (i, j)))
        .map(|(i, j)| (j..nr).step_by(fed).map(|k| row(k) * nt + i + 1).collect())
        .collect())
}

/// Air-side areas per meter of tube, for one tube and its full fin cell.
#[derive(Clone, Copy, Debug)]
pub struct Areas {
    /// Fin area of a nominal cell Pt × Pl (m²/m).
    pub fin: f64,
    /// Bare tube (collar) area between the fins (m²/m).
    pub tube: f64,
    /// Minimum free flow area (m²/m).
    pub free: f64,
}

/// Geometry in SI units, with the derived quantities.
#[derive(Clone, Debug)]
pub struct Geometry {
    pub coil: Coil,
    pub d_i: f64,
    pub d_o: f64,
    /// Collar diameter, Do + 2 tf (m).
    pub d_c: f64,
    pub pt: f64,
    pub pl: f64,
    pub length: f64,
    pub fp: f64,
    pub tf: f64,
    pub nr: usize,
    pub nt: usize,
    pub areas: Areas,
    /// Hydraulic diameter, 4·A_free·Pl/A_o (m).
    pub d_h: f64,
    /// Equivalent circular fin radius / collar radius (Schmidt).
    pub r_eq: f64,
    /// Relative roughness.
    pub rel_rough: f64,
}

impl Geometry {
    /// Checks the coil and computes the derived quantities.
    pub fn new(coil: &Coil) -> Result<Self, Vec<String>> {
        let errors = check(coil);
        if !errors.is_empty() {
            return Err(errors);
        }
        let c = coil.clone();
        let d_o = c.tube_od_mm * 1e-3;
        let tf = c.fin_thick_mm * 1e-3;
        let fp = c.fin_pitch_mm * 1e-3;
        let (pt, pl) = (c.pt_mm * 1e-3, c.pl_mm * 1e-3);
        let d_c = d_o + 2.0 * tf;
        let gap = 1.0 - tf / fp;
        // Developed length of the corrugation.
        let stretch = match c.fin_type {
            FinType::Wavy => (1.0 + (c.wave_height_mm / c.wave_length_mm).powi(2)).sqrt(),
            _ => 1.0,
        };
        let areas = Areas {
            fin: 2.0 * (pt * pl * stretch - PI / 4.0 * d_c * d_c) / fp,
            tube: PI * d_c * gap,
            free: (pt - d_c) * gap,
        };
        let x_m = 0.5 * pt;
        let x_l = 0.5 * (0.25 * pt * pt + pl * pl).sqrt();
        let r_eq = 1.27 * x_m / (0.5 * d_c) * (x_l / x_m - 0.3).max(0.05).sqrt();
        let d_i = d_o - 2.0 * c.tube_wall_mm * 1e-3;
        Ok(Geometry {
            d_i,
            d_o,
            d_c,
            pt,
            pl,
            length: c.length_mm * 1e-3,
            fp,
            tf,
            nr: c.n_rows,
            nt: c.n_tubes_row,
            d_h: 4.0 * areas.free * pl / (areas.fin + areas.tube),
            areas,
            r_eq,
            rel_rough: c.roughness_um * 1e-6 / d_i,
            coil: c,
        })
    }

    pub fn n_tubes(&self) -> usize {
        self.nr * self.nt
    }

    pub fn face_area(&self) -> f64 {
        self.nt as f64 * self.pt * self.length
    }

    /// Minimum free flow area of the coil (m²).
    pub fn free_area(&self) -> f64 {
        self.nt as f64 * self.areas.free * self.length
    }

    /// Height of the axis of tube `i` (0-based) of row `r`, in pitches from
    /// the edge of the fin pack: the holes start at Pt/4 on odd rows and
    /// 3Pt/4 on even ones.
    pub fn height(&self, r: usize, i: usize) -> f64 {
        i as f64 + if r % 2 == 0 { 0.25 } else { 0.75 }
    }

    /// Strip of fin pack belonging to tube `i` of row `r`: limits in pitches,
    /// half way to the neighboring tubes.
    pub fn strip(&self, r: usize, i: usize) -> (f64, f64) {
        let lo = if i == 0 { 0.0 } else { self.height(r, i) - 0.5 };
        let hi = if i + 1 == self.nt { self.nt as f64 } else { self.height(r, i) + 0.5 };
        (lo, hi)
    }

    /// Distance between the axes of two tubes (0-based numbers), in m.
    pub fn distance(&self, a: usize, b: usize) -> f64 {
        let (ra, rb) = (a / self.nt, b / self.nt);
        let dy = (self.height(ra, a % self.nt) - self.height(rb, b % self.nt)) * self.pt;
        let dx = (ra as f64 - rb as f64) * self.pl;
        dx.hypot(dy)
    }

    /// Fin area of the strip of a tube over its length (m²).
    pub fn fin_area(&self, width: f64) -> f64 {
        (self.areas.fin + 2.0 * (width - 1.0) * self.pt * self.pl / self.fp) * self.length
    }

    pub fn info(&self) -> Info {
        let n = self.n_tubes() as f64;
        let gross = n * self.length;
        let a_i = PI * self.d_i * gross;
        let a_o = (self.areas.fin + self.areas.tube) * gross;
        let lens: Vec<usize> = self.coil.circuits.iter().map(Vec::len).collect();
        let active: usize = lens.iter().sum();
        Info {
            face_area_m2: self.face_area(),
            height_mm: self.nt as f64 * self.pt * 1e3,
            depth_mm: self.nr as f64 * self.pl * 1e3,
            tube_id_mm: self.d_i * 1e3,
            area_air_m2: a_o,
            area_inside_m2: a_i,
            area_ratio: a_o / a_i,
            n_tubes: self.n_tubes(),
            n_blank: self.n_tubes() - active,
            n_circuits: lens.len(),
            min_tubes_circuit: lens.iter().copied().min().unwrap_or(0),
            max_tubes_circuit: lens.iter().copied().max().unwrap_or(0),
            fluid_volume_l: PI / 4.0 * self.d_i * self.d_i * self.length * active as f64 * 1e3,
            mass_copper_kg: PI / 4.0 * (self.d_o * self.d_o - self.d_i * self.d_i) * gross * RHO_CU,
            mass_fins_kg: 0.5 * self.areas.fin * gross * self.tf * RHO_AL,
        }
    }

    /// Remarks on the circuits that do not prevent the calculation.
    pub fn warnings(&self) -> Vec<String> {
        let mut w = Vec::new();
        let i = self.info();
        if i.n_blank > 0 {
            w.push(format!("{} blank tube(s), in no circuit: finned, but without fluid.", i.n_blank));
        }
        if i.min_tubes_circuit != i.max_tubes_circuit {
            w.push(format!(
                "Circuits of unequal length ({} to {} tubes): the flow is split so that all circuits have the same pressure drop.",
                i.min_tubes_circuit, i.max_tubes_circuit
            ));
        }
        let odd = self.coil.circuits.iter().filter(|c| c.len() % 2 == 1).count();
        if odd == i.n_circuits {
            w.push("Odd number of tubes per circuit: the outlet header is on the end opposite to the inlet header.".into());
        } else if odd > 0 {
            w.push(format!("{odd} circuit(s) with an odd number of tubes: they end on the side opposite to the others."));
        }
        w
    }
}

/// Derived quantities shown by the interface.
#[derive(Clone, Debug, Serialize)]
pub struct Info {
    pub face_area_m2: f64,
    pub height_mm: f64,
    pub depth_mm: f64,
    pub tube_id_mm: f64,
    pub area_air_m2: f64,
    pub area_inside_m2: f64,
    pub area_ratio: f64,
    pub n_tubes: usize,
    pub n_blank: usize,
    pub n_circuits: usize,
    pub min_tubes_circuit: usize,
    pub max_tubes_circuit: usize,
    /// Fluid in the finned length of the tubes (l).
    pub fluid_volume_l: f64,
    /// Finned length only, without bends, headers and casing.
    pub mass_copper_kg: f64,
    pub mass_fins_kg: f64,
}

fn check(c: &Coil) -> Vec<String> {
    let mut e = Vec::new();
    let mut pos = |v: f64, name: &str| {
        if !(v.is_finite() && v > 0.0) {
            e.push(format!("{name} must be > 0"));
        }
    };
    pos(c.tube_od_mm, "tube outside diameter");
    pos(c.tube_wall_mm, "tube wall thickness");
    pos(c.tube_k, "tube conductivity");
    pos(c.pt_mm, "transverse pitch");
    pos(c.pl_mm, "row pitch");
    pos(c.length_mm, "finned length");
    pos(c.fin_pitch_mm, "fin pitch");
    pos(c.fin_thick_mm, "fin thickness");
    pos(c.fin_k, "fin conductivity");
    match c.fin_type {
        FinType::Plain => {}
        FinType::Wavy => {
            pos(c.wave_height_mm, "wave height");
            pos(c.wave_length_mm, "wave half length");
        }
        FinType::Slit => {
            pos(c.slit_height_mm, "slit height");
            pos(c.slit_width_mm, "slit width");
        }
        FinType::Louver => {
            pos(c.louver_height_mm, "louver height");
            pos(c.louver_pitch_mm, "louver pitch");
        }
    }
    if !(c.roughness_um.is_finite() && c.roughness_um >= 0.0) {
        e.push("tube roughness must be ≥ 0".into());
    }
    if c.n_rows == 0 || c.n_rows > MAX_ROWS {
        e.push(format!("number of rows between 1 and {MAX_ROWS}"));
    }
    if c.n_tubes_row == 0 || c.n_tubes_row > MAX_TUBES_ROW {
        e.push(format!("tubes per row between 1 and {MAX_TUBES_ROW}"));
    }
    if !e.is_empty() {
        return e;
    }
    if c.tube_od_mm - 2.0 * c.tube_wall_mm < 1.0 {
        e.push(format!(
            "inside diameter {:.2} mm: the tube wall is too thick",
            c.tube_od_mm - 2.0 * c.tube_wall_mm
        ));
    }
    let dc = c.tube_od_mm + 2.0 * c.fin_thick_mm;
    if c.pt_mm <= dc || (0.5 * c.pt_mm).hypot(c.pl_mm) <= dc {
        e.push(format!("tubes overlap: collar diameter {dc:.2} mm against the tube pitches"));
    }
    if c.fin_pitch_mm <= c.fin_thick_mm {
        e.push("fin pitch must be larger than the fin thickness".into());
    }
    let n = c.n_rows * c.n_tubes_row;
    let mut seen = vec![false; n];
    if c.circuits.is_empty() {
        e.push("the coil has no circuit".into());
    }
    for (k, circuit) in c.circuits.iter().enumerate() {
        if circuit.is_empty() {
            e.push(format!("circuit {} is empty", k + 1));
        }
        for &t in circuit {
            if t == 0 || t > n {
                e.push(format!("circuit {}: tube {t} is outside the coil (1 to {n})", k + 1));
            } else if std::mem::replace(&mut seen[t - 1], true) {
                e.push(format!("circuit {}: tube {t} is used twice", k + 1));
            }
        }
    }
    e.truncate(12);
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regular_circuits_cover_the_coil_once() {
        for (nr, nt, nc) in [(4, 20, 10), (4, 20, 20), (4, 20, 40), (3, 10, 4), (6, 12, 24), (1, 8, 2), (4, 20, 80)] {
            for cf in [true, false] {
                let c = regular_circuits(nr, nt, nc, cf).unwrap();
                assert_eq!(c.len(), nc);
                let mut all: Vec<usize> = c.concat();
                all.sort_unstable();
                assert_eq!(all, (1..=nr * nt).collect::<Vec<_>>());
                if nc <= nt {
                    let row = if cf { nr - 1 } else { 0 };
                    assert!(c.iter().all(|x| (x[0] - 1) / nt == row));
                }
            }
        }
        assert!(regular_circuits(4, 20, 30, true).is_err());
        assert_eq!(regular_circuits(2, 4, 2, true).unwrap(), vec![vec![5, 6, 2, 1], vec![7, 8, 4, 3]]);
    }

    #[test]
    fn strips_tile_the_face() {
        let g = Geometry::new(&Coil::default()).unwrap();
        for r in 0..g.nr {
            let mut y = 0.0;
            for i in 0..g.nt {
                let (lo, hi) = g.strip(r, i);
                assert!((lo - y).abs() < 1e-12 && hi > lo);
                y = hi;
            }
            assert_eq!(y, g.nt as f64);
        }
        // The strips of a row add up to the nominal fin area.
        let sum: f64 = (0..g.nt).map(|i| g.strip(1, i)).map(|(a, b)| g.fin_area(b - a)).sum();
        assert!((sum / (g.areas.fin * g.length * g.nt as f64) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn bad_coils_are_rejected() {
        let bad = |f: &dyn Fn(&mut Coil)| {
            let mut c = Coil::default();
            f(&mut c);
            Geometry::new(&c).is_err()
        };
        assert!(bad(&|c| c.tube_wall_mm = 6.2));
        assert!(bad(&|c| c.tube_od_mm = f64::NAN));
        assert!(bad(&|c| c.pt_mm = 12.0));
        assert!(bad(&|c| c.circuits[0].push(1)));
        assert!(bad(&|c| c.circuits[0].push(81)));
        assert!(bad(&|c| c.circuits.clear()));
        assert!(!bad(&|c| {
            c.circuits[0].pop();
        }));
    }
}
