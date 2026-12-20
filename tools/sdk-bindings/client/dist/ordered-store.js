/**
 * @import {SendWindow} from './credit.js'
 */
/**
 * @import {InstallationRows, Stored, StreamRecord} from './persistence.js'
 */
import { maxU64, sameCaller } from './persistence.js';
/**
 * @import {CallStart, SettledCursor} from './protocol/frame.js'
 */
/**
 * @import {Claim, Issued, Item, OrderedHost, OrderedSends, ReplySettlement} from './queues.js'
 */
const sequence = (/**
 * @param {bigint} [last]
 */
(last) => last === undefined ? 0n : last + 1n);
/**
 * @typedef {{ readonly host: OrderedHost; readonly sends: OrderedSends; authority(state: Pick<InstallationRows, 'caller' | 'stream'>, claim: Claim, localRetirement?: boolean): boolean; key(item: Item): Uint8Array; setOnce(claim: Claim, item: Item | undefined): void; cursors(limit: number, defer: boolean): SettledCursor[]; markCursors(): void; takeMismatch(): Issued | undefined; peekMismatch(): Issued | undefined }} StoredOrderedAccess
 */
/**
 * @param {StoredOrderedAccess} access
 * @param {readonly Claim[]} claims
 * @param {readonly Item[]} items
 * @param {readonly number[]} prices
 * @param {number} count
 * @param {SendWindow} window
 * @returns {boolean | Promise<boolean>}
 */
export function issueStored(access, claims, items, prices, count, window) {
    const { host, sends } = access;
    const save = host.rows(state => {
        /**
         * @type {Record<string, Stored>}
         */
        const edits = {};
        /**
         * @type {Record<string, Claim['record']>}
         */
        const records = {};
        /**
         * @type {CallStart[]}
         */
        const starts = [];
        /**
         * @type {Issued[]}
         */
        const issued = [];
        let positionInFrame = window.nextSend, direct = host.queues.directDispatch;
        for (let i = 0; i < count; i++) {
            const claim = claims[i], item = items[i], price = prices[i], name = (/**
             * @type {string}
             */
            (claim.queue.stream));
            if (!records[name]) {
                if (!access.authority(state, claim))
                    return;
                records[name] = { ...claim.record, sent: true, ordered: { ...claim.record.ordered } };
            }
            const ordered = records[name].ordered, r = item.record, once = item.once;
            const position = once ? positionInFrame : r.position ?? sequence(ordered.allocated);
            const stored = state.intent(item.key);
            if (position > maxU64 || !stored || stored.intent !== r.intent || stored.managedScope !== r.managedScope ||
                !sameCaller(stored.caller, host.caller()))
                return;
            if (!once && r.position === undefined)
                ordered.allocated = position;
            edits[item.key] = once ? { ...r, sent: true } : { ...r, position };
            // Deadline clocks and reducer taps may reenter. They must see the
            // entire committed send set before any phase notification.
            if (r.deadlineMs !== undefined)
                direct = false;
            const remaining = r.deadlineMs === undefined ? host.deadline() : Math.max(0, Math.min(host.deadline(), r.at + r.deadlineMs - host.clock()));
            starts.push({ tag: once ? 'OnceStart' : 'NumberedStart', values: [r.args.length, {
                        handle: (/**
                         * @type {bigint}
                         */
                        (claim.handle)), epoch: ordered.epoch, key: access.key(item), position, slot: item.call.binding?.slot ?? 0xffffffff,
                        deadline_ms: remaining, arg: r.args, trace: { tag: 'None' }
                    }] });
            issued.push({ id: positionInFrame++, claim, item, position, bytes: BigInt(price), bytesNum: price, once, seenStamp: 0 });
        }
        const commit = () => {
            for (const entry of issued) {
                const { item, claim } = entry;
                claim.record = records[(/**
                 * @type {string}
                 */
                (claim.queue.stream))];
                if (entry.once)
                    access.setOnce(claim, item);
                else
                    claim.dispatched = item;
                item.record = edits[item.key];
                sends.add(entry);
                if (direct)
                    host.queues.dispatchedOne(item);
            }
            if (!direct)
                host.queues.dispatched(items, count);
            return starts;
        };
        const committed = host.patch(records, edits);
        return committed === true ? commit() : committed.then(ok => ok ? commit() : undefined);
    });
    const send = (/**
     * @param {CallStart[] | undefined} saved
     */
    (saved) => {
        if (!host.current())
            return false;
        if (!saved)
            return host.fail().then(() => false);
        for (const frame of window.frames(saved, room => access.cursors(room, false)))
            host.send(frame);
        return true;
    });
    return save instanceof Promise ? save.then(send) : send(save);
}
/**
 * @param {StoredOrderedAccess} access
 * @param {readonly ReplySettlement[]} rows
 * @param {Map<Claim, bigint>} through
 * @param {bigint | undefined} version
 * @param {Claim | undefined} retiring
 * @returns {boolean | Promise<boolean>}
 */
