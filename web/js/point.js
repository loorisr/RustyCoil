// "Point" tab: form, calculation, result.
import { state, callNow, emit, on, showTab, toast } from './state.js';
import { fmt, h, download, store } from './util.js';
import { FIN_TYPES } from './coil.js';

const form = () => document.getElementById('point-form');
const TEXT = ['mode', 'air_flow_basis', 'fluid', 'glycol_basis'];

export function initPoint() {
  const f = form();
  fillPoint(store.get('pointForm', {}), true);
  sync();
  f.addEventListener('change', () => { sync(); store.set('pointForm', values()); emit('point'); markStale(); });
  f.addEventListener('submit', (ev) => { ev.preventDefault(); compute(); });
  document.getElementById('btn-json').addEventListener('click', () => {
    if (state.last) download('result.json', JSON.stringify({ request: state.last.req, result: state.last.res }, null, 1), 'application/json');
  });
  on('coil', () => {
    const c = state.coil;
    document.getElementById('coil-hint').textContent = `Coil: ${c.n_rows} rows × ${c.n_tubes_row} tubes × ${fmt(c.length_mm, 0)} mm, `
      + `tube ${c.tube_od_mm} × ${c.tube_wall_mm} mm, ${FIN_TYPES[c.fin_type].toLowerCase()} fins ${c.fin_pitch_mm} mm, ${c.circuits.length} circuits (Coil tab).`;
    markStale();
  });
}

/** Shows only the inputs of the current mode and fluid. */
function sync() {
  const f = form();
  f.querySelectorAll('[data-mode]').forEach((e) => { e.hidden = e.dataset.mode !== f.elements.mode.value; });
  f.querySelectorAll('[data-glycol]').forEach((e) => { e.hidden = f.elements.fluid.value === 'water'; });
  // Hidden inputs must not block the form.
  f.querySelectorAll('input').forEach((e) => { e.disabled = !!e.closest('label[hidden]'); });
}

function values() {
  return Object.fromEntries([...form().elements].filter((e) => e.name).map((e) => [e.name, e.value]));
}

/** Fills the form from an object. */
export function fillPoint(o, quiet = false) {
  const f = form();
  for (const [k, v] of Object.entries(o)) {
    const el = f.elements[k];
    if (!el || v === '' || v === null) continue;
    const old = el.value;
    el.value = v;
    if (el.tagName === 'SELECT' && el.selectedIndex < 0) el.value = old;
  }
  if (!quiet) f.dispatchEvent(new Event('change'));
}

/** Fields of the form: name → allowed values, or null for a number. */
export function pointFields() {
  return Object.fromEntries([...form().elements].filter((e) => e.name)
    .map((e) => [e.name, e.tagName === 'SELECT' ? [...e.options].map((o) => o.value) : null]));
}

/** Fills the form from a case: a field left out takes its default value. */
export function resetPoint(o) {
  form().reset();
  fillPoint(o);
}

/** Request of the current form and coil. */
export function readRequest() {
  const r = { coil: state.coil, detail: true };
  for (const [k, v] of Object.entries(values())) {
    if (TEXT.includes(k)) r[k] = v;
    else if (v !== '') r[k] = k === 'n_segments' ? Math.round(Number(v)) : Number(v);
  }
  return r;
}

function markStale() {
  if (!state.last) return;
  const { req } = state.last;
  const stale = JSON.stringify(req) !== JSON.stringify(readRequest());
  if (stale === !!state.last.stale) return;
  state.last.stale = stale;
  document.querySelector('#point-result .stale-msg')?.toggleAttribute('hidden', !stale);
  emit('stale');
}

/** `quiet`: first calculation, done without a user action. */
export async function compute({ quiet = false } = {}) {
  if (!state.coil) { toast('Engine not ready yet'); return; }
  if (!quiet && !form().reportValidity()) return;
  const req = readRequest();
  const btn = document.getElementById('btn-calc');
  const out = document.getElementById('point-result');
  btn.disabled = true;
  btn.innerHTML = '<span class="spin"></span> Computing…';
  const t0 = performance.now();
  try {
    const res = JSON.parse(await callNow('simulate', JSON.stringify(req)));
    state.last = { req, res, ms: performance.now() - t0, stale: false };
    renderResult(out);
    markStale();
  } catch (e) {
    state.last = null;
    out.replaceChildren(h('div', { class: 'result-head' }, h('span', { class: 'badge error' }, 'Error')),
      h('div', { class: 'msgs' }, h('div', { class: 'm err' }, e.message)));
  } finally {
    btn.disabled = false;
    btn.textContent = 'Compute';
    document.getElementById('btn-json').disabled = !state.last;
    emit('result');
  }
}

