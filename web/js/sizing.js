// "Sizing" tab: coils that reach a capacity within limits. One engine call
// per combination of rows, tubes per row and fin pitch, in parallel.
import { state, callGroup, cancelGroup, on, setCoil, showTab, toast } from './state.js';
import { readRequest, fillPoint, compute } from './point.js';
import { FIN_TYPES } from './coil.js';
import { xyChart } from './charts.js';
import { fmt, h, download, store, csvNum, CAT } from './util.js';

const $ = (id) => document.getElementById(id);
const MAX_COMB = 600;
const LIMITS = ['air_dp_max_pa', 'fluid_dp_max_kpa', 'fluid_v_min_ms', 'fluid_v_max_ms', 'face_v_max_ms'];

const mass = (d) => d.mass_copper_kg + d.mass_fins_kg;
// Columns: key, title, unit, decimals, value, text shown.
const COLS = [
  ['rows', 'Rows', '', 0, (d) => d.n_rows],
  ['tubes', 'Tubes / row', '', 0, (d) => d.n_tubes_row],
  ['pitch', 'Fin pitch', 'mm', 2, (d) => d.fin_pitch_mm],
  ['length', 'Length', 'mm', 0, (d) => d.length_mm],
  ['circuits', 'Circuits', '', 0, (d) => d.n_circuits, (d) => `${d.n_circuits} × ${d.tubes_circuit}`],
  ['q', 'Capacity', 'kW', 2, (d) => d.q_w / 1000],
  ['ta', 'Air outlet', '°C', 1, (d) => d.air_t_out_c],
  ['tf', 'Fluid outlet', '°C', 1, (d) => d.fluid_t_out_c],
  ['dpa', 'Air Δp', 'Pa', 0, (d) => d.air_dp_pa],
  ['dpf', 'Fluid Δp', 'kPa', 1, (d) => d.fluid_dp_kpa],
  ['v', 'Fluid velocity', 'm/s', 2, (d) => d.fluid_v_ms],
  ['face', 'Face velocity', 'm/s', 2, (d) => d.face_velocity_ms],
  ['cu', 'Copper', 'kg', 1, (d) => d.mass_copper_kg],
  ['al', 'Fins', 'kg', 1, (d) => d.mass_fins_kg],
  ['mass', 'Total', 'kg', 1, mass],
];
const title = ([, t, u]) => (u ? `${t} (${u})` : t);

const S = { running: false, gen: 0, base: null, flow: 0, designs: [], rejected: [], ran: false, stale: false, sort: { key: 'mass', desc: false }, previous: null };
const form = () => $('sizing-form');

export function initSizing() {
  const f = form();
  for (const [k, v] of Object.entries(store.get('sizingForm', {}))) {
    const el = f.elements[k];
    if (!el) continue;
    if (el.type === 'checkbox') el.checked = v; else el.value = v;
  }
  f.addEventListener('change', () => {
    store.set('sizingForm', Object.fromEntries([...f.elements].filter((e) => e.name).map((e) => [e.name, e.type === 'checkbox' ? e.checked : e.value])));
    changed();
  });
  f.addEventListener('submit', (ev) => { ev.preventDefault(); run(); });
  $('btn-size-stop').addEventListener('click', () => cancelGroup('sizing'));
  $('btn-size-csv').addEventListener('click', exportCsv);
  on('coil', changed);
  on('point', changed);
  on('tab', (t) => { if (t === 'sizing') { controls(); drawChart(); } });
  let rt;
  window.addEventListener('resize', () => { clearTimeout(rt); rt = setTimeout(drawChart, 200); });
}

function changed() {
  if (S.ran) S.stale = true;
  controls();
}

const num = (name) => {
  const t = form().elements[name].value.trim();
  return t === '' ? null : Number(t);
};

function range(name, int) {
  const [from, to, step] = ['from', 'to', 'step'].map((k) => num(`${name}_${k}`));
  if (![from, to, step].every(Number.isFinite) || from <= 0 || step <= 0) throw new Error('from, to and step must be numbers above 0');
  if (to < from) throw new Error('"to" must not be below "from"');
  const n = Math.floor((to - from) / step + 1e-9) + 1;
  if (n > MAX_COMB) throw new Error('the step is too small');
  const v = Array.from({ length: n }, (_, i) => +(from + i * step).toFixed(6));
  return int ? [...new Set(v.map(Math.round))] : v;
}

