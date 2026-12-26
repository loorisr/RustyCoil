// "Sweep" tab: one input varies, the others are those of the Coil and Point
// tabs. The points are computed in parallel by the workers.
import { state, callGroup, cancelGroup, on, showTab, toast } from './state.js';
import { readRequest, fillPoint, compute } from './point.js';
import { xyChart } from './charts.js';
import { fmt, h, download, store, csvNum, CAT } from './util.js';

const $ = (id) => document.getElementById(id);
const MAX_PTS = 200;

// Inputs. `point`: field of the Point form; `coil`: field of the coil;
// `when`: request for which the input matters.
const INPUTS = {
  air_flow_m3h: { label: 'Air flow', unit: 'm³/h', d: 0, point: true, r: [2000, 7000, 500] },
  air_t_c: { label: 'Air temperature', unit: '°C', d: 1, point: true, r: [20, 36, 2] },
  air_rh_pct: { label: 'Air relative humidity', unit: '%', d: 0, point: true, r: [20, 90, 10] },
  fluid_flow_m3h: { label: 'Fluid flow', unit: 'm³/h', d: 2, point: true, r: [1, 8, 0.5], when: (r) => r.mode === 'flow' },
  fluid_t_out_c: { label: 'Fluid outlet temperature', unit: '°C', d: 1, point: true, r: [10, 16, 1], when: (r) => r.mode === 'fluid_out' },
  capacity_kw: { label: 'Capacity', unit: 'kW', d: 1, point: true, r: [10, 30, 2], when: (r) => r.mode === 'capacity' },
  air_t_out_c: { label: 'Air outlet temperature', unit: '°C', d: 1, point: true, r: [13, 20, 1], when: (r) => r.mode === 'air_out' },
  fluid_t_in_c: { label: 'Fluid inlet temperature', unit: '°C', d: 1, point: true, r: [4, 14, 1] },
  glycol_pct: { label: 'Glycol concentration', unit: '%', d: 0, point: true, r: [10, 50, 5], when: (r) => r.fluid !== 'water' },
  n_segments: { label: 'Segments per tube', unit: '–', d: 0, point: true, int: true, r: [1, 30, 1] },
  n_circuits: { label: 'Number of circuits (regular)', unit: '–', d: 0, int: true, r: [2, 20, 1] },
  fin_pitch_mm: { label: 'Fin pitch', unit: 'mm', d: 2, coil: true, r: [1.6, 4, 0.2] },
  fin_thick_mm: { label: 'Fin thickness', unit: 'mm', d: 3, coil: true, r: [0.08, 0.2, 0.02] },
  tube_od_mm: { label: 'Tube outside diameter', unit: 'mm', d: 2, coil: true, r: [8, 16, 1] },
  tube_wall_mm: { label: 'Tube wall thickness', unit: 'mm', d: 2, coil: true, r: [0.3, 1, 0.1] },
  length_mm: { label: 'Finned length', unit: 'mm', d: 0, coil: true, r: [500, 2000, 250] },
};

const OUTPUTS = [
  ['q', 'Capacity', 'kW', 2, (r) => r.q_w / 1000],
  ['qs', 'Sensible capacity', 'kW', 2, (r) => r.q_sens_w / 1000],
  ['ql', 'Latent capacity', 'kW', 2, (r) => r.q_lat_w / 1000],
  ['shr', 'Sensible heat ratio', '–', 3, (r) => r.shr],
  ['ta', 'Air outlet temperature', '°C', 2, (r) => r.air_t_out_c],
  ['rh', 'Air outlet RH', '%', 1, (r) => r.air_rh_out_pct],
  ['cond', 'Condensate', 'kg/h', 2, (r) => r.condensate_kgh],
  ['dpa', 'Air pressure drop', 'Pa', 1, (r) => r.air_dp_pa],
  ['wet', 'Wet share of the coil', '%', 0, (r) => 100 * r.wet_fraction],
  ['tf', 'Fluid outlet temperature', '°C', 2, (r) => r.fluid_t_out_c],
  ['vf', 'Fluid flow', 'm³/h', 3, (r) => r.fluid_flow_m3h],
  ['v', 'Fluid velocity', 'm/s', 2, (r) => r.fluid_v_ms],
  ['re', 'Fluid Reynolds (minimum)', '–', 0, (r) => r.fluid_re_min],
  ['dpf', 'Fluid pressure drop', 'kPa', 2, (r) => r.fluid_dp_kpa],
].map(([key, label, unit, d, get]) => ({ key, label, unit, d, get }));

