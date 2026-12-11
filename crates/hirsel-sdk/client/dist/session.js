import { OrderedDispatch } from './ordered.js';
/**
 * @import {BoundSettings, Options, State} from './client-api.js'
 */
import { ClientError, connectionError } from './client-api.js';
/**
 * @import {Clock, Socket} from './browser.js'
 */
import { defaultClock } from './browser.js';
/**
 * @import {Caller, Installation, InstallationRows, Lease, MemoryLedger, MemorySlot, QueueEdits, Stored, StreamEdits, StreamId, StreamRecord} from './persistence.js'
 */
import { fresh, runMemoryInstallation, maxU64, randomGeneration } from './persistence.js';
import { Subscriptions } from './subscriptions.js';
import { Snapshots } from './snapshots.js';
import { eventCallback } from './event.js';
import { PublicationDriver } from './publication-driver.js';
/**
 * @import {Event, Phase} from './state.js'
 */
import { credential } from './state.js';
/**
 * @import {KernelEvent, KernelState, SessionAction, Transition} from './kernel.js'
 */
import { pendingIntents, step } from './kernel.js';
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
import { Frame as protocolFrame } from './protocol/frame.js';
/**
 * @import {Binding, Completion, FindBinding, Lane, Leased, QueuedCall} from './lanes.js'
 */
import { LeasedStreams, PendingLanes, owedRecoveries, collectAnswers, inspectOutcomes, KeyedTime } from './lanes.js';
/**
 * @import {Item} from './queues.js'
 */
import { Queues } from './queues.js';
import { credentialUsable, HttpAuthority, ReleaseObserver } from './delivery.js';
/**
 * @import {Outcome} from './outcome.js'
 */