export function settleStored(access, rows, through, version, retiring, count = rows.length) {
    const { host } = access;
    const write = host.rows(state => {
        /**
         * @type {Record<string, Stored | null>}
         */
        const edits = {};
        /**
         * @type {Record<string, StreamRecord>}
         */
        const records = {};
        if (retiring) {
            if (!access.authority(state, retiring, true))
                return false;
            records[(/**
             * @type {string}
             */
            (retiring.queue.stream))] = { ...retiring.record, retired: true };
        }
        const unit = state.nextDeliveryUnit(rows[count - 1]?.group ?? 0);
        if (unit > maxU64)
            return false;
        let groupUnit = unit;
        let lastGroup = 0;
        let index = 0;
        /**
         * @type {Claim | undefined}
         */
        let checked;
        for (let i = 0; i < count; i++) {
            const { claim, item, outcome, group = 0, version: frameVersion = version } = rows[i];
            if (group !== lastGroup) {
                groupUnit = unit + BigInt(group);
                if (groupUnit > maxU64)
                    return false;
                index = 0;
                lastGroup = group;
            }
            if (claim !== checked) {
                if (!access.authority(state, claim, claim === retiring))
                    return false;
                checked = claim;
            }
            const stored = state.intent(item.key);
            if (!stored || stored.delivery || stored.intent !== item.record.intent || stored.managedScope !== item.record.managedScope ||
                !sameCaller(stored.caller, host.caller()) ||
                !host.queues.settleItem(edits, item, outcome, frameVersion))
                return false;
            edits[item.key] = { ...(edits[item.key] ?? item.record), delivery: { unit: groupUnit, index: index++, version: frameVersion, outcome,
                    stream: (/**
                     * @type {string}
                     */
                    (claim.queue.stream)), epoch: claim.record.ordered.epoch } };
        }
        for (const [claim, settled] of through)
            records[(/**
             * @type {string}
             */
            (claim.queue.stream))] = { ...claim.record, ordered: { ...claim.record.ordered, settled } };
        const commit = () => {
            if (retiring)
                retiring.record = (/**
                 * @type {Claim['record']}
                 */
                (records[(/**
                 * @type {string}
                 */
                (retiring.queue.stream))]));
            for (const [claim, settled] of through) {
                claim.record = (/**
                 * @type {Claim['record']}
                 */
                (records[(/**
                 * @type {string}
                 */
                (claim.queue.stream))]));
                claim.cursor = settled;
                access.markCursors();
            }
            for (let i = 0; i < count; i++) {
                const { item } = rows[i];
                item.record = (/**
                 * @type {Stored}
                 */
                (edits[item.key]));
            }
            return true;
        };
        const committed = host.patch(records, edits);
        return committed === true ? commit() : committed.then(ok => ok && commit());
    });
    return write instanceof Promise ? write.then(ok => ok === true) : write === true;
}
/**
 * @param {StoredOrderedAccess} access
 * @param {readonly Item[]} savedItems
 * @param {() => boolean} publish
 * @returns {boolean | Promise<boolean>}
 */
export function receiptStored(access, savedItems, publish) {
    const { host } = access;
    const write = host.rows(state => {
        /**
         * @type {Record<string, Stored | null>}
         */
        const edits = {};
        let hasRetained = false;
        for (const item of savedItems) {
            const claim = item.queue.claim, stored = state.intent(item.key), debt = stored?.delivery;
            if (!claim || (!claim.retired && claim.handle === undefined) || !access.authority(state, claim, true) || !debt ||
                stored.intent !== item.record.intent || stored.managedScope !== item.record.managedScope || !sameCaller(stored.caller, host.caller()) ||
                debt.stream !== claim.queue.stream || debt.epoch > claim.record.ordered.epoch ||
                debt.unit !== item.record.delivery?.unit || debt.index !== item.record.delivery.index)
                return false;
            if (item.record.retained) {
                const { delivery, ...retained } = item.record;
                edits[item.key] = retained;
                hasRetained = true;
            }
            else
                edits[item.key] = null;
        }
        const mismatch = access.peekMismatch();
        if (mismatch && (!access.authority(state, mismatch.claim) || state.intent(mismatch.item.key)?.position !== mismatch.position))
            return false;
        if (hasRetained)
            host.queues.present(savedItems);
        if (!publish())
            return false;
        if (mismatch) {
            access.takeMismatch();
            return host.fence().then(() => true);
        }
        const commit = () => {
            for (const item of savedItems) {
                const owner = item.queue.claim;
                if (owner?.dispatched === item)
                    owner.dispatched = undefined;
                host.queues.applySettlement(item, edits);
            }
            host.pump();
            return true;
        };
        const committed = host.patch({}, edits);
        return committed === true ? commit() : committed.then(ok => ok && commit());
    });
    return write instanceof Promise ? write.then(ok => ok === true) : write === true;
}
