import { OrderedDispatch } from './ordered.js';
/**
 * @import {BoundSettings, Options, State} from './client-api.js'
 */
import { ClientError, connectionError } from './client-api.js';
/**
 * @import {Clock, Socket} from './browser.js'
 */
import { afterTurn, openBrowserSocket, defaultClock } from './browser.js';
/**
 * @import {Caller, Installation, InstallationRows, Lease, MemoryLedger, MemorySlot, QueueEdits, Stored, StreamEdits, StreamId, StreamRecord} from './persistence.js'
 */
import { fresh, runMemoryInstallation, sameCaller, validCaller, tryMemoryLock, unlockMemoryLock, maxU64, randomGeneration } from './persistence.js';
import { Subscriptions } from './subscriptions.js';
import { Snapshots } from './snapshots.js';
/**
 * @import {Basis, KeptImages, PinResult} from './kept.js'
 */
import { eventCallback } from './event.js';
import { PublicationDriver } from './publication-driver.js';
/**
 * @import {Admission, Event, Phase} from './state.js'
 */
import { admission, managedFrames, managedProtocol, current, canReconnect, credential } from './state.js';
/**
 * @import {KernelEvent, KernelState, SessionAction, Transition} from './kernel.js'
 */
import { recordOffer, pendingIntents, setPreparingPhase, setSentPhase, step } from './kernel.js';
/**
 * @import {Completion as DriverCompletion, DriverRequest, PendingIntent, StepEffect} from './protocol/step.js'
 */
/**
 * @import {Codec} from './protocol/codec.js'
 */
import { RecoveryDriver } from './recovery-driver.js';
import { Fifo } from './fifo.js';
import { Inbox } from './inbox.js';
/**
 * @import {Done, Frame, Want, WindowWant} from './protocol/frame.js'
 */
import { subprotocol, Frame as protocolFrame } from './protocol/frame.js';
/**
 * @import {OrderedFrameScratch} from './credit.js'
 */
import { queueHeader, CallWriter } from './credit.js';
/**
 * @import {Binding, Completion, FindBinding, Lane, Leased, QueuedCall} from './lanes.js'
 */
import { callDemand, LeasedStreams, PendingLanes, owedRecoveries, collectAnswers, inspectOutcomes, KeyedTime } from './lanes.js';
import { Queues } from './queues.js';
import { credentialUsable, HttpAuthority, ReleaseObserver } from './delivery.js';
/**
 * @import {Outcome} from './outcome.js'
 */
import { LinkProbe } from './round-trip.js';
/**
 * @import {Sub} from './image.js'
 */
import { digestHex } from './kept.js';
// Offered after `subprotocol`. A Place on another wire revision selects it, then sends Close 4405.
const neutralSubprotocol = 'hirsel';
// The fixed prefix of the subprotocol entry that carries a page's credential; the rest of the
// entry is the token in unpadded base64url.
const bearerEntry = 'hirsel.bearer.';
/**
 * @param {Uint8Array} bytes
 * @returns {string}
 */
function base64url(bytes) {
    let binary = '';
    for (let at = 0; at < bytes.length; at += 8192)
        binary += String.fromCharCode(...bytes.subarray(at, at + 8192));
    return btoa(binary).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
}
// The state of one open client and the plumbing every part of it shares: the serialized work
// queue, the kernel step, storage writes under the installation lock, and timers. `Client` in
// live.ts adds the session's behaviour.
const completed = Promise.resolve();
const silent = () => { };
/**
 * @returns {never}
 */