/** Combinations to try, or an error message. */
function combinations() {
  try {
    const [rows, tubes, pitches] = [range('rows', true), range('tubes', true), range('pitch')];
    range('length');
    const n = rows.length * tubes.length * pitches.length;
    if (n > MAX_COMB) throw new Error(`${n} combinations: the maximum is ${MAX_COMB}`);
    return { list: rows.flatMap((r) => tubes.flatMap((t) => pitches.map((p) => [r, t, p]))) };
  } catch (e) { return { error: `Coils to try: ${e.message}.` }; }
}

function controls() {
  if (!state.coil) return;
  const f = form();
  f.querySelectorAll('[data-size-mode]').forEach((e) => {
    e.hidden = e.dataset.sizeMode !== f.elements.mode.value;
    e.querySelector('input').disabled = e.hidden;
  });
  const { list, error } = combinations();
  const c = state.coil;
  const r = readRequest();
  const fluid = { water: 'water', meg: `MEG ${r.glycol_pct} %`, mpg: `MPG ${r.glycol_pct} %` }[r.fluid];
  $('size-base').textContent = `Tube ${c.tube_od_mm} × ${c.tube_wall_mm} mm, pitches ${c.pt_mm} × ${c.pl_mm} mm, ${FIN_TYPES[c.fin_type].toLowerCase()} fins (Coil tab). `
    + `Air ${r.air_flow_m3h} m³/h, ${r.air_t_c} °C, ${r.air_rh_pct} %, ${fluid} at ${r.fluid_t_in_c} °C, ${r.n_segments} segments per tube (Point tab).`;
  $('size-count').textContent = error ?? `${list.length} combination${list.length > 1 ? 's' : ''} of rows, tubes per row and fin pitch.`;
  $('btn-size').disabled = S.running || !!error;
  $('btn-size-stop').disabled = !S.running;
  $('btn-size-csv').disabled = S.running || !S.designs.length;
  $('size-stale').hidden = !S.stale;
}

async function run() {
  const { list, error } = combinations();
  if (error || S.running) { if (error) toast(error, 5000); return; }
  const f = form().elements;
  const mode = f.mode.value;
  const point = readRequest();
  const key = mode === 'flow' ? 'fluid_flow_m3h' : 'fluid_t_out_c';
  const base = {
    case: { ...point, mode, capacity_kw: num('capacity_kw'), [key]: num(key), detail: false },
    ...Object.fromEntries(LIMITS.map((k) => [k, num(k)])),
    length_min_mm: num('length_from'), length_max_mm: num('length_to'), length_step_mm: num('length_step'),
    counterflow: f.direction.value === 'counter', equal_circuits: f.equal_circuits.checked, same_side: f.same_side.checked,
  };
  const gen = ++S.gen;
  Object.assign(S, { running: true, base, designs: [], rejected: [], ran: true, stale: false });
  controls();
  const prog = $('size-progress');
  prog.hidden = false;
  let done = 0;
  const tick = () => {
    prog.querySelector('.bar').style.width = `${(100 * done) / list.length}%`;
    prog.querySelector('.txt').textContent = `${done} / ${list.length}`;
  };
  tick();
  let cancelled = false;
  let failure = null;
  await Promise.all(list.map(async ([r, t, p]) => {
    try {
      const o = JSON.parse(await callGroup('sizing', 'size', JSON.stringify({ ...base, n_rows: [r], n_tubes_row: [t], fin_pitch_mm: [p] })));
      S.flow = o.fluid_flow_m3h;
      S.designs.push(...o.designs);
      S.rejected.push(...o.rejected);
    } catch (e) {
      if (e.message === 'cancelled') { cancelled = true; return; }
      // An invalid request fails for every combination.
      if (!failure) { failure = e.message; cancelGroup('sizing'); }
      return;
    }
    done++;
    if (gen === S.gen) tick();
  }));
  S.running = false;
  prog.hidden = true;
  controls();
  render(failure);
  if (cancelled && !failure) toast(`Search cancelled, ${done} of ${list.length} combinations tried`);
}

