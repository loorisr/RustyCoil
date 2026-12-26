// Circuit editing, without any DOM: circuits are lists of tube numbers in
// the flow direction of the fluid; a tube in no list is a blank tube.

/** Place of a tube: [circuit index, position], or null. */
export function find(circuits, t) {
  for (let c = 0; c < circuits.length; c++) {
    const k = circuits[c].indexOf(t);
    if (k >= 0) return [c, k];
  }
  return null;
}

/** Cuts the link that leaves tube t: what follows becomes a new circuit. */
export function cutAfter(circuits, t) {
  const p = find(circuits, t);
  if (!p) return circuits;
  const [c, k] = p;
  if (k === circuits[c].length - 1) return circuits;
  const out = circuits.map((x) => [...x]);
  out.splice(c, 1, out[c].slice(0, k + 1), out[c].slice(k + 1));
  return out;
}

/**
 * Links a → b in the flow direction. The former links leaving a and entering
 * b are cut; a blank tube joins the circuit. Throws if the link would close
 * a loop.
 */
export function link(circuits, a, b) {
  let out = circuits;
  if (!find(out, a)) out = [...out, [a]];
  if (!find(out, b)) out = [...out, [b]];
  const [ca0, ka0] = find(out, a);
  const [cb0, kb0] = find(out, b);
  if (ca0 === cb0 && kb0 === ka0 + 1) return out;
  if (ca0 === cb0 && kb0 < ka0) {
    // b upstream of a: the part from b to a would loop on itself.
    throw new Error(`tube ${b} is already upstream of tube ${a} in the same circuit`);
  }
  out = cutAfter(out, a);
  const [cb, kb] = find(out, b);
  if (kb > 0) out = cutAfter(out, out[cb][kb - 1]);
  const ia = find(out, a)[0];
  const ib = find(out, b)[0];
  const joined = [...out[ia], ...out[ib]];
  return out.map((x, i) => (i === ia ? joined : x)).filter((_, i) => i !== ib);
}

/** Takes a tube out of its circuit (its neighbors stay linked), or makes a
 * one-tube circuit of a blank tube. */
export function toggleBlank(circuits, t) {
  const p = find(circuits, t);
  if (!p) return [...circuits, [t]];
  return circuits.map((x, i) => (i === p[0] ? x.filter((u) => u !== t) : x)).filter((x) => x.length);
}

/** Reads one circuit per line; throws with the line number. */
export function parse(text, nTubes) {
  const seen = new Map();
  const out = [];
  text.split('\n').forEach((line, i) => {
    const words = line.split(/[\s,;→>-]+/).filter(Boolean);
    if (!words.length) return;
    out.push(words.map((w) => {
      const t = Number(w);
      if (!Number.isInteger(t) || t < 1 || t > nTubes) throw new Error(`line ${i + 1}: invalid tube "${w}" (1 to ${nTubes})`);
      if (seen.has(t)) throw new Error(`line ${i + 1}: tube ${t} already used on line ${seen.get(t)}`);
      seen.set(t, i + 1);
      return t;
    }));
  });
  if (!out.length) throw new Error('the list is empty');
  return out;
}

export const format = (circuits) => circuits.map((c) => c.join(' ')).join('\n');

/** Rows in the opposite order: the fluid inlet changes side. */
export function mirrorRows(circuits, nRows, nTubesRow) {
  const map = (t) => (nRows - 1 - Math.floor((t - 1) / nTubesRow)) * nTubesRow + ((t - 1) % nTubesRow) + 1;
  return circuits.map((c) => c.map(map));
}

/** Fluid in the opposite direction. */
export const reverse = (circuits) => circuits.map((c) => [...c].reverse());