function absent() { throw new Error('Session member not provided'); }
export class Session {
    options;
    wants;
    bindingFor;
    settings;
    /**
     * @type {State}
     */
    state = 'Connecting';
    /**
     * @type {(number) | undefined}
     */
    closeCode;
    /**
     * @returns {number | undefined}
     */
    get lastCloseCode() { return this.closeCode; }
    /**
     * @type {bigint}
     */
    generation;
    /**
     * @type {bigint}
     */
    installationId;
    /**
     * @type {RecoveryDriver}
     */
    recovery;
    /**
     * @type {HttpAuthority}
     */
    httpAuthority;
    /**
     * @type {Caller | null}
     */
    caller;
    /**
     * @type {boolean}
     */
    managed;
    /**
     * @type {(Admission) | undefined}
     */
    authority;
    /**
     * @type {(string) | undefined}
     */
    managedScope;
    /**
     * @returns {Admission | undefined}
     */
    get admission() {
        return this.state === 'Ready' && this.phase.tag === 'Ready' && this.socket ? this.authority : undefined;
    }
    /**
     * @returns {boolean}
     */
    canCall() { return !this.managed || this.admission?.mode === 'Call'; }
    /**
     * @param {Extract<Frame, {tag: 'Welcome'}>} frame
     * @returns {boolean}
     */
    acceptAdmission(frame) {
        const [caller, , , , , digest, , , , , history, branch] = frame.values;
        const grant = admission(frame);
        if (!grant || caller.issuer === 1 || !caller.subject.length || digest.length !== 32 || !this.socket)
            return false;
        this.authority = Object.freeze(grant);
        this.managedScope = [digestHex(digest), history.hi, history.lo, branch].join(':');
        this.caller = caller;
        return true;
    }
    /**
     * @returns {void}
     */
    invalidateAdmission() {
        const changed = this.managed && this.authority !== undefined;
        this.authority = undefined;
        this.publications.invalidate(!this.managed, changed);
    }
    /**
     * @returns {Promise<void>}
     */
    async leaveAdmission() {
        this.invalidateAdmission();
        this.kernel.latest = this.kernel.bookmark = undefined;
        const error = new ClientError('CallerChanged');
        for (const call of this.calls)
            call.reject(error);
        this.calls.clear();
        for (const lane of [...this.lanes.values()]) {
            if (lane.record.pending)
                lane.call?.resolve({ tag: 'LocallyUnknown' });
            this.removeLeased(lane);
            await lane.lease.release();
        }
        await this.queues.release(error);
        this.reduce({ tag: 'Forget' });
        this.caller = null;
        this.managedScope = undefined;
    }
    lanes = (/**
     * @type {Map<number, Lane>}
     */
    (new Map()));
    /**
     * @type {Lane[]}
     */
    lanesList = [];
    lanesEpoch = 0;
    streams = new LeasedStreams();
    pendingLanes = new PendingLanes();
    nextLane = 0;
    /**
     * @type {KernelState}
     */
    kernel;
    /**
     * @type {Codec<Frame>}
     */
    frameCodec;
    /**
     * @returns {Phase}
     */
    get phase() { return this.kernel.phase; }
    /**
     * @type {(Socket) | undefined}
     */
    socket;
    /**
     * @type {(import('./round-trip.js').LinkProbe) | undefined}
     */
    probe;
    /**
     * @type {(import('./credit.js').SendWindow) | undefined}
     */
    window;
    /**
     * @type {WindowWant}
     */
    helloWant = { calls: 0, byte_count: 0n, head_bytes: 0 };
    absent = (/**
     * @type {Set<number>}
     */
    (new Set()));
    local = (/**
     * @type {Map<bigint, QueuedCall>}
     */
    (new Map()));
    nextLocal = 0n;
    inbox = new Inbox();
    callWriter = new CallWriter();
    /**
     * @type {boolean}
     */
    plainReduce;
    /**
     * @type {Array<(() => void | Promise<void>) | undefined>}
     */
    workFns = [];
    /**
     * @type {Array<Promise<void> | undefined>}
     */
    workPromises = [];
    /**
     * @type {Array<(() => void) | undefined>}
     */
    workResolves = [];
    /**
     * @type {Array<((error: unknown) => void) | undefined>}
     */
    workRejects = [];
    workHead = 0;
    workTail = 0;
    workRunning = false;
    workScheduled = false;
    pumpQueued = false;
    /**
     * @type {KeyedTime}
     */
    keyed;
    /**
     * @type {(unknown) | undefined}
     */
    timer;
    /**
     * @type {(unknown) | undefined}
     */
    stableTimer;
    /**
     * @type {Clock}
     */
    clock;
    /**
     * @type {(() => void) | undefined}
     */
    removeBrowserWake;
    /**
     * @type {Subscriptions}
     */
    subscriptions;
    /**
     * @type {PublicationDriver}
     */
    publications;
    intentPrefix = randomGeneration() & (maxU64 << 64n);
    stateListeners = (/**
     * @type {Set<(state: State, lastCloseCode?: number) => void>}
     */
    (new Set()));
    intentListeners = (/**
     * @type {Set<() => void>}
     */
    (new Set()));
    nextIntent = 0n;
    nextIntentNum = 0;
    /**
     * @returns {bigint}
     */
    mintIntent() {
        if (this.nextIntentNum < 0x1fffffffffffff)
            return this.intentPrefix | BigInt(++this.nextIntentNum);
        this.nextIntent = (this.nextIntent || BigInt(this.nextIntentNum)) + 1n;
        return this.intentPrefix | this.nextIntent;
    }
    /**
     * @returns {Subscriptions}
     */
    makeSubscriptions() {
        return new Subscriptions(this.kernel.findWant, {
            ready: () => this.phase.tag === 'Ready' && this.socket !== undefined,
            pacing: this.settings,
            backlog: () => this.socket?.bufferedAmount ?? 0,
            write: frame => this.roomFrame(frame),
            clock: this.clock,
            roundTrip: () => this.roundTrip,
        }, () => { this.enqueueVoid(() => this.subscribeAll()); }, handle => {
            const { effects } = this.reduce({ tag: 'Host', value: { tag: 'Unsubscribe', value: handle } });
            for (const { operation, request } of effects)
                if (request.tag === 'Send') {
                    this.enqueueVoid(() => this.send(request.value, this.phase.epoch, operation));
                }
        });
    }
    calls = (/**
     * @type {Fifo<QueuedCall>}
     */
    (new Fifo()));
    /**
     * @type {Queues}
     */
    queues;
    /**
     * @type {OrderedDispatch}
     */
    ordered;
    release = new ReleaseObserver();
    /**
     * @type {Snapshots}
     */
    snapshots;
    /** The installation's kept images: durable pins and their offline reopen policy. */
    /**
     * @returns {KeptImages}
     */
    get kept() {
        return this.snapshots.kept;
    }
    /**
     * @returns {Basis | undefined}
     */
    basis() {
        const phase = this.phase, domain = this.kernel.positionDomain;
        if (phase.tag !== 'Ready' || !this.socket || !domain || this.release.deployment?.length !== 32)
            return;
        return { deployment: (/**
             * @type {Uint8Array<ArrayBufferLike>}
             */
            (this.release.deployment)), history: domain.store, branch: domain.branch, version: phase.version };
    }
    /** Pins the image the handle's interest holds now, at most `maxBytes` of content, or refuses it
     * when null: the query's declaration does not permit a durable pin. A released handle pins nothing. */
    /**
     * @param {object} handle
     * @param {number | null} maxBytes
     * @returns {Promise<PinResult>}
     */
    pin(handle, maxBytes) {
        const sub = this.subscriptions.held(handle);
        if (!sub)
            return Promise.resolve({ tag: 'Refused', reason: 'Released' });
        return this.snapshots.pin(sub, maxBytes);
    }
    /** The handle's committed value withdrew its scope (a Place's denial): its kept record becomes a
     * tombstone and no later image refreshes it. A released handle holds no record. */
    /**
     * @param {object} handle
     * @returns {Promise<void>}
     */
    withdraw(handle) {
        const sub = this.subscriptions.held(handle);
        if (this.managed && sub)
            this.endInterest(sub, 'Revoked');
        return sub ? this.snapshots.withdraw(sub) : Promise.resolve();
    }
    /** Binds `caller` now, online or offline, without waiting for a Welcome: every subscription ends,
     * no snapshot or kept image of the previous Caller survives, and its intents stay stored. A
     * connection reopens so the next Welcome proves the account (CLIENT-SPEC §6 "Caller"). */
    /**
     * @param {Caller} caller
     * @returns {Promise<void>}
     */
    async switchCaller(caller) {
        if (this.managed)
            throw new ClientError('WelcomeRequired');
        if (!validCaller(caller))
            throw new TypeError('InvalidCaller');
        await this.enqueue(async () => {
            const tag = this.phase.tag, connected = !canReconnect(this.phase) && tag !== 'Initial' && tag !== 'SubjectTooLong';
            if (sameCaller(this.caller, caller) || tag === 'Closed' || tag === 'Fenced' || tag === 'StorageUnavailable')
                return;
            if (connected)
                await this.run({ tag: 'Transient', epoch: this.phase.epoch });
            this.endSubscriptions('CallerChanged');
            await this.installation(state => this.bindCaller(state, caller));
            if (connected && canReconnect(this.phase))
                this.reconnect();
        });
    }
    // Ends every subscription without a frame to the Place: each handle's last unit is `Ended`.
    /**
     * @param {string} reason
     * @returns {void}
     */
    endSubscriptions(reason) {
        for (const sub of [...this.subscriptions.entries])
            this.endInterest(sub, reason);
    }
    /**
     * @param {Sub} sub
     * @param {string} reason
     * @returns {void}
     */
    endInterest(sub, reason) {
        const handles = this.subscriptions.ids(sub);
        this.subscriptions.remove(sub);
        const { effects } = this.reduce({ tag: 'Host', value: { tag: 'Unsubscribe', value: sub.handle } });
        if (this.managed)
            for (const { operation, request } of effects) {
                if (request.tag === 'Send')
                    this.writeFrame(request.value, this.phase.epoch, operation);
            }
        for (const handle of handles)
            this.publications.emit({ tag: 'Ended', handle, reason, fates: [] });
    }
    /**
     * @type {() => void}
     */
    readyResolve = (/**
     * @type {() => void}
     */
    ((/**
     * @type {unknown}
     */
    (undefined))));
    /**
     * @type {(error: unknown) => void}
     */
    readyReject = (/**
     * @type {(error: unknown) => void}
     */
    ((/**
     * @type {unknown}
     */
    (undefined))));
    /**
     * @type {Promise<void>}
     */
    ready;
    /**
     * @param {Options} options
     * @param {Installation} state
     * @param {Want[]} wants
     * @param {FindBinding} bindingFor
     * @param {readonly Leased[]} leased
     * @param {BoundSettings} settings
     * @param {KernelState} opened
     */
    constructor(options, state, wants, bindingFor, leased, settings, opened) {
        this.options = options;
        this.wants = wants;
        this.bindingFor = bindingFor;
        this.settings = settings;
        this.generation = state.generation;
        this.installationId = state.installation;
        this.managed = options.managed === true;
        this.frameCodec = this.managed ? managedFrames() : options.frame ?? protocolFrame;
        const nativeCodec = this.frameCodec === protocolFrame;
        this.plainReduce = this.reduce === Session.prototype.reduce;
        // The kernel copies the request at admission. MemoryStorage can preserve
        // that copy while the request bytes and want stay inside the client.
        this.recovery = new RecoveryDriver(options.storage, { installation: state.installation, generation: state.generation }, () => this.run({ tag: 'Stop', state: 'Fenced', outcome: 'LocallyUnknown' }), nativeCodec && options.returnedError === undefined);
        this.caller = this.managed ? null : state.caller;
        for (const [stream, lease, binding] of leased)
            this.addLeased(stream, state.streams[stream], lease, binding);
        this.clock = options.clock ?? defaultClock;
        this.keyed = new KeyedTime(this.clock);
        this.queues = new Queues({ storage: options.storage, scope: { installation: state.installation, generation: state.generation },
            managedScope: () => this.managedScope, retain: options.retain ?? 'none', clock: this.clock, ageMs: settings.queueAgeMs, caller: () => this.caller, bindingFor, returnedError: options.returnedError,
            locked: fn => this.installationLock(fn), patch: (streams, queue) => this.patchStorage(streams, queue),
            admitMemory: (records, slots, count) => this.admitMemory(records, slots, count),
            admitMemoryLocked: (records, slots, count) => this.admitMemoryLocked(records, slots, count),
            admitMemoryOneLocked: record => this.admitMemoryOneLocked(record),
            noteSent: this.plainReduce ? (intent, position, row) => setSentPhase(this.kernel, intent, position, row) : undefined,
            notePreparing: this.plainReduce ? (intent, row) => setPreparingPhase(this.kernel, intent, row) : undefined,
            reduce: event => this.reduce(event), record: delivery => this.publications.record(delivery),
            recordOrdered: (call, intent, outcome, version, position) => this.publications.recordOrdered(call, intent, outcome, version, position),
            withdrawn: () => this.intentsChanged(),
            enqueue: fn => this.enqueue(fn), enqueueVoid: fn => this.enqueueVoid(fn),
            idle: () => this.workIdle(),
            pump: () => this.schedulePump(), issue: () => this.scheduleIssue(),
            timeout: call => this.drop(call, {}),
            leaseLost: () => this.apply({ tag: 'LeaseLost', value: this.kernel.lease ?? 0n }) });
        this.ordered = new OrderedDispatch({
            fence: async () => {
                if (!this.managed) {
                    await this.writeStorage(fresh(this.installationId));
                    await this.snapshots.clear();
                }
                await this.run({ tag: 'Stop', state: 'Fenced', outcome: 'LocallyUnknown' });
            },
            capacity: (stream, p, request, reply) => eventCallback(() => options.onQueueCapacity?.(stream, p, request, reply)),
            recovered: items => this.publications.recovered(items), resubscribe: () => this.subscribeAll(),
            undecided: queue => this.publications.undecided(queue),
            gone: slot => this.absent.has(slot),
            argumentLimit: slot => Number((/**
             * @type {bigint}
             */
            ((/**
             * @type {readonly import("./client-api.js").Stub[]}
             */
            (options.stubs))[slot].argsMax))),
            managed: this.managed, canResume: () => !this.managed || this.admission?.recovery === true,
            queues: this.queues, caller: () => this.caller, now: () => this.keyed.now(),
            clock: () => this.clock.now(), deadline: () => this.settings.deadlineMs,
            current: () => this.phase.tag === 'Ready' && this.socket !== undefined,
            transact: fn => this.installation(fn), rows: fn => this.installationRows(fn),
            acquireLedger: () => this.managed ? undefined : this.acquireMemoryLedger(), releaseLedger: () => this.releaseMemoryLedger(),
            shareRequest: () => this.recovery.shareRequest,
            save: state => this.writeStorage(state),
            patch: (records, intents) => this.patchStorage(records, intents),
            send: frame => this.writeFrame(frame, this.phase.epoch),
            sendOrdered: this.plainReduce && nativeCodec
                ? (scratch, count, cursorCount) => this.sendOrdered(scratch, count, cursorCount) : undefined,
            sendOrderedOne: this.plainReduce && nativeCodec
                ? (handle, epoch, key, position, slot, deadline, arg, once, cursors, cursorCount) => this.sendOrderedOne(handle, epoch, key, position, slot, deadline, arg, once, cursors, cursorCount) : undefined,
            pump: () => this.schedulePump(),
            retry: (ms, fn) => this.clock.set(fn, ms), fail: () => this.incompatible(1008),
        }, nativeCodec);
        this.httpAuthority = new HttpAuthority(() => this.state, () => credential(this.phase), options.credential !== undefined, (cause, retried) => this.run({ tag: retried ? 'Unbound' : 'CredentialLost', cause }), work => this.enqueue(work));
        this.snapshots = new Snapshots(options.storage, settings.imagesBytes, () => this.caller, sub => bindingFor(sub.want)?.kind === 'query', () => ({ caller: this.caller, generation: this.generation, admission: this.authority }), { managed: this.managed, release: options.offline?.release ?? [], basis: () => this.basis() });
        this.kernel = opened;
        this.subscriptions = this.makeSubscriptions();
        this.publications = new PublicationDriver(this.subscriptions, {
            plainReduce: this.plainReduce,
            managed: this.managed,
            admitted: () => !this.managed || this.admission !== undefined,
            phase: () => this.phase, state: () => this.kernel,
            owed: () => owedRecoveries(this.lanes.values(), this.kernel.scope),
            run: event => this.run(event),
            reduce: input => this.reduce(input),
            publishVersion: (epoch, version) => this.publishVersion(epoch, version),
            inspectOutcomes: (done, local) => inspectOutcomes(this.streams, this.local, done, local),
            collectAnswers: (rows, version, seen, out) => collectAnswers(this.streams, rows, version, seen, out, true),
            complete: done => this.completeCalls(done),
            outcomes: (rows, version) => this.outcomes(rows, version),
            adjacent: (frames, publish, directOne, directBatch) => this.ordered.adjacent(frames, publish, directOne, directBatch),
            handoff: publish => this.ordered.handoff(publish),
            ordered: (rows, version) => this.ordered.answers(rows, version),
            finishLocal: (id, outcome, version) => this.finishLocal(id, outcome, version),
            incompatible: (code, epoch) => this.incompatible(code, epoch),
            resubscribe: () => this.subscribeAll(),
            applyCredit: grant => { if (this.window?.apply(this.window.epoch, grant))
                this.scheduleIssue(); },
            pump: () => this.schedulePump(),
            queueOf: handle => this.ordered.queueOf(handle),
            published: subs => this.snapshots.published(subs),
            suspend: () => this.snapshots.kept.suspend(this.caller),
        });
        if (options.onPublication)
            this.publications.observe(options.onPublication);
        this.ready = new Promise((resolve, reject) => { this.readyResolve = resolve; this.readyReject = reject; });
        void this.ready.catch(() => { });
    }
    /**
     * @param {string} stream
     * @param {StreamRecord} record
     * @param {Lease} lease
     * @param {Binding} [binding]
     * @returns {Lane}
     */
    addLeased(stream, record, lease, binding) {
        /**
         * @type {Lane}
         */
        const lane = { id: this.nextLane++, stream, record, lease, binding };
        this.lanes.set(lane.id, lane);
        this.lanesList.push(lane);
        this.lanesEpoch++;
        this.streams.set(stream, lane);
        this.pendingLanes.add(lane);
        this.watchLease(lane, lease);
        return lane;
    }
    /**
     * @param {Lane} lane
     * @returns {void}
     */
    removeLeased(lane) {
        this.lanes.delete(lane.id);
        const idx = this.lanesList.indexOf(lane);
        if (idx >= 0) {
            const last = (/**
             * @type {Lane}
             */
            (this.lanesList.pop()));
            if (idx < this.lanesList.length)
                this.lanesList[idx] = last;
        }
        this.lanesEpoch++;
        this.streams.delete(lane.stream);
        this.pendingLanes.remove(lane);
    }
    /**
     * @param {Lane} lane
     * @param {Lease} lease
     * @returns {void}
     */
    watchLease(lane, lease) {
        void lease.lost.then(() => this.enqueue(async () => {
            if (this.lanes.get(lane.id) === lane && lane.lease === lease && this.state !== 'Closed')
                await this.apply({ tag: 'LeaseLost', value: this.kernel.lease ?? 0n });
        }));
    }
    /**
     * @returns {Promise<void>}
     */
    whenReady() { return this.ready; }
    // The session's round trip; undefined until its first Pong. A new session starts a new estimate.
    /**
     * @returns {import('./round-trip.js').RoundTrip | undefined}
     */
    get roundTrip() { return this.probe?.estimate; }
    /**
     * @param {() => void | Promise<void>} fn
     * @returns {Promise<void>}
     */
    enqueue(fn) {
        this.inbox.seal();
        this.queues.sealSubmissions();
        /**
         * @type {() => void}
         */
        let resolve = (/**
         * @type {() => void}
         */
        ((/**
         * @type {unknown}
         */
        (undefined))));
        /**
         * @type {(error: unknown) => void}
         */
        let reject = (/**
         * @type {(error: unknown) => void}
         */
        ((/**
         * @type {unknown}
         */
        (undefined))));
        const next = (/**
         * @type {Promise<void>}
         */
        (new Promise((ok, fail) => { resolve = ok; reject = fail; })));
        const i = this.workTail++;
        this.workFns[i] = fn;
        this.workPromises[i] = next;
        this.workResolves[i] = resolve;
        this.workRejects[i] = reject;
        this.scheduleWork();
        return next;
    }
    /**
     * @param {() => void | Promise<void>} fn
     * @returns {void}
     */
    enqueueVoid(fn) {
        this.inbox.seal();
        this.queues.sealSubmissions();
        const i = this.workTail++;
        this.workFns[i] = fn;
        this.workPromises[i] = undefined;
        this.workResolves[i] = undefined;
        this.workRejects[i] = undefined;
        this.scheduleWork();
    }
    /**
     * @returns {void}
     */
    scheduleWork() {
        if (!this.workRunning && !this.workScheduled) {
            this.workScheduled = true;
            void completed.then(this.drainWork);
        }
    }
    resumeWork = (/**
     * @returns {void}
     */
    () => {
        this.workRunning = false;
        if (this.workHead < this.workTail)
            this.drainWork();
    });
    /**
     * @param {Promise<void> | undefined} promise
     * @param {((error: unknown) => void) | undefined} reject
     * @param {unknown} error
     * @returns {boolean}
     */
    failTask(promise, reject, error) {
        if (reject) {
            reject(error);
            promise?.catch(silent);
        }
        if (error instanceof ClientError)
            return false;
        const stopped = this.unavailable(error);
        if (stopped !== undefined && stopped instanceof Promise) {
            stopped.then(this.resumeWork, this.resumeWork);
            return true;
        }
        return false;
    }
    drainWork = (/**
     * @returns {void}
     */
    () => {
        this.workScheduled = false;
        if (this.workRunning)
            return;
        this.workRunning = true;
        const fns = this.workFns, promises = this.workPromises, resolves = this.workResolves, rejects = this.workRejects;
        while (this.workHead < this.workTail) {
            const i = this.workHead++;
            const fn = (/**
             * @type {() => void | Promise<void>}
             */
            (fns[i])), promise = promises[i], resolve = resolves[i], reject = rejects[i];
            fns[i] = undefined;
            if (resolve !== undefined) {
                promises[i] = undefined;
                resolves[i] = undefined;
                rejects[i] = undefined;
            }
            if (this.workHead === this.workTail)
                this.workHead = this.workTail = 0;
            /**
             * @type {void | Promise<void>}
             */
            let result;
            try {
                result = fn();
            }
            catch (error) {
                if (this.failTask(promise, reject, error))
                    return;
                continue;
            }
            if (result !== undefined && result instanceof Promise) {
                result.then(() => {
                    resolve?.();
                    this.resumeWork();
                }, error => {
                    if (!this.failTask(promise, reject, error))
                        this.resumeWork();
                });
                return;
            }
            resolve?.();
        }
        this.workRunning = false;
    });
    /**
     * @returns {WindowWant}
     */
    openingDemand() {
        if (!this.managed)
            return this.callDemand();
        let bytes = 0;
        for (const [slot, want] of this.wants.entries()) {
            const limit = (/**
             * @type {bigint}
             */
            ((/**
             * @type {readonly import("./client-api.js").Stub[]}
             */
            (this.options.stubs))[slot].argsMax));
            bytes = Math.max(bytes, Math.min(0xffffffff, Number(limit) + queueHeader(want)));
        }
        return { calls: bytes ? 1 : 0, byte_count: BigInt(bytes), head_bytes: 0 };
    }
    /**
     * @returns {WindowWant}
     */
    callDemand() {
        return this.ordered.demand(callDemand(this.pendingLanes, this.lanes.values(), this.local.values(), this.calls), this.window);
    }
    /**
     * @param {bigint} attempt
     * @param {number} epoch
     * @returns {void}
     */
    openSocket(attempt, epoch) {
        /**
         * @type {Socket}
         */
        let socket;
        // The neutral entry lets a Place on another wire revision answer Close 4405 instead of HTTP 400.
        // A page cannot set a header on its WebSocket upgrade, so the credential is one more
        // offered subprotocol entry (RUNNER-SPEC "Upgrade credential"). The Place selects only
        // the wire revision.
        const token = credential(this.phase);
        const protocol = this.managed ? managedProtocol : subprotocol;
        const offered = token ? [protocol, neutralSubprotocol, bearerEntry + base64url(token)] : [protocol, neutralSubprotocol];
        try {
            socket = (this.options.socket ?? openBrowserSocket)(this.options.url, offered);
        }
        catch {
            void this.apply({ tag: 'Lost', values: [attempt, 1006] });
            return;
        }
        this.socket = socket;
        socket.binaryType = 'arraybuffer';
        socket.onopen = () => {
            this.enqueueVoid(() => {
                if (current(this.phase, { epoch }))
                    this.reduce({ tag: 'Demand', value: this.openingDemand() });
                return this.complete(attempt, { tag: 'Done' });
            });
        };
        const { hard, reserve } = (/**
         * @type {import("./kernel.js").Open}
         */
        (this.kernel.open));
        const retired = () => this.managed && this.socket !== socket;
        const receive = this.inbox.receiver(epoch, this.frameCodec, hard.bytes - reserve.bytes, recordOffer((/**
         * @type {import("./kernel.js").Open}
         */
        (this.kernel.open))), {
            schedule: drain => { this.enqueueVoid(drain); },
            capacity: bytes => { this.enqueueVoid(() => this.publications.rawCapacity(bytes, epoch)); },
            frame: frame => retired() ? undefined : this.advance({ tag: 'Received', values: [attempt, frame] }),
            credit: this.plainReduce ? (wireEpoch, calls, byteCount, shareCalls, shareBytes) => {
                if (this.kernel.attempt !== attempt || (this.phase.tag !== 'Ready' && this.phase.tag !== 'Placing'))
                    return false;
                if (this.window?.applyRaw(wireEpoch, calls, byteCount, shareCalls, shareBytes))
                    this.scheduleIssue();
                return true;
            } : undefined,
            invalid: () => this.incompatible(1007, epoch),
            settle: frames => retired() ? undefined : this.publications.receiveAdjacent(frames, epoch, this.local.size > 0),
        });
        const probe = this.probe = new LinkProbe(this.clock, this.frameCodec, bytes => socket.send(bytes));
        let open = true;
        socket.onmessage = event => { if (open && this.phase.epoch === epoch && !probe.receive(event.data))
            receive(event); };
        socket.onclose = ({ code }) => {
            open = false;
            probe.stop();
            // A send that was waiting for the installation lock must not reach a closed socket.
            if (this.socket === socket)
                this.socket = undefined;
            // The images clear in the turn that observes the close. The loss itself is ordered
            // after the frames this socket delivered before it.
            if (current(this.phase, { epoch })) {
                this.reduce({ tag: 'RetireInstances' });
                this.invalidateAdmission();
                for (const sub of this.subscriptions.entries)
                    this.restoreImage(sub, true);
            }
            this.enqueueVoid(() => this.apply({ tag: 'Lost', values: [attempt, code] }));
        };
        // The Close event distinguishes a peer Close from browser status 1006.
        socket.onerror = () => { };
    }
    // A stored image (after a transport loss, only a kept one) becomes the interest's image, held and not current, published as one replacement with no Fate unless its own content or a deletion came first.
    /**
     * @param {Sub} sub
     * @returns {void}
     */
    restoreImage(sub, kept = false) {
        if (this.managed)
            return;
        void this.snapshots.read(sub, kept).then(found => found && this.enqueue(async () => {
            if (!found.valid())
                return;
            const content = this.subscriptions.restore(sub, found.snapshot, found.cover);
            if (content?.length)
                this.publications.emit({ tag: 'Batch', content, events: [], fates: [] });
        })).catch(() => { });
    }
    /**
     * @param {State} state
     * @returns {void}
     */
    setState(state) {
        this.state = state;
        this.httpAuthority.stateChanged(state);
        if (state !== 'CredentialNeeded' && !credentialUsable(state)) {
            for (const call of this.calls)
                this.publications.reject(call, connectionError(this.phase, state));
            this.calls.clear();
        }
        // A stored intent waits through every other state (CLIENT-SPEC §6 "Open").
        if (state === 'Closed' || state === 'Fenced' || state === 'StorageUnavailable')
            this.queues.detachAll(connectionError(this.phase, state));
        // The snapshots go when the binding ends (CLIENT-SPEC §6 "Image snapshot").
        if (!this.managed && (state === 'Unbound' || state === 'BindingRevoked')) {
            // The kept records are revoked now, before any queued work can commit a pin.
            void this.snapshots.kept.revoke().catch(() => { });
            void this.enqueue(() => this.snapshots.clear()).catch(() => { });
        }
        if (this.managed && state === 'Ready')
            this.intentsChanged();
        if (this.stateListeners.size !== 0) {
            for (const listen of [...this.stateListeners])
                eventCallback(() => listen(state, this.closeCode));
        }
    }
    /**
     * @param {'arguments'} [access]
     * @returns {(PendingIntent | Omit<PendingIntent, 'arguments'>)[]}
     */
    pending(access) {
        if (!this.canCall())
            return [];
        return pendingIntents(this.kernel, access === 'arguments');
    }
    /** The export key and decoded arguments of an intent whose entry, with its fingerprints and
     * recovery, is one the loaded bindings name; undefined if no canonical key is available. */
    /**
     * @param {Pick<PendingIntent, 'entry' | 'arguments'>} intent
     * @returns {{key: string; args: unknown} | undefined}
     */
    decodeIntent(intent) {
        const slot = this.kernel.findWant(intent.entry), stub = slot === undefined ? undefined : this.options.stubs?.[slot];
        return typeof stub?.key === 'string' ? { key: stub.key, args: stub.args.decode(intent.arguments) } : undefined;
    }
    /** Reports each later change of `state`, with the close code that caused it when there is one. */
    /**
     * @param {(state: State, lastCloseCode?: number) => void} listener
     * @returns {() => void}
     */
    observeState(listener) {
        this.stateListeners.add(listener);
        return () => this.stateListeners.delete(listener);
    }
    /** Reports each stored intent the host submits or withdraws and each set of intents loaded from
     * storage, before the call returns. A Fate reaches observers in its publication instead. */
    /**
     * @param {() => void} listener
     * @returns {() => void}
     */
    observeIntents(listener) {
        this.intentListeners.add(listener);
        return () => this.intentListeners.delete(listener);
    }
    /**
     * @returns {void}
     */
    intentsChanged() {
        if (this.intentListeners.size === 0)
            return;
        for (const listen of [...this.intentListeners])
            eventCallback(listen);
    }
    /**
     * @param {unknown} error
     * @returns {Promise<void>}
     */
    async unavailable(error) {
        if (this.phase.tag === 'Closed')
            return;
        await this.run({ tag: 'Stop', state: 'StorageUnavailable', cause: error });
    }
    /**
     * @template T
     * @param {(state: Installation) => Promise<T>} fn
     * @returns {Promise<T | undefined>}
     */
    async installation(fn) {
        return this.installationLock(async () => {
            const state = await this.recovery.current([...this.lanes.values()].map(lane => lane.stream), this.caller);
            return state ? fn(state) : this.installationFenced();
        });
    }
    /**
     * @template T
     * @param {(rows: InstallationRows) => T | Promise<T>} fn
     * @returns {T | undefined | Promise<T | undefined>}
     */
    installationRows(fn) {
        return (/**
         * @type {typeof this.installationLock<T | undefined>}
         */
        (this.installationLock))(() => {
            const rows = this.recovery.currentRows(this.lanes, this.caller);
            if (rows !== undefined && rows instanceof Promise)
                return rows.then(current => current ? fn(current) : this.installationFenced());
            return rows ? fn(rows) : this.installationFenced();
        });
    }
    /**
     * @returns {MemoryLedger | Promise<undefined> | undefined}
     */
    acquireMemoryLedger() {
        const storage = this.options.storage;
        if (!storage[tryMemoryLock]?.())
            return undefined;
        const ledger = this.recovery.currentLedger(this.lanes, this.caller, this.lanesEpoch);
        if (ledger === undefined) {
            (/**
             * @type {() => void}
             */
            (storage[unlockMemoryLock]))();
            return undefined;
        }
        if (ledger === false) {
            return this.installationFenced().finally(() => (/**
             * @type {() => void}
             */
            (storage[unlockMemoryLock]))());
        }
        return ledger;
    }
    /**
     * @returns {void}
     */
    releaseMemoryLedger() {
        (/**
         * @type {() => void}
         */
        (this.options.storage[unlockMemoryLock]))();
    }
    /**
     * @param {readonly Stored[]} records
     * @param {(MemorySlot | undefined)[]} slots
     * @param {number} [count]
     * @returns {true | undefined}
     */
    admitMemory(records, slots, count) {
        const ledger = this.recovery.ledger();
        if (!ledger)
            return;
        ledger.admit(records, slots, this.recovery.shareRequest, count);
        return true;
    }
    /**
     * @param {readonly Stored[]} records
     * @param {(MemorySlot | undefined)[]} slots
     * @param {number} count
     * @returns {true | undefined}
     */
    admitMemoryLocked(records, slots, count) {
        const storage = this.options.storage;
        if (!storage[tryMemoryLock]?.())
            return undefined;
        try {
            const ledger = this.recovery.ledger();
            if (!ledger)
                return undefined;
            ledger.admit(records, slots, this.recovery.shareRequest, count);
            return true;
        }
        finally {
            (/**
             * @type {() => void}
             */
            (storage[unlockMemoryLock]))();
        }
    }
    /**
     * @param {Stored} record
     * @returns {MemorySlot | undefined}
     */
    admitMemoryOneLocked(record) {
        const storage = this.options.storage;
        if (!storage[tryMemoryLock]?.())
            return undefined;
        try {
            const ledger = this.recovery.ledger();
            if (!ledger)
                return undefined;
            return ledger.admitOne(record, this.recovery.shareRequest);
        }
        finally {
            (/**
             * @type {() => void}
             */
            (storage[unlockMemoryLock]))();
        }
    }
    /**
     * @param {number} epoch
     * @param {bigint} version
     * @returns {void}
     */
    publishVersion(epoch, version) {
        if (!this.plainReduce) {
            this.reduce({ tag: 'Phase', event: { tag: 'PublishedVersion', epoch, version } });
            return;
        }
        const phase = this.kernel.phase;
        if (phase.epoch !== epoch || phase.tag !== 'Ready')
            return;
        phase.version = version;
        const domain = this.kernel.positionDomain;
        if (domain) {
            const bookmark = this.kernel.bookmark;
            if (bookmark && bookmark.store === domain.store && bookmark.branch === domain.branch) {
                bookmark.version = version;
            }
            else {
                this.kernel.bookmark = { store: domain.store, branch: domain.branch, version };
            }
        }
    }
    /**
     * @returns {Promise<undefined>}
     */
    async installationFenced() {
        await this.run({ tag: 'Stop', state: 'Fenced', outcome: 'LocallyUnknown' });
        return undefined;
    }
    /**
     * @template T
     * @param {() => T | Promise<T>} fn
     * @returns {T | Promise<T>}
     */
    installationLock(fn) {
        const owned = this.options.storage[runMemoryInstallation]?.(fn);
        return owned ? owned.value : this.waitForInstallation(fn);
    }
    /**
     * @template T
     * @param {() => T | Promise<T>} fn
     * @returns {Promise<T>}
     */
    async waitForInstallation(fn) {
        const lock = await this.recovery.acquire(true);
        if (!lock) {
            const error = new ClientError('StorageUnavailable');
            await this.unavailable(error);
            throw error;
        }
        try {
            return await fn();
        }
        finally {
            await lock.release();
        }
    }
    /** Every kernel input passes through here. The Tap build overrides it; this build has no other seam. */
    /**
     * @param {KernelEvent} input
     * @param {bigint} [callKey]
     * @returns {Transition}
     */
    reduce(input, callKey) {
        return step(this.kernel, input, callKey);
    }
    /**
     * @param {KernelEvent} input
     * @returns {Promise<void> | undefined}
     */
    advance(input) {
        const { state, actions } = this.reduce(input);
        const first = actions[0];
        if (actions.length === 1 && first.tag === 'Credit') {
            if (this.window?.apply(...first.frame.values))
                this.scheduleIssue();
            return;
        }
        if (actions.length)
            return this.effects(state.phase, actions);
    }
    /**
     * @param {KernelEvent} input
     * @returns {Promise<void>}
     */
    apply(input) {
        return this.advance(input) ?? completed;
    }
    /**
     * @param {Event} event
     * @returns {Promise<void>}
     */
    run(event) {
        if (event.tag === 'CallFinished' || event.tag === 'RetryElapsed') {
            const lane = this.lanes.get(event.lane);
            if (lane?.record.pending)
                this.pendingLanes.candidates.add(lane);
        }
        return this.apply({ tag: 'Phase', event });
    }
    /**
     * @param {DriverRequest} request
     * @returns {StepEffect}
     */
    effect(request) {
        const { effects: [effect] } = this.reduce({ tag: 'Request', request });
        return effect;
    }
    /**
     * @param {DriverRequest} request
     * @returns {bigint}
     */
    request(request) { return this.effect(request).operation; }
    /**
     * @param {Uint8Array} bytes
     * @param {number} epoch
     * @returns {void}
     */
    writeRaw(bytes, epoch) {
        if (!this.socket || this.phase.epoch !== epoch)
            return;
        if (this.kernel.operation === maxU64)
            throw new RangeError('Driver operation IDs exhausted');
        this.kernel.operation++;
        // WebSocket.send snapshots before returning. An injected socket may retain its argument.
        try {
            this.socket.send(this.options.socket ? bytes.slice() : bytes);
        }
        catch {
            void this.run({ tag: 'Transient', epoch });
        }
    }
    /**
     * @param {OrderedFrameScratch} scratch
     * @param {number} count
     * @param {number} cursorCount
     * @returns {void}
     */
    sendOrdered(scratch, count, cursorCount) {
        this.writeRaw(this.callWriter.encodeOrdered(scratch, count, cursorCount), this.phase.epoch);
    }
    /**
     * @param {bigint} handle
     * @param {bigint} epoch
     * @param {Uint8Array} key
     * @param {bigint} position
     * @param {number} slot
     * @param {number} deadline
     * @param {Uint8Array} arg
     * @param {boolean} once
     * @param {readonly import('./protocol/frame.js').SettledCursor[]} cursors
     * @param {number} cursorCount
     * @returns {void}
     */
    sendOrderedOne(handle, epoch, key, position, slot, deadline, arg, once, cursors, cursorCount) {
        this.writeRaw(this.callWriter.encodeOrderedOne(handle, epoch, key, position, slot, deadline, arg, once, cursors, cursorCount), this.phase.epoch);
    }
    /**
     * @param {Frame} frame
     * @param {number} epoch
     * @param {bigint} [operation]
     * @returns {void}
     */
    writeFrame(frame, epoch, operation) {
        if (!this.socket || this.phase.epoch !== epoch)
            return;
        operation ??= this.request({ tag: 'Send', value: frame });
        try {
            const codec = this.frameCodec;
            if (codec === protocolFrame && (frame.tag === 'Call' || frame.tag === 'Window')) {
                const bytes = frame.tag === 'Call' ? this.callWriter.encode(...frame.values)
                    : this.callWriter.encodeWindow(frame.values[0], frame.values[1].calls, frame.values[1].byte_count, frame.values[1].head_bytes, frame.values[2], frame.values[3], frame.values[4]);
                // WebSocket.send snapshots before returning. An injected socket may retain its argument.
                this.socket.send(this.options.socket ? bytes.slice() : bytes);
            }
            else
                this.socket.send(codec.encode(frame));
            void this.complete(operation, { tag: 'Done' });
        }
        catch {
            void this.complete(operation, { tag: 'Failed', value: 'transport send failed' });
            void this.run({ tag: 'Transient', epoch });
        }
    }
    /**
     * @param {Installation} state
     * @returns {Promise<void>}
     */
    async writeStorage(state) {
        await this.recovery.commit({ state, lease: this.kernel.lease ?? 0n,
            streams: this.recovery.streams(this.lanes.values(), state.streams, this.caller),
            issue: request => this.effect(request), complete: (id, value) => this.complete(id, value) });
    }
    /**
     * @param {StreamEdits} patch
     * @param {QueueEdits} [queue]
     * @returns {true | Promise<boolean>}
     */
    patchStorage(patch, queue) {
        return this.recovery.patch(patch, queue);
    }
    /**
     * @param {bigint} operation
     * @param {DriverCompletion} completion
     * @returns {Promise<void>}
     */
    complete(operation, completion) {
        return this.apply({ tag: 'Completed', values: [operation, completion] });
    }
    /**
     * @param {number} ms
     * @param {() => void} expired
     * @returns {unknown}
     */
    arm(ms, expired) {
        const read = this.request({ tag: 'Clock' });
        const now = BigInt(Math.max(0, Math.floor(this.clock.now())));
        this.reduce({ tag: 'Completed', values: [read, { tag: 'Time', value: now }] });
        const operation = this.request({ tag: 'WaitUntil', value: now + BigInt(Math.ceil(ms)) });
        return this.clock.set(() => {
            if (this.reduce({ tag: 'Completed', values: [operation, { tag: 'Done' }] }).completed)
                expired();
        }, ms);
    }
    /**
     * @param {Event} event
     * @returns {void}
     */
    post(event) {
        this.enqueueVoid(() => this.run(event));
    }
    /**
     * @param {Phase} _scope
     * @param {readonly SessionAction[]} _actions
     * @returns {Promise<void>}
     */
    effects(_scope, _actions) { return absent(); }
    /**
     * @param {readonly Completion[]} _done
     * @returns {Promise<void>}
     */
    completeCalls(_done) { return absent(); }
    /**
     * @param {readonly Done[]} _rows
     * @param {bigint} _deliveryVersion
     * @returns {Promise<void>}
     */
    outcomes(_rows, _deliveryVersion) { return absent(); }
    /**
     * @param {bigint} _id
     * @param {Outcome<Uint8Array>} _outcome
     * @param {bigint} [_deliveryVersion]
     * @returns {Promise<void>}
     */
    finishLocal(_id, _outcome, _deliveryVersion) { return absent(); }
    /**
     * @param {number} _code
     * @param {number} [_epoch]
     * @returns {Promise<void>}
     */
    incompatible(_code, _epoch) { return absent(); }
    /**
     * @param {Frame} _frame
     * @returns {void}
     */
    roomFrame(_frame) { return absent(); }
    /**
     * @returns {Promise<void>}
     */
    subscribeAll() { return absent(); }
    /**
     * @param {Frame} _frame
     * @param {number} _epoch
     * @param {bigint} [_operation]
     * @returns {Promise<void>}
     */
    send(_frame, _epoch, _operation) { return absent(); }
    /**
     * @returns {void | Promise<void>}
     */
    pump() { return absent(); }
    /**
     * @type {(unknown) | undefined}
     */
    idleTimer;
    /**
     * @returns {void}
     */
    cancelIdle() {
        if (this.idleTimer !== undefined)
            this.clock.clear(this.idleTimer);
        this.idleTimer = undefined;
    }
    reportIdle = () => {
        this.idleTimer = undefined;
        this.pumpQueued = true;
        this.enqueuePump();
    };
    /**
     * @returns {void}
     */
    schedulePump() {
        if (this.pumpQueued)
            return;
        const queued = this.queues.width;
        // Keep an idle report separate from dispatch. A refill can spend the
        // existing grant without first withdrawing and requesting the same window.
        if (!queued && !this.kernel.pending.size && this.window?.canIdleAfterRefill) {
            this.idleTimer ??= this.clock.set(this.reportIdle, 0);
            return;
        }
        if (this.idleTimer !== undefined)
            this.cancelIdle();
        this.pumpQueued = true;
        if (queued > 1)
            afterTurn(this.enqueuePump);
        else if (this.window) {
            const depth = this.kernel.pending.size - this.kernel.stored.count + queued;
            const waiting = this.calls.size + this.pendingLanes.unsent + Math.max(0, queued - this.ordered.inFlight);
            this.window.flush(depth === 1 && waiting === 0 ? 0 : depth, this.clock, this.enqueuePump);
        }
        else
            this.enqueuePump();
    }
    enqueuePump = () => { this.enqueueVoid(this.runPump); };
    runPump = () => { this.pumpQueued = false; return this.pump(); };
    // A socket that has seen its Close drops what it is given, before its close event runs.
    /**
     * @returns {boolean}
     */
    linked() { return this.socket !== undefined && (this.socket.readyState ?? 1) === 1; }
    // A call written on a lost connection can only settle LocallyUnknown. A program that was blocked
    // or suspended can submit before its host delivers a Close that is already here, so after a
    // silence its socket events go first. The second turn follows a whole poll of the event loop.
    /**
     * @returns {boolean}
     */
    mayIssue() {
        if (!this.linked())
            return false;
        if (!this.probe?.silent)
            return true;
        if (!this.pumpQueued) {
            this.pumpQueued = true;
            afterTurn(() => afterTurn(this.caughtUp));
        }
        return false;
    }
    caughtUp = () => { this.probe?.caughtUp(); this.enqueuePump(); };
    /**
     * @returns {void}
     */
    scheduleIssue() {
        if (!this.issueQueued && this.queues.width > 1 && (!this.workTail || this.workFns[this.workTail - 1] !== this.runPump)) {
            this.issueQueued = true;
            this.enqueueVoid(this.runIssue);
        }
        this.schedulePump();
    }
    issueQueued = false;
    // A burst can queue both dispatch callbacks. They consume durable submissions in order.
    // Active work or any other queued operation separates writes, even behind a pending pump.
    /**
     * @returns {boolean}
     */
    workIdle() {
        if (this.workRunning)
            return false;
        for (let i = this.workHead; i < this.workTail; i++) {
            const fn = this.workFns[i];
            if (fn !== this.runIssue && fn !== this.runPump)
                return false;
        }
        return true;
    }
    runIssue = () => {
        this.issueQueued = false;
        if (this.phase.tag !== 'Ready' || !this.window || !this.canCall() || this.queues.deadlines.dueClock(this.clock) || !this.mayIssue())
            return;
        return this.ordered.pump(this.window);
    };
    /**
     * @param {QueuedCall} _call
     * @param {{error?: unknown}} _why
     * @returns {Promise<void>}
     */
    drop(_call, _why) { return absent(); }
    /**
     * @param {Installation} _state
     * @param {Caller} _caller
     * @returns {Promise<void>}
     */
    bindCaller(_state, _caller) { return absent(); }
    /**
     * @returns {void}
     */
    reconnect() { return absent(); }
}
