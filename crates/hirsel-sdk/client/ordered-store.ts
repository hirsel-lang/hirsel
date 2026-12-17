import type {SendWindow} from './credit.js';
import {maxU64, sameCaller, type InstallationRows, type Stored, type StreamRecord} from './persistence.js';
import type {CallStart, SettledCursor} from './protocol/frame.js';
import type {Claim, Issued, Item, OrderedHost, OrderedSends, ReplySettlement} from './queues.js';

const sequence = (last?: bigint) => last === undefined ? 0n : last + 1n;

export interface StoredOrderedAccess {
  readonly host: OrderedHost;
  readonly sends: OrderedSends;
  authority(state: Pick<InstallationRows, 'caller' | 'stream'>, claim: Claim, localRetirement?: boolean): boolean;
  key(item: Item): Uint8Array;
  setOnce(claim: Claim, item: Item | undefined): void;
  cursors(limit: number, defer: boolean): SettledCursor[];
  markCursors(): void;
  takeMismatch(): Issued | undefined;
  peekMismatch(): Issued | undefined;
}

export function issueStored(access: StoredOrderedAccess, claims: readonly Claim[], items: readonly Item[],
  prices: readonly number[], count: number, window: SendWindow): boolean | Promise<boolean> {
  const {host, sends} = access;
  const save = host.rows(state => {
    const edits: Record<string, Stored> = {}, records: Record<string, Claim['record']> = {};
    const starts: CallStart[] = [], issued: Issued[] = [];
    let positionInFrame = window.nextSend, direct = host.queues.directDispatch;
    for (let i = 0; i < count; i++) {
      const claim = claims[i], item = items[i], price = prices[i], name = claim.queue.stream!;
      if (!records[name]) {
        if (!access.authority(state, claim)) return;
        records[name] = {...claim.record, sent: true, ordered: {...claim.record.ordered}};
      }
      const ordered = records[name].ordered, r = item.record, once = item.once;
      const position = once ? positionInFrame : r.position ?? sequence(ordered.allocated);
      const stored = state.intent(item.key);
      if (position > maxU64 || !stored || stored.intent !== r.intent || stored.managedScope !== r.managedScope ||
          !sameCaller(stored.caller, host.caller())) return;
      if (!once && r.position === undefined) ordered.allocated = position;
      edits[item.key] = once ? {...r, sent: true} : {...r, position};
      // Deadline clocks and reducer taps may reenter. They must see the
      // entire committed send set before any phase notification.
      if (r.deadlineMs !== undefined) direct = false;
      const remaining = r.deadlineMs === undefined ? host.deadline() : Math.max(0, Math.min(host.deadline(), r.at + r.deadlineMs - host.clock()));
      starts.push({tag: once ? 'OnceStart' : 'NumberedStart', values: [r.args.length, {
        handle: claim.handle!, epoch: ordered.epoch, key: access.key(item), position, slot: item.call.binding?.slot ?? 0xffffffff,
        deadline_ms: remaining, arg: r.args, trace: {tag: 'None'}}]});
      issued.push({id: positionInFrame++, claim, item, position, bytes: BigInt(price), bytesNum: price, once, seenStamp: 0});
    }
    const commit = () => {
      for (const entry of issued) {
        const {item, claim} = entry;
        claim.record = records[claim.queue.stream!];
        if (entry.once) access.setOnce(claim, item); else claim.dispatched = item;
        item.record = edits[item.key]; sends.add(entry);
        if (direct) host.queues.dispatchedOne(item);
      }
      if (!direct) host.queues.dispatched(items, count);
      return starts;
    };
    const committed = host.patch(records, edits);
    return committed === true ? commit() : committed.then(ok => ok ? commit() : undefined);
  });
  const send = (saved: CallStart[] | undefined) => {
    if (!host.current()) return false;
    if (!saved) return host.fail().then(() => false);
    for (const frame of window.frames(saved, room => access.cursors(room, false))) host.send(frame);
    return true;
  };
  return save instanceof Promise ? save.then(send) : send(save);
}

