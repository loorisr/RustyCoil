// "Tubes" tab: coil map, temperatures along a circuit, segment map, table.
// Shows the last result of the Point tab.
import { state, on } from './state.js';
import { drawCoil, svgEl, tooltip } from './coilsvg.js';
import { xyChart } from './charts.js';
import { fmt, h, download, csvNum, extent, scale, CAT } from './util.js';

const $ = (id) => document.getElementById(id);

const HEAT = {
  t_out_c: { label: 'Fluid outlet temperature', unit: '°C', d: 2, temperature: true },
  q_w: { label: 'Heat', unit: 'W', d: 0 },
  t_air_in_c: { label: 'Air inlet temperature', unit: '°C', d: 2, temperature: true },
  t_air_out_c: { label: 'Air outlet temperature', unit: '°C', d: 2, temperature: true },
  rh_air_out_pct: { label: 'Air outlet RH', unit: '%', d: 1 },
  t_surf_c: { label: 'Surface temperature', unit: '°C', d: 2, temperature: true },
  q_lat_w: { label: 'Latent heat', unit: 'W', d: 0 },
  h_fluid: { label: 'Fluid coefficient', unit: 'W/m²K', d: 0 },
  re: { label: 'Fluid Reynolds', unit: '', d: 0 },
};
const SEG = {
  t_air_out_c: { label: 'Air outlet temperature', unit: '°C', d: 2, temperature: true },
  t_fluid_c: { label: 'Fluid temperature', unit: '°C', d: 2, temperature: true },
  t_surf_c: { label: 'Surface temperature', unit: '°C', d: 2, temperature: true },
  t_air_in_c: { label: 'Air inlet temperature', unit: '°C', d: 2, temperature: true },
  rh_air_out_pct: { label: 'Air outlet RH', unit: '%', d: 1 },
  q_w: { label: 'Heat', unit: 'W', d: 1 },
  wet: { label: 'Dry (0) or wet (1)', unit: '', d: 0, range: [0, 1] },
};
const COLS = [
  ['tube', 'Tube', 0], ['circuit', 'Circuit', 0], ['pos', 'Position', 0], ['row', 'Row', 0],
  ['t_in_c', 'Fluid in °C', 2], ['t_out_c', 'Fluid out °C', 2], ['re', 'Reynolds', 0], ['h_fluid', 'Fluid h W/m²K', 0],
  ['q_w', 'Q W', 1], ['q_sens_w', 'Sensible W', 1], ['q_lat_w', 'Latent W', 1],
  ['t_air_in_c', 'Air in °C', 2], ['t_air_out_c', 'Air out °C', 2], ['rh_air_out_pct', 'Air out RH %', 1],
  ['t_surf_c', 'Surface °C', 2], ['wet_fraction', 'Wet share', 2],
];

const sort = { key: 'tube', desc: false };
let circuit = 1;

export function initTubes() {
  const fill = (id, o) => $(id).append(...Object.entries(o).map(([k, v]) => h('option', { value: k }, v.unit ? `${v.label} (${v.unit})` : v.label)));
  fill('heat-var', HEAT);
  fill('seg-var', SEG);
  $('heat-var').addEventListener('change', drawHeat);
  $('prof-circuit').addEventListener('change', () => follow(Number($('prof-circuit').value)));
  $('seg-row').addEventListener('change', drawSegments);
  $('seg-var').addEventListener('change', drawSegments);
  $('btn-tubes-csv').addEventListener('click', exportTubes);
  $('btn-seg-csv').addEventListener('click', exportSegments);
  on('result', render);
  on('stale', render);
  on('tab', (t) => { if (t === 'tubes') render(); });
  let rt;
  window.addEventListener('resize', () => { clearTimeout(rt); rt = setTimeout(render, 200); });
}

function render() {
  const has = !!state.last;
  $('tubes-empty').hidden = has;
  $('tubes-content').hidden = !has;
  if (!has || !$('tab-tubes').classList.contains('active')) return;
  const { res, stale } = state.last;
  $('tubes-stale').hidden = !stale;
  circuit = Math.min(circuit, res.circuits.length);
  $('prof-circuit').replaceChildren(...res.circuits.map((c) => h('option', { value: c.circuit }, `${c.circuit} (${c.inlet_tube} → ${c.outlet_tube})`)));
  $('prof-circuit').value = circuit;
  const row = Number($('seg-row').value) || 0;
  $('seg-row').replaceChildren(h('option', { value: 0 }, 'All'), ...res.rows.map((r) => h('option', { value: r.row }, r.row)));
  $('seg-row').value = row <= res.rows.length ? row : 0;
  drawHeat();
  drawProfile();
  drawSegments();
  drawTable();
}