const saved = store.get('sweep', {});
const S = {
  varKey: INPUTS[saved.varKey] ? saved.varKey : 'air_flow_m3h',
  range: Object.fromEntries(Object.entries(INPUTS).map(([k, d]) => [k, saved.range?.[k]?.length === 3 ? saved.range[k] : d.r])),
  outs: Array.isArray(saved.outs) ? saved.outs : ['q', 'ta', 'dpf', 'dpa'],
  results: [], ran: null, running: false, gen: 0, stale: false,
};
const save = () => store.set('sweep', { varKey: S.varKey, range: S.range, outs: S.outs });

export function initSweep() {
  $('sw-var').addEventListener('change', () => { S.varKey = $('sw-var').value; save(); controls(); });
  ['sw-from', 'sw-to', 'sw-step'].forEach((id, i) => $(id).addEventListener('change', () => {
    const r = [...S.range[S.varKey]];
    r[i] = $(id).value.trim() === '' ? null : Number($(id).value);
    S.range[S.varKey] = r;
    save();
    controls();
  }));
  for (const o of OUTPUTS) {
    const cb = h('input', { type: 'checkbox', value: o.key });
    cb.checked = S.outs.includes(o.key);
    cb.addEventListener('change', () => {
      S.outs = [...$('sw-outputs').querySelectorAll('input:checked')].map((x) => x.value);
      save();
      render();
    });
    $('sw-outputs').append(h('label', {}, cb, `${o.label} (${o.unit})`));
  }
  $('btn-sweep-run').addEventListener('click', run);
  $('btn-sweep-stop').addEventListener('click', () => cancelGroup('sweep'));
  $('btn-sweep-csv').addEventListener('click', exportCsv);
  let rt;
  window.addEventListener('resize', () => { clearTimeout(rt); rt = setTimeout(render, 200); });
  on('tab', (t) => { if (t === 'sweep') { controls(); render(); } });
  const changed = () => { if (S.ran) S.stale = true; controls(); };
  on('coil', changed);
  on('point', changed);
}

function controls() {
  if (!state.coil) return;
  const req = readRequest();
  const usable = Object.entries(INPUTS).filter(([, d]) => !d.when || d.when(req));
  if (!usable.some(([k]) => k === S.varKey)) S.varKey = 'air_flow_m3h';
  $('sw-var').replaceChildren(...usable.map(([k, d]) => h('option', { value: k }, d.label)));
  $('sw-var').value = S.varKey;
  $('sw-unit').textContent = INPUTS[S.varKey].unit === '–' ? '' : INPUTS[S.varKey].unit;
  ['sw-from', 'sw-to', 'sw-step'].forEach((id, i) => { $(id).value = S.range[S.varKey][i] ?? ''; });
  const { xs, error } = points();
  const d = INPUTS[S.varKey];
  $('sw-npts').textContent = error ?? `${xs.length} points from ${fmt(xs[0], d.d)} to ${fmt(xs[xs.length - 1], d.d)}${d.unit === '–' ? '' : ` ${d.unit}`}.`;
  const fluid = { water: 'water', meg: `MEG ${req.glycol_pct} %`, mpg: `MPG ${req.glycol_pct} %` }[req.fluid];
  $('sw-base').textContent = `Point: air ${req.air_flow_m3h} m³/h, ${req.air_t_c} °C, ${req.air_rh_pct} %; ${fluid} at ${req.fluid_t_in_c} °C, `
    + { flow: `${req.fluid_flow_m3h} m³/h.`, fluid_out: `outlet ${req.fluid_t_out_c} °C.`, capacity: `${req.capacity_kw} kW.`, air_out: `air outlet ${req.air_t_out_c} °C.` }[req.mode];
  $('btn-sweep-run').disabled = S.running || !!error;
  $('btn-sweep-stop').disabled = !S.running;
  $('btn-sweep-csv').disabled = S.running || !S.results.some(Boolean);
  $('sw-stale').hidden = !S.stale;
}

function points() {
  const [from, to, step] = S.range[S.varKey];
  if (![from, to, step].every(Number.isFinite) || step <= 0) return { error: 'From, to and step must be numbers (step > 0).' };
  if (to < from) return { error: 'The end must be above the start.' };
  const n = Math.floor((to - from) / step + 1e-9) + 1;
  if (n > MAX_PTS) return { error: `${n} points: the maximum is ${MAX_PTS}, increase the step.` };
  const { int } = INPUTS[S.varKey];
  const xs = Array.from({ length: n }, (_, i) => +(from + i * step).toFixed(9)).map((x) => (int ? Math.round(x) : x));
  return { xs: [...new Set(xs)] };
}

