import type {Clock} from './browser.js';
import type {QueuedCall} from './lanes.js';

const slots = 64;
const timerMax = 2147483647;
const bucket = (at: number) => Math.floor(at) & (slots - 1);

// The bucket minimum may still name a cancelled call. That costs one early wake,
// and lets a completion remove its alarm without searching or touching the host timer.
export class Deadlines {
  private readonly buckets = Array.from({length: slots}, (): QueuedCall[] => []);
  private readonly first = new Float64Array(slots).fill(Infinity);
  private next = Infinity;
  private ageNext = Infinity;
  private armed = Infinity;
  private count = 0;
  private timer?: unknown;
  constructor(private readonly clock: Clock, private readonly wake: () => void) {}

  due(now: number): boolean { return this.next <= now; }
  dueClock(clock: Clock): boolean { return (this.count !== 0 || this.ageNext !== Infinity) && this.next <= clock.now(); }

  watchAge(at: number): void {
    if (at >= this.ageNext) return;
    this.ageNext = at;
    if (at < this.next) {
      this.next = at;
      this.arm();
    }
  }
  takeAge(now: number): boolean {
    if (this.ageNext > now) return false;
    this.ageNext = Infinity;
    return true;
  }
  resetAge(at: number): void {
    this.ageNext = at;
    if (at < this.next) {
      this.next = at;
      this.arm();
    }
  }

  remove(call: QueuedCall): void {
    const alarmAt = call.alarmAt;
    if (alarmAt === undefined) return;
    const rows = this.buckets[bucket(alarmAt)], last = rows.pop()!;
    if (last !== call) {
      rows[call.alarmIndex!] = last;
      last.alarmIndex = call.alarmIndex;
    }
    call.alarmAt = call.alarmIndex = undefined;
    this.count--;
  }
  set(call: QueuedCall, at: number): void {
    if (at === Infinity) {
      if (call.alarmAt !== undefined) this.remove(call);
      return;
    }
    if (call.alarmAt === at) return;
    if (call.alarmAt !== undefined) this.remove(call);
    const index = bucket(at);
    call.alarmAt = at;
    call.alarmIndex = this.buckets[index].push(call) - 1;
    this.count++;
    if (at < this.first[index]) this.first[index] = at;
    if (at < this.next) {
      this.next = at;
      this.arm();
    }
  }
  private fire = () => {
    this.timer = undefined;
    this.armed = Infinity;
    this.wake();
  };
  private arm(): void {
    if (this.next >= this.armed) return;
    if (this.timer !== undefined) this.clock.clear(this.timer);
    this.armed = this.next;
    this.timer = this.clock.set(this.fire, Math.max(0, Math.min(timerMax, this.next - this.clock.now())));
  }
  take(now: number): QueuedCall[] {
    const due: QueuedCall[] = [];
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
          if (call.alarmAt! <= now) { this.remove(call); due.push(call); }
          else this.first[i] = Math.min(this.first[i], call.alarmAt!);
        }
      }
      this.next = Math.min(this.next, this.first[i]);
    }
    this.arm();
    return due;
  }
  clear(): void {
    if (this.timer !== undefined) this.clock.clear(this.timer);
    this.timer = undefined;
    this.next = this.ageNext = this.armed = Infinity;
    this.count = 0;
    for (const rows of this.buckets) {
      for (const call of rows) call.alarmAt = call.alarmIndex = undefined;
      rows.length = 0;
    }
    this.first.fill(Infinity);
  }
}