export function settleStored(access: StoredOrderedAccess, rows: readonly ReplySettlement[], through: Map<Claim, bigint>,
  version: bigint | undefined, retiring: Claim | undefined, count = rows.length): boolean | Promise<boolean> {
  const {host} = access;
  const write = host.rows(state => {
    const edits: Record<string, Stored | null> = {}, records: Record<string, StreamRecord> = {};
    if (retiring) { if (!access.authority(state, retiring, true)) return false; records[retiring.queue.stream!] = {...retiring.record, retired: true}; }
    const unit = state.nextDeliveryUnit(rows[count - 1]?.group ?? 0);
    if (unit > maxU64) return false;
    let groupUnit = unit, lastGroup = 0, index = 0, checked: Claim | undefined;
    for (let i = 0; i < count; i++) {
      const {claim, item, outcome, group = 0, version: frameVersion = version} = rows[i];
      if (group !== lastGroup) { groupUnit = unit + BigInt(group); if (groupUnit > maxU64) return false; index = 0; lastGroup = group; }
      if (claim !== checked) { if (!access.authority(state, claim, claim === retiring)) return false; checked = claim; }
      const stored = state.intent(item.key);
      if (!stored || stored.delivery || stored.intent !== item.record.intent || stored.managedScope !== item.record.managedScope ||
          !sameCaller(stored.caller, host.caller()) ||
          !host.queues.settleItem(edits, item, outcome, frameVersion)) return false;
      edits[item.key] = {...(edits[item.key] ?? item.record), delivery: {unit: groupUnit, index: index++, version: frameVersion, outcome,
        stream: claim.queue.stream!, epoch: claim.record.ordered.epoch}};
    }
    for (const [claim, settled] of through) records[claim.queue.stream!] = {...claim.record, ordered: {...claim.record.ordered, settled}};
    const commit = () => {
      if (retiring) retiring.record = records[retiring.queue.stream!] as Claim['record'];
      for (const [claim, settled] of through) { claim.record = records[claim.queue.stream!] as Claim['record']; claim.cursor = settled; access.markCursors(); }
      for (let i = 0; i < count; i++) {
        const {item} = rows[i];
        item.record = edits[item.key]!;
      }
      return true;
    };
    const committed = host.patch(records, edits);
    return committed === true ? commit() : committed.then(ok => ok && commit());
  });
  return write instanceof Promise ? write.then(ok => ok === true) : write === true;
}

export function receiptStored(access: StoredOrderedAccess, savedItems: readonly Item[], publish: () => boolean): boolean | Promise<boolean> {
  const {host} = access;
  const write = host.rows(state => {
    const edits: Record<string, Stored | null> = {};
    let hasRetained = false;
    for (const item of savedItems) {
      const claim = item.queue.claim, stored = state.intent(item.key), debt = stored?.delivery;
      if (!claim || (!claim.retired && claim.handle === undefined) || !access.authority(state, claim, true) || !debt ||
          stored.intent !== item.record.intent || stored.managedScope !== item.record.managedScope || !sameCaller(stored.caller, host.caller()) ||
          debt.stream !== claim.queue.stream || debt.epoch > claim.record.ordered.epoch ||
          debt.unit !== item.record.delivery?.unit || debt.index !== item.record.delivery.index) return false;
      if (item.record.retained) {
        const {delivery, ...retained} = item.record;
        edits[item.key] = retained; hasRetained = true;
      } else edits[item.key] = null;
    }
    const mismatch = access.peekMismatch();
    if (mismatch && (!access.authority(state, mismatch.claim) || state.intent(mismatch.item.key)?.position !== mismatch.position)) return false;
    if (hasRetained) host.queues.present(savedItems);
    if (!publish()) return false;
    if (mismatch) { access.takeMismatch(); return host.fence().then(() => true); }
    const commit = () => {
      for (const item of savedItems) {
        const owner = item.queue.claim;
        if (owner?.dispatched === item) owner.dispatched = undefined;
        host.queues.applySettlement(item, edits);
      }
      host.pump(); return true;
    };
    const committed = host.patch({}, edits);
    return committed === true ? commit() : committed.then(ok => ok && commit());
  });
  return write instanceof Promise ? write.then(ok => ok === true) : write === true;
}
