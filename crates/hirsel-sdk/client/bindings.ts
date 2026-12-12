import type {Want} from './protocol/frame.js';
export function equal(a: Uint8Array, b: Uint8Array): boolean {
  if (a === b) return true;
  const len = a.length;
  if (len !== b.length) return false;
  if (len === 0) return true;
  if (a[0] !== b[0] || a[len - 1] !== b[len - 1]) return false;
  let i = 1;
  const end = len - 4;
  for (; i <= end; i += 4) {
    if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 2] !== b[i + 2] || a[i + 3] !== b[i + 3]) return false;
  }
  for (; i < len - 1; i++) if (a[i] !== b[i]) return false;
  return true;
}

export const copyWant = (w: Want): Want => ({identity: new Uint8Array(w.identity), args_fp: w.args_fp, result_fp: w.result_fp,
  recovery: w.recovery.tag === 'Some' ? {tag: 'Some', value: {tag: w.recovery.value.tag}} : {tag: 'None'}});

function matchesWant(entry: Want, want: Want): boolean {
  return entry.result_fp === want.result_fp && (entry.recovery.tag === 'None'
    ? want.recovery.tag === 'None'
    : want.recovery.tag === 'Some' && entry.recovery.value.tag === want.recovery.value.tag)
    && equal(entry.identity, want.identity);
}

export function indexWants(wants: readonly Want[]) {
  const byArgs = new Map<bigint, number | number[]>();
  for (let slot = 0; slot < wants.length; slot++) {
    const fp = wants[slot].args_fp;
    const existing = byArgs.get(fp);
    if (existing === undefined) byArgs.set(fp, slot);
    else if (typeof existing === 'number') byArgs.set(fp, [existing, slot]);
    else existing.push(slot);
  }
  let lastSlot = -1;
  let lastEntry: Want | undefined;
  // Different entries can have the same argument and result types.
  return (want: Want): number | undefined => {
    if (lastEntry !== undefined && lastEntry.args_fp === want.args_fp && matchesWant(lastEntry, want)) {
      return lastSlot;
    }
    const found = byArgs.get(want.args_fp);
    if (found === undefined) return undefined;
    if (typeof found === 'number') {
      const entry = wants[found];
      if (matchesWant(entry, want)) {
        lastSlot = found;
        lastEntry = entry;
        return found;
      }
      return undefined;
    }
    for (let i = 0; i < found.length; i++) {
      const slot = found[i], entry = wants[slot];
      if (matchesWant(entry, want)) {
        lastSlot = slot;
        lastEntry = entry;
        return slot;
      }
    }
  };
}

export type FindWant = ReturnType<typeof indexWants>;