const kpi = (k, v, unit, cls = '') => h('div', { class: `kpi ${cls}` }, h('div', { class: 'k' }, k), h('div', { class: 'v' }, v, unit ? h('small', {}, unit) : null));
const card = (title, rows) => h('div', { class: 'card' }, h('h4', {}, title),
  h('dl', { class: 'kv' }, rows.filter(Boolean).flatMap(([k, v]) => [h('dt', {}, k), h('dd', {}, v)])));

function table(heads, rows) {
  return h('div', { class: 'table-wrap' }, h('table', { class: 'data' },
    h('thead', {}, h('tr', {}, heads.map((x, i) => h('th', { class: i ? '' : 'l' }, x)))),
    h('tbody', {}, rows.map((r) => h('tr', {}, r.map((x, i) => h('td', { class: i ? '' : 'l' }, x)))))));
}

function renderResult(out) {
  const { req, res: r, ms } = state.last;
  const cooling = r.duty === 'cooling';
  const flowSolved = req.mode !== 'flow';
  const wet = r.condensate_kgh > 0;
  const range = (a, b, d) => (fmt(a, d) === fmt(b, d) ? fmt(a, d) : `${fmt(a, d)} to ${fmt(b, d)}`);
  out.replaceChildren(
    h('div', { class: 'result-head' },
      h('h2', { style: 'margin:0' }, !cooling ? 'Heating, dry coil' : !wet ? 'Cooling, dry coil' : r.wet_fraction < 1 ? 'Cooling, partly wet coil' : 'Cooling, wet coil'),
      h('span', { class: `badge ${r.converged ? 'ok' : 'warning'}` }, r.converged ? 'Converged' : 'Not converged'),
      h('span', { class: 'muted' }, `${fmt(ms, 0)} ms · ${req.n_segments} segments per tube`),
      h('button', { type: 'button', style: 'margin-left:auto', onclick: () => showTab('tubes') }, 'Tube-by-tube detail →')),
    h('div', { class: 'msgs stale-msg', hidden: true }, h('div', { class: 'm warn' }, 'The coil or the inputs changed since this result: compute it again.')),
    h('div', { class: 'kpis' },
      kpi('Capacity', fmt(r.q_w / 1000, 2), 'kW', 'main'),
      kpi('Air outlet', fmt(r.air_t_out_c, 2), '°C'),
      kpi('Fluid outlet', fmt(r.fluid_t_out_c, 2), '°C'),
      kpi(flowSolved ? 'Fluid flow (solved)' : 'Fluid flow', fmt(r.fluid_flow_m3h, 3), 'm³/h'),
      kpi('Fluid Δp', fmt(r.fluid_dp_kpa, 1), 'kPa'),
      kpi(wet ? 'Air Δp (wet)' : 'Air Δp', fmt(r.air_dp_pa, 0), 'Pa')),
    h('div', { class: 'cards' },
      card('Heat', [
        ['Total', `${fmt(r.q_w / 1000, 3)} kW`],
        ['Sensible', `${fmt(r.q_sens_w / 1000, 3)} kW`],
        cooling && ['Latent', `${fmt(r.q_lat_w / 1000, 3)} kW`],
        cooling && ['Sensible heat ratio', fmt(r.shr, 3)],
        cooling && ['Wet share of the coil', `${fmt(100 * r.wet_fraction, 0)} %`],
        ['Air coefficient', `${fmt(r.h_air, 1)} W/m²K`],
        ['Fin efficiency (dry)', fmt(r.fin_efficiency, 3)],
        ['Fluid coefficient', `${fmt(r.h_fluid, 0)} W/m²K`],
      ]),
      card('Air', [
        ['Inlet', `${fmt(req.air_t_c, 1)} °C · ${fmt(req.air_rh_pct, 1)} %`],
        ['Outlet', `${fmt(r.air_t_out_c, 2)} °C · ${fmt(r.air_rh_out_pct, 1)} %`],
        ['Wet bulb, inlet / outlet', `${fmt(r.air_t_wet_in_c, 2)} / ${fmt(r.air_t_wet_out_c, 2)} °C`],
        ['Dew point, inlet', `${fmt(r.air_t_dew_in_c, 2)} °C`],
        ['Humidity, inlet / outlet', `${fmt(1000 * r.air_w_in, 2)} / ${fmt(1000 * r.air_w_out, 2)} g/kg`],
        ['Mass flow', `${fmt(r.air_m_kgs, 3)} kg/s`],
        ['Face velocity', `${fmt(r.face_velocity_ms, 2)} m/s`],
        ['Δp', `${fmt(r.air_dp_pa, 1)} Pa`],
        wet && ['Δp of the same coil, dry', `${fmt(r.air_dp_dry_pa, 1)} Pa`],
        cooling && ['Condensate', `${fmt(r.condensate_kgh, 2)} kg/h`],
      ]),
      card(r.fluid, [
        ['Inlet / outlet', `${fmt(r.fluid_t_in_c, 2)} / ${fmt(r.fluid_t_out_c, 2)} °C`],
        ['Flow', `${fmt(r.fluid_flow_m3h, 3)} m³/h · ${fmt(r.fluid_m_kgs, 3)} kg/s`],
        ['Velocity (mean)', `${fmt(r.fluid_v_ms, 2)} m/s`],
        ['Reynolds', range(r.fluid_re_min, r.fluid_re_max, 0)],
        ['Δp tubes + bends', `${fmt(r.fluid_dp_tubes_kpa, 2)} + ${fmt(r.fluid_dp_bends_kpa, 2)} kPa`],
        ['Δp circuit inlets and outlets', `${fmt(r.fluid_dp_headers_kpa, 2)} kPa`],
        ['Freezing point', `${fmt(r.fluid_t_freeze_c, 1)} °C`],
        ['ρ · cp', `${fmt(r.fluid_rho, 1)} kg/m³ · ${fmt(r.fluid_cp, 0)} J/kgK`],
        ['λ · µ', `${fmt(r.fluid_k, 4)} W/mK · ${fmt(1000 * r.fluid_mu, 3)} mPa·s`],
      ])),
    h('div', { class: 'msgs' }, r.messages.map((m) => h('div', { class: 'm warn' }, m))),
    h('h3', {}, 'Rows'),
    table(['Row', 'Air inlet', 'Air outlet', 'Outlet RH', 'Q', 'Sensible', 'Latent', 'Wet share', 'Air Re', 'Air h', 'Air Δp'],
      r.rows.map((w) => [
        `${w.row}${w.row === 1 ? ' (air inlet)' : w.row === r.rows.length ? ' (air outlet)' : ''}`,
        `${fmt(w.t_in_c, 2)} °C`, `${fmt(w.t_out_c, 2)} °C`, `${fmt(w.rh_out_pct, 1)} %`,
        `${fmt(w.q_w, 0)} W`, `${fmt(w.q_sens_w, 0)} W`, `${fmt(w.q_lat_w, 0)} W`, `${fmt(100 * w.wet_fraction, 0)} %`,
        fmt(w.re, 0), `${fmt(w.h_air, 1)} W/m²K`, `${fmt(w.dp_pa, 1)} Pa`])),
    h('h3', {}, 'Circuits'),
    table(['Circuit', 'Tubes', 'Flow', 'Flow / mean', 'Velocity', 'Outlet T', 'Q', 'Δp'],
      r.circuits.map((c) => [
        String(c.circuit), `${c.n_tubes} (${c.inlet_tube} → ${c.outlet_tube})`, `${fmt(c.m_kgh, 1)} kg/h`, fmt(c.flow_ratio, 3),
        `${fmt(c.v_ms, 2)} m/s`, `${fmt(c.t_out_c, 2)} °C`, `${fmt(c.q_w, 0)} W`, `${fmt(c.dp_kpa, 2)} kPa`])),
  );
}
