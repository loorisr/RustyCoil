//! Command line: rates the operating point of a JSON file, or sizes a coil.

use rustycoil::rating::{self, Output, Request};
use rustycoil::sizing::{self, SizeOutput, SizeRequest};
use std::io::Read;
use std::process::ExitCode;

const USAGE: &str = "usage: rustycoil <case.json | -> [--json]          rates an operating point
       rustycoil --size <sizing.json | -> [--json]  searches the coils for a capacity
       rustycoil [--size] --template                prints the default input

The input has the fields of the template; those left out keep their default.
--json prints the full result.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match real_main(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn real_main(args: &[String]) -> Result<(), String> {
    let (mut json, mut size, mut template) = (false, false, false);
    let mut file = None;
    for a in args {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--template" => template = true,
            "--size" => size = true,
            "--json" => json = true,
            s if s.starts_with("--") => return Err(format!("unknown option {s}\n{USAGE}")),
            s if file.is_none() => file = Some(s.to_string()),
            _ => return Err(USAGE.into()),
        }
    }
    fn pretty(v: &impl serde::Serialize) -> Result<String, String> {
        serde_json::to_string_pretty(v).map_err(|e| e.to_string())
    }
    if template {
        println!("{}", if size { pretty(&SizeRequest::default())? } else { pretty(&Request::default())? });
        return Ok(());
    }
    let file = file.ok_or(USAGE)?;
    let text = if file == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map_err(|e| e.to_string())?;
        s
    } else {
        std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?
    };
    if size {
        let r: SizeRequest = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        let o = sizing::size(&r)?;
        if json {
            println!("{}", pretty(&o)?);
        } else {
            print_designs(&o);
        }
        return Ok(());
    }
    let r: Request = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
    let o = rating::run(&r)?;
    if json {
        println!("{}", pretty(&o)?);
    } else {
        print_summary(&r, &o);
    }
    Ok(())
}

fn print_designs(o: &SizeOutput) {
    println!("Fluid flow {:.3} m3/h, {} solution(s), from the lightest\n", o.fluid_flow_m3h, o.designs.len());
    println!("  rows tubes  fins length circuits     Q  dp air dp fluid  fluid   face  copper   fins");
    println!("         /row    mm     mm x tubes     kW      Pa      kPa    m/s    m/s      kg     kg");
    for d in &o.designs {
        println!(
            "  {:>4} {:>5} {:5.2} {:6.0} {:>8} {:6.2} {:7.1} {:8.2} {:6.2} {:6.2} {:7.1} {:6.1}",
            d.n_rows, d.n_tubes_row, d.fin_pitch_mm, d.length_mm, format!("{}x{}", d.n_circuits, d.tubes_circuit),
            d.q_w / 1e3, d.air_dp_pa, d.fluid_dp_kpa, d.fluid_v_ms, d.face_velocity_ms, d.mass_copper_kg, d.mass_fins_kg
        );
    }
    if !o.rejected.is_empty() {
        println!("\nNo solution:");
    }
    for x in &o.rejected {
        println!("  {:>4} {:>5} {:5.2}  {}", x.n_rows, x.n_tubes_row, x.fin_pitch_mm, x.reason);
    }
}

fn print_summary(r: &Request, o: &Output) {
    let c = &r.coil;
    println!(
        "Coil       {} rows x {} tubes x {:.0} mm, tube {} x {} mm, {} fin {} mm, {} circuits, {} segments per tube",
        c.n_rows, c.n_tubes_row, c.length_mm, c.tube_od_mm, c.tube_wall_mm, c.fin_type.label(), c.fin_pitch_mm,
        o.info.n_circuits, r.n_segments
    );
    println!(
        "Capacity   {:.3} kW ({}), sensible {:.3} kW, latent {:.3} kW, SHR {:.3}",
        o.q_w / 1e3, o.duty, o.q_sens_w / 1e3, o.q_lat_w / 1e3, o.shr
    );
    println!(
        "Air        {:.2} C {:.1} % -> {:.2} C {:.1} %, face velocity {:.2} m/s, dp {:.1} Pa (dry coil {:.1} Pa), condensate {:.2} kg/h",
        r.air_t_c, r.air_rh_pct, o.air_t_out_c, o.air_rh_out_pct, o.face_velocity_ms, o.air_dp_pa,
        o.air_dp_dry_pa, o.condensate_kgh
    );
    println!(
        "Fluid      {}, {:.2} -> {:.2} C, {:.3} m3/h ({:.4} kg/s), {:.2} m/s, Re {:.0} to {:.0}, dp {:.2} kPa",
        o.fluid, o.fluid_t_in_c, o.fluid_t_out_c, o.fluid_flow_m3h, o.fluid_m_kgs, o.fluid_v_ms, o.fluid_re_min,
        o.fluid_re_max, o.fluid_dp_kpa
    );
    println!(
        "h          air {:.1} W/m2K (fin efficiency {:.3}), fluid {:.0} W/m2K",
        o.h_air, o.fin_efficiency, o.h_fluid
    );
    println!("\n  Row  T in    T out   RH out      Q      Qs      Ql    wet   dp air");
    println!("        C       C        %       W       W       W      -      Pa");
    for w in &o.rows {
        println!(
            "  {:>3} {:7.2} {:7.2} {:7.1} {:7.0} {:7.0} {:7.0} {:6.2} {:7.1}",
            w.row, w.t_in_c, w.t_out_c, w.rh_out_pct, w.q_w, w.q_sens_w, w.q_lat_w, w.wet_fraction, w.dp_pa
        );
    }
    if !o.messages.is_empty() {
        println!();
    }
    for m in &o.messages {
        println!("! {m}");
    }
}
