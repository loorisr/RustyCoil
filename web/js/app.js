// Entry point: tabs, engine and coil loading.
import { state, callNow, setCoil, showTab, toast } from './state.js';
import { store } from './util.js';
import { initCoil } from './coil.js';
import { initPoint, compute } from './point.js';
import { initSizing } from './sizing.js';
import { initSweep } from './sweep.js';
import { initTubes } from './tubes.js';
import { initImport } from './files.js';

document.querySelectorAll('.tabs button').forEach((b) => b.addEventListener('click', () => showTab(b.dataset.tab)));

initCoil();
initPoint();
initSizing();
initSweep();
initTubes();
initImport();

const engine = document.getElementById('engine');
(async () => {
  try {
    const t0 = performance.now();
    let coil = store.get('coil', null);
    if (coil && !JSON.parse(await callNow('validate', JSON.stringify(coil))).ok) coil = null;
    setCoil(coil || JSON.parse(await callNow('default_coil')));
    engine.textContent = `Engine ready (${state.nWorkers} worker${state.nWorkers > 1 ? 's' : ''}, ${Math.round(performance.now() - t0)} ms)`;
    engine.classList.add('ready');
    compute({ quiet: true });
  } catch (e) {
    engine.textContent = `Engine error: ${e.message}`;
    engine.classList.add('error');
    toast(`Could not load the WASM module: ${e.message}`, 8000);
  }
})();

const saved = store.get('tab', 'coil');
showTab(document.getElementById(`tab-${saved}`) ? saved : 'coil');
