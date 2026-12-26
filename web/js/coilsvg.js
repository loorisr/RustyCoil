// SVG coil schematic, seen from the header side: rows side by side,
// staggered tubes, circuits arrowed in the flow direction of the fluid. Used
// for editing and for the tube map.
import { CAT } from './util.js';

const NS = 'http://www.w3.org/2000/svg';
export const svgEl = (tag, attrs = {}, text) => {
  const el = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) if (v !== undefined && v !== null) el.setAttribute(k, v);
  if (text !== undefined) el.textContent = text;
  return el;
};
const s = svgEl;

/** Shared tooltip of a container: show(event, html), hide(). */
export function tooltip(container) {
  const tip = Object.assign(document.createElement('div'), { className: 'chart-tip' });
  container.append(tip);
  return {
    show(ev, html) {
      tip.innerHTML = html;
      tip.style.display = 'block';
      const r = container.getBoundingClientRect();
      const x = ev.clientX - r.left;
      const left = x + 14 + tip.offsetWidth > r.width ? Math.max(0, x - tip.offsetWidth - 12) : x + 14;
      tip.style.left = `${left + container.scrollLeft}px`;
      tip.style.top = `${ev.clientY - r.top + container.scrollTop + 10}px`;
    },
    hide() { tip.style.display = 'none'; },
  };
}

/**
 * opts = {
 *   nRows, nTubesRow, circuits,
 *   selected?: selected tube no., focus?: circuit index shown alone,
 *   fill?: (tube) => color, label?: (tube) => tooltip html,
 *   onTube?: (tube) => void, compact?: bool,
 * }
 * Row 1 is on the left; air enters at row 1.
 */
export function drawCoil(container, opts) {
  container.innerHTML = '';
  container.classList.add('coil-svg');
  const { nRows, nTubesRow, circuits } = opts;
  const dy = opts.compact ? 15 : 19;
  const dx = opts.compact ? 74 : 92;
  const r = opts.compact ? 5.8 : 7.6;
  const m = { l: 48, r: 40, t: 30, b: 16 };
  const W = m.l + m.r + (nRows - 1) * dx + 20;
  const H = m.t + m.b + nTubesRow * dy + dy / 2;
  const pos = (t) => {
    const row = Math.floor((t - 1) / nTubesRow);
    const i = (t - 1) % nTubesRow;
    return [m.l + 10 + row * dx, m.t + i * dy + (row % 2 ? dy / 2 : 0) + r];
  };
  const svg = s('svg', { viewBox: `0 0 ${W} ${H}`, width: W, height: H, class: 'coil', role: 'img', 'aria-label': 'Coil circuits' });
  const defs = s('defs');
  const marker = (id, fill) => {
    const mk = s('marker', { id, viewBox: '0 0 10 10', refX: 9, refY: 5, markerWidth: 6, markerHeight: 6, orient: 'auto-start-reverse' });
    mk.append(s('path', { d: 'M0,0 L10,5 L0,10 z', fill }));
    defs.append(mk);
  };
  // Ids are global to the page: one set per drawing.
  const uid = container.id;
  CAT.forEach((c, k) => marker(`${uid}-${k}`, c));
  marker(`${uid}-air`, 'var(--muted)');
  svg.append(defs);

  for (let row = 0; row < nRows; row++) {
    svg.append(s('text', { x: m.l + 10 + row * dx, y: 14, 'text-anchor': 'middle', class: 'row-label' }, `Row ${row + 1}`));
  }
  const tipX = m.l + 10 - r - 5;
  const tailX = tipX - 30;
  const ay = m.t + (nTubesRow * dy) / 2;
  svg.append(s('path', { d: `M${tailX},${ay} L${tipX},${ay}`, class: 'air-arrow', 'marker-end': `url(#${uid}-air)` }));
  svg.append(s('text', { x: (tailX + tipX) / 2, y: ay - 8, 'text-anchor': 'middle', class: 'row-label' }, 'Air'));

  const place = new Map();
  circuits.forEach((c, ci) => c.forEach((t, k) => place.set(t, [ci, k, c.length])));

  // Bends; those of the pointed (or followed) circuit stand out.
  const links = s('g', { class: 'links' });
  circuits.forEach((c, ci) => {
    for (let k = 0; k + 1 < c.length; k++) {
      const [x1, y1] = pos(c[k]);
      const [x2, y2] = pos(c[k + 1]);
      const len = Math.hypot(x2 - x1, y2 - y1) || 1;
      const ux = (x2 - x1) / len;
      const uy = (y2 - y1) / len;
      const bulge = Math.abs(x2 - x1) < 1 && Math.abs(y2 - y1) > dy * 1.5 ? 18 : 0;
      const a = [x1 + ux * r, y1 + uy * r];
      const b = [x2 - ux * (r + 1), y2 - uy * (r + 1)];
      const d = bulge
        ? `M${a[0]},${a[1]} C${a[0] - bulge},${a[1]} ${b[0] - bulge},${b[1]} ${b[0]},${b[1]}`
        : `M${a[0]},${a[1]} L${b[0]},${b[1]}`;
      links.append(s('path', { d, 'data-c': ci, stroke: CAT[ci % CAT.length], fill: 'none', 'stroke-width': 1.6, 'marker-end': `url(#${uid}-${ci % CAT.length})` }));
    }
  });
  svg.append(links);
  const focus = (ci) => {
    svg.classList.toggle('focus', ci !== undefined);
    for (const p of links.children) p.classList.toggle('on', Number(p.dataset.c) === ci);
  };
  focus(opts.focus);

  let tip;
  for (let t = 1; t <= nRows * nTubesRow; t++) {
    const [x, y] = pos(t);
    const info = place.get(t);
    const g = s('g', { class: `tube${opts.selected === t ? ' selected' : ''}` });
    // The whole cell reacts to the pointer, not only the circle.
    g.append(s('rect', { x: x - r - 4, y: y - dy / 2, width: 2 * r + 32, height: dy, fill: 'transparent' }));
    g.append(s('circle', {
      cx: x, cy: y, r, fill: opts.fill ? opts.fill(t) : 'var(--surface)',
      stroke: info && !opts.fill ? CAT[info[0] % CAT.length] : 'var(--muted)', 'stroke-width': 1.4, 'stroke-dasharray': info ? null : '2 2',
    }));
    if (info && info[1] === 0) g.append(s('circle', { cx: x, cy: y, r: r + 3, fill: 'none', stroke: 'var(--ok)', 'stroke-width': 1.6 }));
    if (info && info[1] === info[2] - 1) {
      g.append(s('rect', { x: x - r - 3, y: y - r - 3, width: 2 * r + 6, height: 2 * r + 6, fill: 'none', stroke: 'var(--bad)', 'stroke-width': 1.4, rx: 2 }));
    }
    g.append(s('text', { x: x + r + 11, y: y + 3.2, class: 'tube-num' }, String(t)));
    g.addEventListener('mouseenter', () => { if (info) focus(info[0]); });
    g.addEventListener('mousemove', (ev) => {
      const extra = opts.label ? opts.label(t) : '';
      const where = info ? `circuit ${info[0] + 1}, position ${info[1] + 1}/${info[2]}` : 'blank tube';
      tip.show(ev, `<b>Tube ${t}</b> (${where})${extra ? `<br>${extra}` : ''}`);
    });
    g.addEventListener('mouseleave', () => { tip.hide(); focus(opts.focus); });
    if (opts.onTube) {
      g.style.cursor = 'pointer';
      g.addEventListener('click', () => opts.onTube(t));
    }
    svg.append(g);
  }
  container.append(svg);
  tip = tooltip(container);
}
