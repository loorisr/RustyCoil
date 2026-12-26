// Shared application state and a small event bus.
import { Pool } from './pool.js';
import { store } from './util.js';

const nWorkers = Math.min(12, Math.max(1, (navigator.hardwareConcurrency || 4) - 1));

export const state = {
  pool: new Pool(nWorkers),
  nWorkers,
  /** Current coil (JSON of the engine). */
  coil: null,
  /** Last check of the coil: { ok, errors, warnings, info }. */
  check: null,
  /** Last computed point: { req, res, ms }. */
  last: null,
};

const handlers = {};
export function on(ev, fn) { (handlers[ev] ||= []).push(fn); }
export function emit(ev, data) { for (const fn of handlers[ev] || []) fn(data); }

/** Priority call (jumps ahead of a running sweep). */
export function callNow(fn, ...args) { return state.pool.callFirst(fn, ...args); }

/** Background call attached to a group (e.g. "sweep"), cancellable by group. */
export function callGroup(group, fn, ...args) { return state.pool.callGroup(group, fn, ...args); }

export function cancelGroup(group) { state.pool.cancelGroup(group); }

export function setCoil(coil) {
  state.coil = coil;
  store.set('coil', coil);
  emit('coil', coil);
}

export function toast(msg, ms = 2600) {
  const t = document.getElementById('toast');
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toast._t);
  toast._t = setTimeout(() => { t.hidden = true; }, ms);
}

export function showTab(name) {
  document.querySelectorAll('.tabs button').forEach((b) => {
    const active = b.dataset.tab === name;
    b.classList.toggle('active', active);
    b.setAttribute('aria-selected', String(active));
  });
  document.querySelectorAll('.tab').forEach((s) => s.classList.toggle('active', s.id === `tab-${name}`));
  store.set('tab', name);
  emit('tab', name);
}
