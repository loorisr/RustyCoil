// "Coil" tab: geometry, circuit editor (schematic + list), JSON file.
import { state, callNow, on, setCoil, toast } from './state.js';
import { drawCoil } from './coilsvg.js';
import * as circ from './circuits.js';
import { fmt, h, download, readFile, store } from './util.js';

const $ = (id) => document.getElementById(id);

// [key, label, unit, kind, fin type that uses it]
const GROUPS = [
  ['Copper tubes', [
    ['tube_od_mm', 'Outside diameter', 'mm'],
    ['tube_wall_mm', 'Wall thickness', 'mm'],
    ['tube_k', 'Conductivity', 'W/m·K'],
    ['roughness_um', 'Inside roughness', 'µm'],
  ]],
  ['Bundle', [
    ['n_rows', 'Rows', '', 'int'],
    ['n_tubes_row', 'Tubes per row', '', 'int'],
    ['pt_mm', 'Tube pitch (across the air)', 'mm'],
    ['pl_mm', 'Row pitch (along the air)', 'mm'],
    ['length_mm', 'Finned length', 'mm'],
  ]],
  ['Aluminum fins', [
    ['fin_type', 'Type', '', 'fin'],
    ['fin_pitch_mm', 'Fin pitch', 'mm'],
    ['fin_thick_mm', 'Fin thickness', 'mm'],
    ['fin_k', 'Conductivity', 'W/m·K'],
    ['wave_height_mm', 'Wave height', 'mm', '', 'wavy'],
    ['wave_length_mm', 'Half wavelength', 'mm', '', 'wavy'],
    ['slit_height_mm', 'Slit height', 'mm', '', 'slit'],
    ['slit_width_mm', 'Slit width', 'mm', '', 'slit'],
    ['louver_height_mm', 'Louver height', 'mm', '', 'louver'],
    ['louver_pitch_mm', 'Louver pitch', 'mm', '', 'louver'],
  ]],
];
export const FIN_TYPES = { plain: 'Plain', wavy: 'Wavy', slit: 'Slit', louver: 'Louver' };

/** Usual tube patterns: outside diameter, wall, tube pitch, row pitch (mm). */
const PATTERNS = {
  '7 mm, 21 × 12.7': [7, 0.28, 21, 12.7],
  '3/8", 25.4 × 22': [9.52, 0.35, 25.4, 22],
  '1/2", 31.75 × 27.5': [12.7, 0.41, 31.75, 27.5],
  '5/8", 38.1 × 33': [15.88, 0.5, 38.1, 33],
};
const PATTERN_KEYS = ['tube_od_mm', 'tube_wall_mm', 'pt_mm', 'pl_mm'];

const HINTS = {
  link: 'Click a tube, then the next tube in the flow direction of the fluid.',
  cut: 'Click a tube to cut the bend that leaves it.',
  blank: 'Click a tube to take it out of its circuit, or a blank tube to feed it from the headers.',
};

let editMode = 'link';
let selected = null;

const nTubes = (c) => c.n_rows * c.n_tubes_row;

