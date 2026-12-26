// Web Worker: loads the WASM module and runs main-thread calls.
// Protocol: { id, fn, args } → { id, ok, result } | { id, ok:false, error, fatal }
import init, * as engine from '../pkg/coil_wasm.js';

const ready = init({ module_or_path: new URL('../pkg/coil_wasm_bg.wasm', import.meta.url) });

self.onmessage = async (ev) => {
  const { id, fn, args } = ev.data;
  try {
    await ready;
    if (typeof engine[fn] !== 'function' || fn === 'default') throw new Error(`unknown function: ${fn}`);
    self.postMessage({ id, ok: true, result: engine[fn](...(args || [])) });
  } catch (e) {
    // A WASM trap (panic) leaves the instance in an uncertain state:
    // the main thread then recreates the worker.
    const fatal = e instanceof WebAssembly.RuntimeError;
    self.postMessage({ id, ok: false, error: String(e && e.message ? e.message : e), fatal });
  }
};
