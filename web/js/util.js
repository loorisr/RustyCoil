// Utilities: formatting, download, storage, small DOM helper, colors.

const nf = new Map();
/** English format with `d` decimals (dash if not finite). */
export function fmt(v, d = 1) {
  if (v === null || v === undefined || !Number.isFinite(v)) return '–';
  if (!nf.has(d)) nf.set(d, new Intl.NumberFormat('en-US', { minimumFractionDigits: d, maximumFractionDigits: d }));
  return nf.get(d).format(v);
}

/** For CSV export: point decimal, no thousands separator. */
export function csvNum(v, d) {
  if (!Number.isFinite(v)) return '';
  return v.toFixed(d);
}

export function download(name, text, type = 'text/plain') {
  const blob = new Blob([text], { type: `${type};charset=utf-8` });
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = name;
  document.body.appendChild(a);
  a.click();
  setTimeout(() => { URL.revokeObjectURL(a.href); a.remove(); }, 1000);
}

export function readFile(file) {
  return new Promise((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(String(r.result));
    r.onerror = () => rej(r.error);
    r.readAsText(file, 'utf-8');
  });
}

/** Small element-creation helper. */
export function h(tag, attrs = {}, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'html') el.innerHTML = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const c of children.flat()) {
    if (c === null || c === undefined || c === false) continue;
    el.append(c instanceof Node ? c : document.createTextNode(String(c)));
  }
  return el;
}

export const store = {
  get(k, def) {
    try { const v = localStorage.getItem('rustycoil.' + k); return v ? JSON.parse(v) : def; } catch { return def; }
  },
  set(k, v) {
    try { localStorage.setItem('rustycoil.' + k, JSON.stringify(v)); } catch { /* storage unavailable */ }
  },
};

const dark = window.matchMedia('(prefers-color-scheme: dark)');

const mix = (stops, t) => {
  const x = Math.min(1, Math.max(0, Number.isFinite(t) ? t : 0)) * (stops.length - 1);
  const i = Math.min(stops.length - 2, Math.floor(x));
  const [a, b] = [stops[i], stops[i + 1]].map((c) => [1, 3, 5].map((k) => parseInt(c.slice(k, k + 2), 16)));
  return `rgb(${a.map((v, k) => Math.round(v + (x - i) * (b[k] - v))).join(',')})`;
};

const BLUES = ['#e6f1fe', '#9dc8f7', '#519ced', '#2370cd', '#0e3d7e'];
const COLD_HOT = ['#0f4a96', '#2370cd', '#84b9f3', '#e4e4e4', '#f0a3a0', '#dc3c3d', '#8f1d1e'];
const COLD_HOT_DARK = ['#b5d6fa', '#519ced', '#2a5f9e', '#4a4a4a', '#9c3a3b', '#ec6a6a', '#f9c0be'];

/** Color of t in [0,1]: one hue for a magnitude, cold → hot for a temperature. */
export function ramp(t, temperature) {
  if (temperature) return mix(dark.matches ? COLD_HOT_DARK : COLD_HOT, t);
  return mix(dark.matches ? [...BLUES].reverse() : BLUES, t);
}

/** Categorical colors (style.css). */
export const CAT = [1, 2, 3, 4, 5, 6, 7, 8].map((i) => `var(--s${i})`);

/** [min, max] of the finite values. */
export function extent(values) {
  const v = values.filter(Number.isFinite);
  return v.length ? [v.reduce((a, b) => Math.min(a, b)), v.reduce((a, b) => Math.max(a, b))] : [0, 1];
}

/** Color scale and its legend (gradient with both ends). */
export function scale(box, [lo, hi], { label, unit, d, temperature }) {
  const grad = Array.from({ length: 13 }, (_, i) => ramp(i / 12, temperature)).join(',');
  box.replaceChildren(
    h('span', {}, `${fmt(lo, d)} ${unit}`),
    h('span', { class: 'ramp', style: `background:linear-gradient(90deg,${grad})` }),
    h('span', {}, `${fmt(hi, d)} ${unit}`),
    h('span', {}, `· ${label}`),
  );
  return (v) => (Number.isFinite(v) ? ramp(hi > lo ? (v - lo) / (hi - lo) : 0.5, temperature) : 'var(--surface)');
}