// The state of one open client and the plumbing every part of it shares: the serialized work
// queue, the kernel step, storage writes under the installation lock, and timers. `Client` in
// live.ts adds the session's behaviour.
// The checked JavaScript build has no abstract members, so `Client` overrides these bodies.
const completed = Promise.resolve();
const silent = () => { };
/**
 * @typedef {{ readonly fn: () => void | Promise<void>; readonly resolve?: () => void; readonly reject?: (error: unknown) => void }} WorkTask
 */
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
    // The version of an earlier client's stored state that this open deleted, or undefined.
    /**
     * @type {number | undefined}
     */
    discardedStorage;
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
    lanes = (/**
     * @type {Map<number, Lane>}
     */
    (new Map()));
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
    /**
     * @type {WorkTask[]}
     */
    workQueue = [];
    workHead = 0;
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
        this.discardedStorage = options.storage.discarded;
        this.frameCodec = options.frame ?? protocolFrame;
        const nativeCodec = this.frameCodec === protocolFrame;
        // The kernel copies the request at admission. MemoryStorage can preserve
        // that copy while the request bytes and want stay inside the client.
        this.recovery = new RecoveryDriver(options.storage, { installation: state.installation, generation: state.generation }, () => this.run({ tag: 'Stop', state: 'Fenced', outcome: 'LocallyUnknown' }), nativeCodec && options.returnedError === undefined);
        this.caller = state.caller;
        for (const [stream, lease, binding] of leased)
            this.addLeased(stream, state.streams[stream], lease, binding);
        this.clock = options.clock ?? defaultClock;
        this.keyed = new KeyedTime(this.clock);
        this.queues = new Queues({ storage: options.storage, scope: { installation: state.installation, generation: state.generation },
            clock: this.clock, ageMs: settings.queueAgeMs, caller: () => this.caller, bindingFor, returnedError: options.returnedError,
            locked: fn => this.installationLock(fn), patch: (streams, queue) => this.patchStorage(streams, queue),
            admitMemory: (records, slots) => this.admitMemory(records, slots),
            reduce: event => this.reduce(event), record: delivery => this.publications.record(delivery),
            withdrawn: () => this.intentsChanged(),
            enqueue: fn => this.enqueue(fn), enqueueVoid: fn => this.enqueueVoid(fn),
            pump: () => this.schedulePump(), expired: item => this.expire(item),
            timeout: call => this.drop(call, {}),
            leaseLost: () => this.apply({ tag: 'LeaseLost', value: this.kernel.lease ?? 0n }) });
        this.ordered = new OrderedDispatch({
            fence: async () => {
                await this.writeStorage(fresh(this.installationId));
                await this.snapshots.clear();
                await this.run({ tag: 'Stop', state: 'Fenced', outcome: 'LocallyUnknown' });
            },
            capacity: (stream, p, request, reply) => eventCallback(() => options.onQueueCapacity?.(stream, p, request, reply)),
            recovered: items => this.publications.recovered(items), resubscribe: () => this.subscribeAll(),
            gone: slot => this.absent.has(slot),
            queues: this.queues, caller: () => this.caller, now: () => this.keyed.now(),
            clock: () => this.clock.now(), deadline: () => this.settings.deadlineMs,
            current: () => this.phase.tag === 'Ready' && this.socket !== undefined,
            transact: fn => this.installation(fn), rows: fn => this.installationRows(fn),
            ledger: fn => this.installationLedger(fn), shareRequest: () => this.recovery.shareRequest,
            save: state => this.writeStorage(state),
            patch: (records, intents) => this.patchStorage(records, intents),
            send: frame => this.writeFrame(frame, this.phase.epoch), pump: () => this.schedulePump(),
            retry: (ms, fn) => this.clock.set(fn, ms), fail: () => this.incompatible(1008),
        }, nativeCodec);
        this.httpAuthority = new HttpAuthority(() => this.state, () => credential(this.phase), options.credential !== undefined, (cause, retried) => this.run({ tag: retried ? 'Unbound' : 'CredentialLost', cause }), work => this.enqueue(work));
        this.snapshots = new Snapshots(options.storage, settings.imagesBytes, () => this.caller, sub => bindingFor(sub.want)?.kind === 'query');
        this.kernel = opened;
        this.subscriptions = this.makeSubscriptions();
        this.publications = new PublicationDriver(this.subscriptions, {
            phase: () => this.phase, state: () => this.kernel,
            owed: () => owedRecoveries(this.lanes.values(), this.kernel.scope),
            run: event => this.run(event),
            reduce: input => this.reduce(input),
            inspectOutcomes: (done, local) => inspectOutcomes(this.streams, this.local, done, local),
            collectAnswers: (rows, version, seen, out) => collectAnswers(this.streams, rows, version, seen, out, true),
            complete: done => this.completeCalls(done),
            outcomes: (rows, version) => this.outcomes(rows, version),
            adjacent: (frames, publish) => this.ordered.adjacent(frames, publish),
            handoff: publish => this.ordered.handoff(publish),
            ordered: (rows, version) => this.ordered.answers(rows, version),
            finishLocal: (id, outcome, version) => this.finishLocal(id, outcome, version),
            incompatible: (code, epoch) => this.incompatible(code, epoch),
            resubscribe: () => this.subscribeAll(),
            applyCredit: grant => { if (this.window?.apply(this.window.epoch, grant))
                this.schedulePump(); },
            pump: () => this.schedulePump(),
            published: subs => this.snapshots.published(subs),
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
        this.streams.set(stream, lane);
        this.pendingLanes.add(lane);
        this.watchLease(lane, lease);
        return lane;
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
        const next = (/**
         * @type {Promise<void>}
         */
        (new Promise((resolve, reject) => {
            this.workQueue.push({ fn, resolve, reject });
        })));
        void next.catch(silent);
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
        this.workQueue.push({ fn });
        this.scheduleWork();
    }
    /**
     * @returns {void}
     */
    scheduleWork() {
        if (!this.workRunning && !this.workScheduled) {
            this.workScheduled = true;
            queueMicrotask(this.drainWork);
        }
    }
    resumeWork = (/**
     * @returns {void}
     */
    () => {
        this.workRunning = false;
        if (this.workHead < this.workQueue.length)
            this.drainWork();
    });
    /**
     * @param {WorkTask} task
     * @param {unknown} error
     * @returns {boolean}
     */
    failTask(task, error) {
        task.reject?.(error);
        if (error instanceof ClientError)
            return false;
        const stopped = this.unavailable(error);
        if (stopped instanceof Promise) {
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
        while (this.workHead < this.workQueue.length) {
            const task = this.workQueue[this.workHead];
            this.workQueue[this.workHead++] = (/**
             * @type {WorkTask}
             */
            ((/**
             * @type {unknown}
             */
            (undefined))));
            if (this.workHead === this.workQueue.length)
                this.workQueue.length = this.workHead = 0;
            /**
             * @type {void | Promise<void>}
             */
            let result;
            try {
                result = task.fn();
            }
            catch (error) {
                if (this.failTask(task, error))
                    return;
                continue;
            }
            if (result instanceof Promise) {
                result.then(() => {
                    task.resolve?.();
                    this.resumeWork();
                }, error => {
                    if (!this.failTask(task, error))
                        this.resumeWork();
                });
                return;
            }
            task.resolve?.();
        }
        this.workRunning = false;
    });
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
        if (state === 'Unbound' || state === 'BindingRevoked')
            void this.enqueue(() => this.snapshots.clear()).catch(() => { });
        for (const listen of [...this.stateListeners])
            eventCallback(() => listen(state, this.closeCode));
    }
    /**
     * @param {'arguments'} [access]
     * @returns {(PendingIntent | Omit<PendingIntent, 'arguments'>)[]}
     */
    pending(access) {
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
            if (rows instanceof Promise)
                return rows.then(current => current ? fn(current) : this.installationFenced());
            return rows ? fn(rows) : this.installationFenced();
        });
    }
    /**
     * @template T
     * @param {(ledger: MemoryLedger) => T | Promise<T>} fn
     * @returns {{value: T | undefined | Promise<T | undefined>} | undefined}
     */
    installationLedger(fn) {
        let used = false;
        const owned = this.options.storage[runMemoryInstallation]?.(() => {
            const ledger = this.recovery.currentLedger(this.lanes, this.caller);
            if (ledger === undefined)
                return undefined;
            used = true;
            return ledger ? fn(ledger) : this.installationFenced();
        });
        return used ? owned : undefined;
    }
    /**
     * @param {readonly Stored[]} records
     * @param {(MemorySlot | undefined)[]} slots
     * @returns {true | undefined}
     */
    admitMemory(records, slots) {
        const ledger = this.recovery.ledger();
        if (!ledger)
            return;
        ledger.admit(records, slots, this.recovery.shareRequest);
        return true;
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
                this.schedulePump();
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
     * @param {Frame} _frame
     * @param {number} _epoch
     * @param {bigint} [_operation]
     * @returns {void}
     */
    writeFrame(_frame, _epoch, _operation) { absent(); }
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
     * @returns {void}
     */
    schedulePump() { return absent(); }
    /**
     * @param {QueuedCall} _call
     * @param {{error?: unknown}} _why
     * @returns {Promise<void>}
     */
    drop(_call, _why) { return absent(); }
    /**
     * @param {Item} _item
     * @returns {Promise<void>}
     */
    expire(_item) { return absent(); }
}