function follow(c) {
  circuit = c;
  $('prof-circuit').value = c;
  drawHeat();
  drawProfile();
}

function tubeTip(o) {
  const air = `Air ${fmt(o.t_air_in_c, 2)} → ${fmt(o.t_air_out_c, 2)} °C, ${fmt(o.rh_air_out_pct, 1)} %`;
  if (!o.circuit) return air;
  return `Fluid ${fmt(o.t_in_c, 2)} → ${fmt(o.t_out_c, 2)} °C · Re ${fmt(o.re, 0)}<br>${air}<br>`
    + `Q ${fmt(o.q_w, 1)} W (latent ${fmt(o.q_lat_w, 1)} W)<br>Surface ${fmt(o.t_surf_c, 2)} °C, wet ${fmt(100 * o.wet_fraction, 0)} %`;
}

function drawHeat() {
  const { req, res } = state.last;
  const key = $('heat-var').value;
  const live = res.tubes.map((t) => (t.circuit ? t[key] : NaN));
  const color = scale($('heat-legend'), extent(live), HEAT[key]);
  drawCoil($('heat-svg'), {
    nRows: req.coil.n_rows, nTubesRow: req.coil.n_tubes_row, circuits: req.coil.circuits, compact: true, focus: circuit - 1,
    fill: (t) => color(live[t - 1]),
    label: (t) => tubeTip(res.tubes[t - 1]),
    onTube: (t) => { if (res.tubes[t - 1].circuit) follow(res.tubes[t - 1].circuit); },
  });
}

/** Values of a tube's segments in the flow order of the fluid. */
const flowOrder = (s, key) => (s.forward ? s[key] : [...s[key]].reverse());

function drawProfile() {
  const { req, res } = state.last;
  const L = req.coil.length_mm / 1000;
  const tubes = req.coil.circuits[circuit - 1];
  const lines = [['t_air_in_c', 'Air at the segment inlet', 1], ['t_air_out_c', 'Air at the segment outlet', 2], ['t_surf_c', 'Tube surface', 3], ['t_fluid_c', 'Fluid', 0]];
  const series = lines.map(([key, name, color]) => ({
    name, color: CAT[color], line: true, r: 2, sortX: false,
    points: tubes.flatMap((t, k) => flowOrder(res.tubes[t - 1].segments, key).map((y, j, a) => ({
      x: (k + (j + 0.5) / a.length) * L, y,
      label: `<b>Tube ${t}, segment ${j + 1}/${a.length}</b> (row ${res.tubes[t - 1].row})<br>${lines.map(([k2, n2]) => `${n2}: ${fmt(flowOrder(res.tubes[t - 1].segments, k2)[j], 2)} °C`).join('<br>')}`,
    }))),
  }));
  xyChart($('chart-profile'), {
    series, height: 300, xLabel: 'Length from the circuit inlet (m)', yLabel: 'Temperature (°C)',
    refLines: tubes.slice(1).map((_, k) => ({ type: 'v', value: (k + 1) * L, cls: 'bend' })),
  });
}

/** All rows side by side on one color scale, or one row on its own scale. */
function drawSegments() {
  const { req, res } = state.last;
  const meta = SEG[$('seg-var').value];
  const nt = req.coil.n_tubes_row;
  const one = Number($('seg-row').value);
  const rows = one ? [one] : res.rows.map((r) => r.row);
  const tubes = (row) => res.tubes.slice((row - 1) * nt, row * nt);
  const values = rows.flatMap(tubes).flatMap((t) => t.segments?.[$('seg-var').value] ?? []);
  const color = scale($('seg-legend'), meta.range ?? extent(values), meta);
  const box = $('seg-svg');
  box.replaceChildren();
  const tip = tooltip(box);
  const perLine = Math.min(rows.length, Math.max(1, Math.floor((box.clientWidth || 600) / 170)));
  const W = Math.floor(((box.clientWidth || 600) - (perLine - 1) * 12) / perLine) - 1;
  for (const row of rows) box.append(rowMap(tubes(row), row, W, one ? 420 : 300, req.n_segments, color, tip));
}