async function one(base, key, x) {
  const req = structuredClone(base);
  const d = INPUTS[key];
  if (d.point) req[key] = x;
  else if (d.coil) req.coil[key] = x;
  else {
    req.coil.circuits = JSON.parse(await callGroup('sweep', 'regular_circuits', JSON.stringify({
      n_rows: req.coil.n_rows, n_tubes_row: req.coil.n_tubes_row, n_circuits: x, counterflow: $('reg-dir').value === 'counter',
    })));
  }
  return JSON.parse(await callGroup('sweep', 'simulate', JSON.stringify(req)));
}

async function run() {
  const { xs, error } = points();
  if (error) { toast(error, 5000); return; }
  const gen = ++S.gen;
  const key = S.varKey;
  const base = { ...readRequest(), detail: false };
  const res = new Array(xs.length);
  Object.assign(S, { results: res, ran: key, running: true, stale: false });
  controls();
  render();
  const prog = $('sweep-progress');
  prog.hidden = false;
  let done = 0;
  const tick = () => {
    prog.querySelector('.bar').style.width = `${(100 * done) / xs.length}%`;
    prog.querySelector('.txt').textContent = `${done} / ${xs.length}`;
  };
  tick();
  const t0 = performance.now();
  let cancelled = false;
  await Promise.all(xs.map(async (x, i) => {
    try {
      const r = await one(base, key, x);
      res[i] = { x, ok: true, msg: r.messages.join(' '), v: Object.fromEntries(OUTPUTS.map((o) => [o.key, o.get(r)])) };
    } catch (e) {
      if (e.message === 'cancelled') { cancelled = true; return; }
      res[i] = { x, ok: false, msg: e.message };
    }
    done++;
    if (gen === S.gen) tick();
  }));
  if (gen !== S.gen) return;
  S.running = false;
  prog.hidden = true;
  controls();
  render();
  const s = (performance.now() - t0) / 1000;
  toast(cancelled ? `Sweep cancelled, ${done} points computed` : `${done} points computed in ${fmt(s, 1)} s`);
}

function render() {
  const rows = S.results.filter(Boolean);
  const box = $('sw-charts');
  box.innerHTML = '';
  $('sw-results').hidden = !rows.length;
  if (!rows.length || !$('tab-sweep').classList.contains('active')) return;
  const v = INPUTS[S.ran];
  const outs = OUTPUTS.filter((o) => S.outs.includes(o.key));
  const unit = (u) => (u === '–' ? '' : ` (${u})`);
  const open = v.point ? (r) => openPoint(r) : null;
  $('sw-open-hint').hidden = !open;
  for (const o of outs) {
    const plot = h('div');
    box.append(h('div', { class: 'panel out-card', style: 'margin:0' }, h('h3', {}, `${o.label}${unit(o.unit)}`), plot));
    xyChart(plot, {
      series: [{
        name: o.label, color: CAT[0], line: true,
        points: rows.filter((r) => r.ok).map((r) => ({
          x: r.x, y: r.v[o.key], data: r,
          label: `<b>${v.label} ${fmt(r.x, v.d)}${v.unit === '–' ? '' : ` ${v.unit}`}</b><br>${o.label}: ${fmt(r.v[o.key], o.d)}${o.unit === '–' ? '' : ` ${o.unit}`}`,
        })),
      }],
      xLabel: `${v.label}${unit(v.unit)}`, yLabel: '', height: 230, legend: false,
      onClick: open ? (q) => open(q.data) : undefined,
    });
  }
  $('sweep-table').replaceChildren(
    h('thead', {}, h('tr', {}, h('th', {}, `${v.label}${unit(v.unit)}`), outs.map((o) => h('th', {}, `${o.label}${unit(o.unit)}`)), h('th', { class: 'l' }, 'Message'))),
    h('tbody', {}, rows.map((r) => h('tr', { class: r.ok && open ? 'click' : '', onclick: r.ok && open ? () => open(r) : null },
      h('td', {}, fmt(r.x, v.d)), outs.map((o) => h('td', {}, r.ok ? fmt(r.v[o.key], o.d) : '–')),
      h('td', { class: 'l', title: r.msg || null }, r.msg.length > 90 ? `${r.msg.slice(0, 90)}…` : r.msg)))),
  );
}

function openPoint(r) {
  fillPoint({ [S.ran]: r.x });
  showTab('point');
  compute();
}

function exportCsv() {
  const v = INPUTS[S.ran];
  const lines = [[`${v.label} (${v.unit})`, ...OUTPUTS.map((o) => `${o.label} (${o.unit})`), 'message'].join(';')];
  for (const r of S.results.filter(Boolean)) {
    lines.push([String(r.x), ...OUTPUTS.map((o) => (r.ok ? csvNum(r.v[o.key], o.d + 1) : '')), r.msg.replace(/;/g, ',')].join(';'));
  }
  download(`sweep_${S.ran}.csv`, `${lines.join('\r\n')}\r\n`, 'text/csv');
}