export function initCoil() {
  const box = $('geo-fields');
  const pattern = h('select', { id: 'tube-pattern' }, h('option', { value: '' }, 'Custom'),
    Object.keys(PATTERNS).map((k) => h('option', { value: k }, k)));
  pattern.addEventListener('change', () => {
    const p = PATTERNS[pattern.value];
    if (p) edit((c) => PATTERN_KEYS.forEach((k, i) => { c[k] = p[i]; }));
  });
  for (const [title, fields] of GROUPS) {
    const grid = h('div', { class: 'grid2' });
    if (title === 'Copper tubes') grid.append(h('label', {}, 'Usual tube pattern', pattern), h('label', {}, 'Inside diameter ', h('span', { class: 'u' }, '(mm)'), h('input', { id: 'tube-id', disabled: true })));
    for (const [key, label, unit, kind, fin] of fields) {
      const input = kind === 'fin'
        ? h('select', { name: key }, Object.entries(FIN_TYPES).map(([v, t]) => h('option', { value: v }, t)))
        : h('input', { name: key, type: 'number', step: kind === 'int' ? '1' : 'any', min: kind === 'int' ? '1' : '0' });
      input.addEventListener('change', () => onField(key, input.value, kind));
      grid.append(h('label', { 'data-fin': fin }, h('span', {}, label, unit ? h('span', { class: 'u' }, ` (${unit})`) : null), input));
    }
    box.append(h('h3', {}, title), grid);
  }

  $('coil-file').addEventListener('change', async (ev) => {
    const file = ev.target.files[0];
    ev.target.value = '';
    if (!file) return;
    try {
      const data = JSON.parse(await readFile(file));
      // A coil file, or a whole case of the command line.
      const coil = { ...JSON.parse(await callNow('default_coil')), ...(data.coil ?? data) };
      const v = JSON.parse(await callNow('validate', JSON.stringify(coil)));
      if (!v.ok) throw new Error(v.errors.join('; '));
      setCoil(coil);
      toast(`${file.name} imported`);
    } catch (e) { toast(`Import failed: ${e.message}`, 6000); }
  });
  $('btn-coil-export').addEventListener('click', () => {
    if (state.coil) download('coil.json', `${JSON.stringify(state.coil, null, 1)}\n`, 'application/json');
  });
  $('btn-coil-reset').addEventListener('click', async () => {
    setCoil(JSON.parse(await callNow('default_coil')));
    toast('Default coil restored');
  });

  $('reg-dir').value = store.get('regDir', 'counter');
  $('reg-dir').addEventListener('change', () => store.set('regDir', $('reg-dir').value));
  $('btn-regular').addEventListener('click', () => regular({}));
  $('reg-n').addEventListener('keydown', (ev) => { if (ev.key === 'Enter') regular({}); });
  $('btn-mirror').addEventListener('click', () => edit((c) => { c.circuits = circ.mirrorRows(c.circuits, c.n_rows, c.n_tubes_row); }));
  $('btn-reverse').addEventListener('click', () => edit((c) => { c.circuits = circ.reverse(c.circuits); }));
  document.querySelectorAll('[data-edit]').forEach((b) => b.addEventListener('click', () => {
    editMode = b.dataset.edit;
    selected = null;
    document.querySelectorAll('[data-edit]').forEach((x) => x.classList.toggle('active', x === b));
    render();
  }));
  $('btn-circ-apply').addEventListener('click', () => {
    try {
      const circuits = circ.parse($('circuit-text').value, nTubes(state.coil));
      $('circuit-text').blur();
      edit((c) => { c.circuits = circuits; });
      toast('Circuits applied');
    } catch (e) { toast(e.message, 6000); }
  });
  on('coil', () => { selected = null; render(); });
}

function edit(fn) {
  if (!state.coil) return;
  const c = structuredClone(state.coil);
  fn(c);
  setCoil(c);
}

/** Regular circuits from the engine; `patch` changes the coil size first. */
async function regular(patch, wanted = Math.round(Number($('reg-n').value))) {
  if (!state.coil) return;
  const c = { ...structuredClone(state.coil), ...patch };
  try {
    c.circuits = JSON.parse(await callNow('regular_circuits', JSON.stringify({
      n_rows: c.n_rows, n_tubes_row: c.n_tubes_row, n_circuits: Math.max(0, wanted || 0), counterflow: $('reg-dir').value === 'counter',
    })));
    setCoil(c);
  } catch (e) { toast(e.message, 6000); render(); }
}

function onField(key, raw, kind) {
  const v = kind === 'fin' ? raw : Number(raw);
  if (kind !== 'fin' && (raw.trim() === '' || !Number.isFinite(v))) { render(); return; }
  if (key === 'n_rows' || key === 'n_tubes_row') {
    const size = { n_rows: state.coil.n_rows, n_tubes_row: state.coil.n_tubes_row, [key]: Math.max(1, Math.round(v)) };
    // The circuits no longer fit: rebuild regular ones, as many as possible.
    const nc = Math.min(state.coil.circuits.length, size.n_tubes_row);
    regular(size, nc);
    toast(`Coil size changed: ${nc} regular circuit${nc > 1 ? 's' : ''} built`, 4000);
    return;
  }
  edit((c) => { c[key] = v; });
}

