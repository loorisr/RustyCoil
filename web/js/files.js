// Import of a JSON file: a coil, a case of the command line, or a result
// exported from the Point tab. A case also fills the operating point.
import { state, callNow, setCoil, toast } from './state.js';
import { pointFields, resetPoint, compute } from './point.js';
import { readFile } from './util.js';

export function initImport() {
  for (const id of ['coil-file', 'point-file']) {
    document.getElementById(id).addEventListener('change', async (ev) => {
      const file = ev.target.files[0];
      ev.target.value = ''; // the same file can be chosen again
      if (!file) return;
      try {
        toast(`${file.name}: ${await importJson(JSON.parse(await readFile(file)))}`);
      } catch (e) { toast(`Import failed: ${e.message}`, 6000); }
    });
  }
}

const isObject = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);

async function importJson(data) {
  const input = isObject(data) && isObject(data.request) ? data.request : data;
  if (!isObject(input)) throw new Error('not a coil nor a case');
  const known = pointFields();
  const isCase = 'coil' in input || Object.keys(input).some((k) => k in known);
  const { coil: given, detail, ...point } = isCase ? input : { coil: input };

  // Everything is checked before anything is replaced.
  for (const [k, v] of Object.entries(point)) {
    if (!(k in known)) throw new Error(`unknown field ${k}`);
    if (known[k] ? !known[k].includes(v) : !Number.isFinite(v)) throw new Error(`invalid value of ${k}`);
  }
  const coil = { ...JSON.parse(await callNow('default_coil')), ...given };
  const check = JSON.parse(await callNow('validate', JSON.stringify(coil)));
  if (!check.ok) throw new Error(check.errors.join('; '));

  setCoil(coil);
  if (!isCase) return 'coil imported';
  resetPoint(point);
  await compute({ quiet: true });
  return state.last ? 'coil and operating point imported' : 'imported, but the point cannot be computed';
}
