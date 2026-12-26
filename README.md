# RustyCoil

Performance of finned coils: air on the fins, water or a glycol solution
(MEG, MPG) in copper tubes. The coil is solved **tube by tube, each tube cut
into an adjustable number of segments**. Rust engine, command line, and web
interface running in the browser through WebAssembly.

- Heating and cooling; dry air, humid air without condensation, partly or
  fully wet coil. Each segment is dry or wet on its own.
- Capacity (sensible, latent), outlet states, condensate, and pressure drops of
  the air (dry or wet surface) and of the fluid (tubes, bends, circuit ends).
- Copper tubes: outside diameter, wall thickness, conductivity, roughness.
- Aluminum fins: plain, wavy, slit or louver; pitch, thickness, dimensions of
  the pattern.
- Free circuiting: tube order, number and length of the circuits, blank tubes.
  The flow is split so that all circuits have the same pressure drop.
- **Sizing**: rows, tubes per row, fin pitch, length and circuits for a capacity,
  within limits of pressure drop and velocity.
- Four ways to set the point: fluid flow, fluid outlet temperature, capacity,
  or air outlet temperature (the last three solve the fluid flow).

## Web interface

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
./build_web.sh --serve        # http://localhost:8080
```

`web/` is a static site once built: any web server can host it. Nothing is sent
to a server, the calculation runs in the browser.

| Tab | Content |
| --- | --- |
| **Coil** | Geometry, circuit editor (schematic or text list), JSON import and export |
| **Point** | Operating point and result: heat, air, fluid, rows, circuits, JSON import and export |
| **Sizing** | Coils that reach a capacity within limits, from the lightest; *Use* loads one |
| **Sweep** | One input varied over a range, charts, table, CSV |
| **Tubes** | Coil map, temperatures along a circuit, segment map, tube table, CSV |

## Command line

```sh
cargo run --release -- examples/chilled_water.json          # summary
cargo run --release -- examples/mpg_preheating.json --json  # full result
cargo run --release -- --template > case.json               # all the inputs
cargo run --release -- --size examples/sizing.json          # sizing
cargo run --release -- --size --template > sizing.json      # all its inputs
```

Missing inputs take the values of the template. A coil exported from the web
interface goes in the `coil` field; the interface imports a coil, a whole case
(its operating point included) or a result exported from the Point tab.

### Circuits

Tubes are numbered from 1, row by row; row 1 is at the air inlet. `circuits` is
a list of lists: the tubes of each circuit in the flow order of the fluid.

```json
"circuits": [[25, 26, 2, 1], [27, 28, 4, 3]]
```

All circuits run in parallel between two headers. Tubes in no circuit are blank
tubes: finned, without fluid.

### Sizing

The tube, the fins and the pitches come from the coil of `case`, the operating
point from the rest of `case`. The fluid flow is either imposed (mode `flow`) or
the one that gives `capacity_kw` between the inlet and outlet temperatures (mode
`fluid_out`). For each combination of `n_rows`, `n_tubes_row` and `fin_pitch_mm`,
the search returns the shortest coil that meets every limit, with its best
regular circuits, or the reason why there is none. A limit set to `null` does not
apply. The mass is that of the finned part: copper and fins, without bends,
headers and casing.

## Model

**Air.** Each segment receives the air that leaves the fin area in front of it
in the previous row; rows are staggered by half a tube pitch, so a tube receives
air from two neighbors. No mixing along the tube.

**Segment.** ε-NTU, cross flow, air unmixed. On a wet surface, the enthalpy
potential (Threlkeld) with the saturation curve linearized around the surface
temperature, and the efficiency of a wet fin. Each segment is solved dry and wet,
and the state exchanging the larger heat is kept: it is wet once its surface is
below the dew point of the air.

**Air pressure drop.** Friction of each row at its own Reynolds number, plus the
acceleration term. The wet friction factor applies to the wet share of the row;
the result also gives the pressure drop of the same coil, dry.

| Fins | Heat transfer | Dry friction | Wet friction |
| --- | --- | --- | --- |
| Plain | Wang, Chi & Chang 2000 | Wang, Chi & Chang 2000 | Wang, Hsieh & Lin 1997 |
| Wavy | Wang, Jang & Chiou 1999 | Wang, Jang & Chiou 1999 | dry × 1.6, Kim 2021 |
| Slit | Wang, Lee & Sheu 2001 | plain × (1 + 0.0105 Re^0.575), Nakayama & Xu 1983 | Wang, Lee, Sheu & Chang 2001 |
| Louver | Wang, Lee, Chang & Lin 1999 | Wang, Lee, Chang & Lin 1999 | Ma, Ding, Zhang & Wang 2007 |

The dry friction factor of an enhanced fin is never below that of a plain fin.
The slit and louver laws have two Reynolds ranges that do not meet: they are
joined progressively, from Re/1.6 to 1.6 Re around the limit. Outside a range of
pattern ratios (wave slope, slit width / height, louver height / pitch), the laws
collapse or diverge: the ratio is held at the limit, with a message.

**Fluid.** Heat transfer: Gnielinski, laminar with developing flow, linear
transition between Re 2300 and 4000. Friction: Churchill. Bends: Ito. Circuit
inlet and outlet: 1.5 velocity heads. Properties at the local temperature,
fitted on CoolProp (water: 0 to 150 °C; MEG and MPG: 5 to 60 % by mass, down to
the freezing point). The glycol percentage is by mass or by volume.

### Limits

- **Not compared with test or manufacturer data yet.** Expect the uncertainty of
  the published correlations: usually 10 to 15 % on the air coefficient and on
  the friction factor, more outside their range. The correction factors of the
  Point tab fit the model to measured data.
- The coefficients of the fin laws come from RustEvap or from secondary sources,
  not from a new reading of the original papers. Two dry friction laws deserve a
  check against their source before a critical use: **louver** (Wang 1999) and
  **slit** (Nakayama & Xu 1983).
- The wavy laws were fitted on 3/8" tubes at 25.4 × 19.05 mm. The default coil
  (1/2", 31.75 × 27.5 mm) is outside this range: a message says so.
- Heat transfer on a wet surface uses the dry coefficient.
- The row number given to the fin laws is held at 6 (plain) or 4 (other fins):
  beyond, the laws are not fitted, or fall so fast that a row more would lower
  the capacity.
- Sizing only tries regular circuits.
- Not modeled: frost growth, maldistributed air, gravity, pressure drop in the
  headers, splits and merges inside a circuit, in-line tubes.

## Tests

```sh
cargo test --release
cargo clippy --workspace --all-targets -- -D warnings
node --test tests/circuits.test.mjs
```

They cover the energy and water balances, the analytical counterflow solution,
the convergence with the number of segments, the dry and wet regimes, the fluid
pressure drop against a hand calculation, the four modes, 300 pseudo-random
coils and operating points, the continuity of the fin laws, and the sizing (each
design meets the limits, no shorter coil does).

## License

RustyCoil is licensed under the GNU Affero General Public License v3.0 or later
(see `LICENSE`).
