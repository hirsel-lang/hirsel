/**
 * @import {Clock} from './browser.js'
 */
/**
 * @import {QueuedCall} from './lanes.js'
 */
const slots = 64;
const timerMax = 2147483647;
const bucket = (/**
 * @param {number} at
 */
(at) => Math.floor(at) & (slots - 1));
// The bucket minimum may still name a cancelled call. That costs one early wake,
// and lets a completion remove its alarm without searching or touching the host timer.
export class Deadlines {
    clock;
    wake;
    buckets = Array.from({ length: slots }, (/**
     * @returns {QueuedCall[]}
     */
    () => []));
    first = new Float64Array(slots).fill(Infinity);
    next = Infinity;
    ageNext = Infinity;
    armed = Infinity;
    count = 0;
    /**
     * @type {(unknown) | undefined}
     */
    timer;
    /**
     * @param {Clock} clock
     * @param {() => void} wake
     */
    constructor(clock, wake) {
        this.clock = clock;
        this.wake = wake;
    }
    /**
     * @param {number} now
     * @returns {boolean}
     */
    due(now) { return this.next <= now; }
    /**
     * @param {Clock} clock
     * @returns {boolean}
     */
    dueClock(clock) { return (this.count !== 0 || this.ageNext !== Infinity) && this.next <= clock.now(); }
    /**
     * @param {number} at
     * @returns {void}
     */
    watchAge(at) {
        if (at >= this.ageNext)
            return;
        this.ageNext = at;
        if (at < this.next) {
            this.next = at;
            this.arm();
        }
    }
    /**
     * @param {number} now
     * @returns {boolean}
     */
    takeAge(now) {
        if (this.ageNext > now)
            return false;
        this.ageNext = Infinity;
        return true;
    }
    /**
     * @param {number} at
     * @returns {void}
     */
    resetAge(at) {
        this.ageNext = at;
        if (at < this.next) {
            this.next = at;
            this.arm();
        }
    }
    /**
     * @param {QueuedCall} call
     * @returns {void}
     */
    remove(call) {
        const alarmAt = call.alarmAt;
        if (alarmAt === undefined)
            return;
        const rows = this.buckets[bucket(alarmAt)], last = (/**
         * @type {QueuedCall}
         */
        (rows.pop()));
        if (last !== call) {
            rows[(/**
             * @type {number}
             */
            (call.alarmIndex))] = last;
            last.alarmIndex = call.alarmIndex;
        }
        call.alarmAt = call.alarmIndex = undefined;
        this.count--;
    }
    /**
     * @param {QueuedCall} call
     * @param {number} at
     * @returns {void}
     */
    set(call, at) {
        if (at === Infinity) {
            if (call.alarmAt !== undefined)
                this.remove(call);
            return;
        }
        if (call.alarmAt === at)
            return;
        if (call.alarmAt !== undefined)
            this.remove(call);
        const index = bucket(at);
        call.alarmAt = at;
        call.alarmIndex = this.buckets[index].push(call) - 1;
        this.count++;
        if (at < this.first[index])
            this.first[index] = at;
        if (at < this.next) {
            this.next = at;
            this.arm();
        }
    }
    fire = () => {
        this.timer = undefined;
        this.armed = Infinity;
        this.wake();
    };
    /**
     * @returns {void}
     */
    arm() {
        if (this.next >= this.armed)
            return;
        if (this.timer !== undefined)
            this.clock.clear(this.timer);
        this.armed = this.next;
        this.timer = this.clock.set(this.fire, Math.max(0, Math.min(timerMax, this.next - this.clock.now())));
    }
    /**
     * @param {number} now
     * @returns {QueuedCall[]}
     */
    take(now) {
        /**
         * @type {QueuedCall[]}
         */
        const due = [];
        if (this.armed <= now && this.timer !== undefined) {
            this.clock.clear(this.timer);
            this.timer = undefined;
            this.armed = Infinity;
        }
        this.next = this.ageNext;
        for (let i = 0; i < slots; i++) {
            if (this.first[i] <= now) {
                this.first[i] = Infinity;
                const rows = this.buckets[i];
                for (let j = rows.length - 1; j >= 0; j--) {
                    const call = rows[j];
                    if ((/**
                     * @type {number}
                     */
                    (call.alarmAt)) <= now) {
                        this.remove(call);
                        due.push(call);
                    }
                    else
                        this.first[i] = Math.min(this.first[i], (/**
                         * @type {number}
                         */
                        (call.alarmAt)));
                }
            }
            this.next = Math.min(this.next, this.first[i]);
        }
        this.arm();
        return due;
    }
    /**
     * @returns {void}
     */
    clear() {
        if (this.timer !== undefined)
            this.clock.clear(this.timer);
        this.timer = undefined;
        this.next = this.ageNext = this.armed = Infinity;
        this.count = 0;
        for (const rows of this.buckets) {
            for (const call of rows)
                call.alarmAt = call.alarmIndex = undefined;
            rows.length = 0;
        }
        this.first.fill(Infinity);
    }
}