function render(failure) {
  const out = $('size-result');
  if (failure) {
    out.replaceChildren(h('div', { class: 'msgs' }, h('div', { class: 'm err' }, failure)));
    drawChart();
    return;
  }
  const { key, desc } = S.sort;
  const col = COLS.find((c) => c[0] === key);
  const rows = [...S.designs].sort((a, b) => (desc ? -1 : 1) * (col[4](a) - col[4](b)) || mass(a) - mass(b));
  const lightest = rows.length ? Math.min(...rows.map(mass)) : 0;
  const n = rows.length;
  out.replaceChildren(
    h('div', { class: 'result-head' },
      h('h2', { style: 'margin:0' }, n ? `${n} coil${n > 1 ? 's' : ''} found` : 'No coil found'),
      n ? h('span', { class: 'muted' }, `Fluid flow ${fmt(S.flow, 3)} m³/h`) : null,
      S.previous ? h('button', { type: 'button', style: 'margin-left:auto', onclick: restore }, 'Restore my previous coil') : null),
    n ? h('div', { class: 'table-wrap' }, h('table', { class: 'data' },
      h('thead', {}, h('tr', {}, h('th', {}), COLS.map((c) => h('th', {
        class: `${key === c[0] ? 'sorted' : ''} ${key === c[0] && desc ? 'desc' : ''}`,
        onclick: () => { S.sort = { key: c[0], desc: key === c[0] && !desc }; render(); },
      }, title(c))))),
      h('tbody', {}, rows.map((d) => h('tr', { class: mass(d) === lightest ? 'best' : '' },
        h('td', { class: 'l' }, h('button', { type: 'button', class: 'use', title: 'Load this coil and open it in the Point tab.', onclick: () => use(d) }, 'Use')),
        COLS.map(([, , , dec, get, text]) => h('td', {}, text ? text(d) : fmt(get(d), dec)))))))) : null,
    n ? h('p', { class: 'hint' }, 'One coil per combination: the shortest that meets every limit, with its best regular circuits. Mass of the finned part, without bends, headers and casing.') : null,
    S.rejected.length ? h('details', { open: n ? null : true },
      h('summary', {}, `${S.rejected.length} combination${S.rejected.length > 1 ? 's' : ''} without solution`),
      h('div', { class: 'table-wrap' }, h('table', { class: 'data' },
        h('thead', {}, h('tr', {}, ['Rows', 'Tubes / row', 'Fin pitch (mm)'].map((t) => h('th', {}, t)), h('th', { class: 'l' }, 'Reason'))),
        h('tbody', {}, [...S.rejected].sort((a, b) => a.n_rows - b.n_rows || a.n_tubes_row - b.n_tubes_row || a.fin_pitch_mm - b.fin_pitch_mm)
          .map((x) => h('tr', {}, h('td', {}, x.n_rows), h('td', {}, x.n_tubes_row), h('td', {}, fmt(x.fin_pitch_mm, 2)), h('td', { class: 'l' }, x.reason))))))) : null,
  );
  drawChart();
}

function drawChart() {
  const panel = $('size-chart-panel');
  panel.hidden = S.designs.length < 2;
  if (panel.hidden || !$('tab-sizing').classList.contains('active')) return;
  xyChart($('size-chart'), {
    series: [{
      name: 'Coils', color: CAT[0], line: false, r: 4.5,
      points: S.designs.map((d) => ({
        x: d.air_dp_pa, y: mass(d), data: d,
        label: `<b>${d.n_rows} rows × ${d.n_tubes_row} tubes × ${fmt(d.length_mm, 0)} mm</b><br>Fin pitch ${fmt(d.fin_pitch_mm, 2)} mm, ${d.n_circuits} circuits<br>`
          + `${fmt(mass(d), 1)} kg, air ${fmt(d.air_dp_pa, 0)} Pa, fluid ${fmt(d.fluid_dp_kpa, 1)} kPa<br>${fmt(d.q_w / 1000, 2)} kW`,
      })),
    }],
    xLabel: 'Air pressure drop (Pa)', yLabel: 'Mass (kg)', height: 280, legend: false,
  });
}

function use(d) {
  S.previous ??= state.coil;
  const { stale } = S;
  setCoil({
    ...S.base.case.coil,
    n_rows: d.n_rows, n_tubes_row: d.n_tubes_row, fin_pitch_mm: d.fin_pitch_mm, length_mm: d.length_mm, circuits: d.circuits,
  });
  fillPoint({ mode: 'flow', fluid_flow_m3h: S.flow });
  S.stale = stale; // the coil of a design does not outdate the search
  render();
  controls();
  showTab('point');
  compute();
}

function restore() {
  const { stale } = S;
  setCoil(S.previous);
  S.previous = null;
  S.stale = stale;
  render();
  controls();
  toast('Previous coil restored');
}

function exportCsv() {
  const lines = [COLS.map(title).join(';')];
  for (const d of [...S.designs].sort((a, b) => mass(a) - mass(b))) lines.push(COLS.map(([, , , dec, get]) => csvNum(get(d), dec + 1)).join(';'));
  download('sizing.csv', `${lines.join('\r\n')}\r\n`, 'text/csv');
}