function rowMap(tubes, row, W, height, ns, color, tip) {
  const key = $('seg-var').value;
  const cell = Math.max(5, Math.min(16, height / tubes.length));
  const m = { l: 26, t: 18, b: 18 };
  const w = (W - m.l) / ns;
  const H = m.t + tubes.length * cell + m.b;
  const svg = svgEl('svg', { viewBox: `0 0 ${W} ${H}`, width: W, height: H, role: 'img', 'aria-label': `Segments of row ${row}: ${SEG[key].label}` });
  svg.append(svgEl('text', { x: m.l, y: 11, class: 'title' }, `Row ${row}`));
  const [gx, gy] = [w > 5 ? 1 : 0, cell > 6 ? 1 : 0];
  tubes.forEach((t, i) => {
    const y = m.t + i * cell;
    if (i % Math.ceil(10 / cell) === 0) svg.append(svgEl('text', { x: m.l - 5, y: y + cell / 2 + 3, 'text-anchor': 'end' }, String(t.tube)));
    if (!t.segments) {
      svg.append(svgEl('rect', { x: m.l, y, width: W - m.l - gx, height: cell - gy, class: 'blank' }));
      return;
    }
    const s = t.segments;
    for (let z = 0; z < ns; z++) {
      const r = svgEl('rect', { class: 'cell', x: m.l + z * w, y, width: w - gx, height: cell - gy, fill: color(s[key][z]) });
      r.addEventListener('mousemove', (ev) => tip.show(ev, `<b>Tube ${t.tube}, segment ${z + 1}/${ns}</b> (circuit ${t.circuit})<br>`
        + `Fluid ${fmt(s.t_fluid_c[z], 2)} °C · surface ${fmt(s.t_surf_c[z], 2)} °C<br>`
        + `Air ${fmt(s.t_air_in_c[z], 2)} → ${fmt(s.t_air_out_c[z], 2)} °C, ${fmt(s.rh_air_out_pct[z], 1)} %<br>Q ${fmt(s.q_w[z], 2)} W, ${s.wet[z] ? 'wet' : 'dry'}`));
      r.addEventListener('mouseleave', () => tip.hide());
      svg.append(r);
    }
  });
  svg.append(svgEl('text', { x: m.l, y: H - 5 }, 'Header side'), svgEl('text', { x: W, y: H - 5, 'text-anchor': 'end' }, 'Opposite'));
  return svg;
}

function drawTable() {
  const { res } = state.last;
  const dir = sort.desc ? -1 : 1;
  const rows = [...res.tubes].sort((a, b) => dir * ((a[sort.key] ?? Infinity) - (b[sort.key] ?? Infinity)) || a.tube - b.tube);
  $('tubes-table').replaceChildren(
    h('thead', {}, h('tr', {}, COLS.map(([k, l]) => h('th', {
      class: `${sort.key === k ? 'sorted' : ''} ${sort.key === k && sort.desc ? 'desc' : ''}`,
      onclick: () => { sort.desc = sort.key === k && !sort.desc; sort.key = k; drawTable(); },
    }, l)))),
    h('tbody', {}, rows.map((o) => h('tr', {}, COLS.map(([k, , d]) => h('td', {}, (k === 'circuit' || k === 'pos') && !o.circuit ? '–' : fmt(o[k], d)))))),
  );
}

function exportTubes() {
  const lines = [COLS.map((c) => c[0]).join(';')];
  for (const o of state.last.res.tubes) lines.push(COLS.map(([k, , d]) => csvNum(o[k], d ? d + 1 : 0)).join(';'));
  download('tubes.csv', `${lines.join('\r\n')}\r\n`, 'text/csv');
}

function exportSegments() {
  const keys = ['t_fluid_c', 't_surf_c', 't_air_in_c', 't_air_out_c', 'rh_air_out_pct', 'q_w', 'wet'];
  const lines = [['tube', 'circuit', 'pos', 'row', 'segment', 'forward', ...keys].join(';')];
  for (const t of state.last.res.tubes) {
    t.segments?.wet.forEach((_, z) => lines.push([t.tube, t.circuit, t.pos, t.row, z + 1, t.segments.forward ? 1 : 0, ...keys.map((k) => t.segments[k][z])].join(';')));
  }
  download('segments.csv', `${lines.join('\r\n')}\r\n`, 'text/csv');
}