function onTube(t) {
  const { circuits } = state.coil;
  try {
    if (editMode === 'cut') {
      const next = circ.cutAfter(circuits, t);
      if (next === circuits) toast(`Tube ${t}: no bend leaves this tube`);
      else edit((c) => { c.circuits = next; });
    } else if (editMode === 'blank') {
      const next = circ.toggleBlank(circuits, t);
      if (next.length) edit((c) => { c.circuits = next; });
      else toast('The coil needs at least one circuit');
    } else if (selected === null || selected === t) {
      selected = selected === t ? null : t;
      render();
    } else {
      const next = circ.link(circuits, selected, t);
      edit((c) => { c.circuits = next; });
      selected = t; // chains naturally to the next tube
      render();
    }
  } catch (e) { selected = null; render(); toast(`Link refused: ${e.message}`, 4000); }
}

let renderSeq = 0;

async function render() {
  const c = state.coil;
  if (!c) return;
  const seq = ++renderSeq; // an older check must not overwrite a newer one
  for (const el of $('geo-fields').querySelectorAll('[name]')) {
    if (document.activeElement !== el || el.tagName === 'SELECT') el.value = c[el.name];
    const fin = el.closest('label').dataset.fin;
    if (fin) el.closest('label').hidden = fin !== c.fin_type;
  }
  $('tube-pattern').value = Object.keys(PATTERNS).find((k) => PATTERNS[k].every((v, i) => c[PATTERN_KEYS[i]] === v)) ?? '';
  $('tube-id').value = +(c.tube_od_mm - 2 * c.tube_wall_mm).toFixed(3);
  $('edit-hint').textContent = editMode === 'link' && selected ? `Tube ${selected} selected: click the next tube, or click it again to stop.` : HINTS[editMode];
  if (document.activeElement !== $('reg-n')) $('reg-n').value = c.circuits.length;
  if (document.activeElement !== $('circuit-text')) $('circuit-text').value = circ.format(c.circuits);

  drawCoil($('coil-edit-svg'), { nRows: c.n_rows, nTubesRow: c.n_tubes_row, circuits: c.circuits, selected, onTube });

  const v = JSON.parse(await callNow('validate', JSON.stringify(c)));
  if (seq !== renderSeq) return;
  state.check = v;
  $('geo-errors').replaceChildren(...v.errors.map((e) => h('div', { class: 'm err' }, e)));
  const i = v.info;
  $('geo-info').replaceChildren(...(i ? [
    ['Finned height × depth', `${fmt(i.height_mm, 0)} × ${fmt(i.depth_mm, 0)} mm`],
    ['Face area', `${fmt(i.face_area_m2, 3)} m²`],
    ['Air side / inside area', `${fmt(i.area_air_m2, 1)} / ${fmt(i.area_inside_m2, 2)} m²`],
    ['Fluid in the finned tubes', `${fmt(i.fluid_volume_l, 2)} l`],
    ['Finned part: copper + fins', `${fmt(i.mass_copper_kg, 1)} + ${fmt(i.mass_fins_kg, 1)} kg`],
  ] : []).flatMap(([k, t]) => [h('dt', {}, k), h('dd', {}, t)]));
  $('circ-summary').replaceChildren(...(i ? [
    h('div', { class: 'm ok' }, `${i.n_circuits} circuit${i.n_circuits > 1 ? 's' : ''}, ${i.min_tubes_circuit === i.max_tubes_circuit ? '' : `${i.min_tubes_circuit} to `}${i.max_tubes_circuit} tubes per circuit. ${direction(c)}`),
    ...v.warnings.map((w) => h('div', { class: 'm warn' }, w)),
  ] : []));
}

function direction(c) {
  const row = (t) => Math.floor((t - 1) / c.n_tubes_row) + 1;
  const mean = (a) => a.reduce((s, x) => s + x, 0) / a.length;
  if (c.n_rows === 1) return 'Single row: cross flow.';
  const d = mean(c.circuits.map((x) => row(x[0]))) - mean(c.circuits.map((x) => row(x[x.length - 1])));
  if (Math.abs(d) < 1e-9) return 'The fluid enters and leaves on the same rows.';
  return d > 0 ? 'Counterflow: the fluid enters on the air outlet side.' : 'Parallel flow: the fluid enters on the air inlet side.';
}
