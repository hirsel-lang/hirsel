#ifndef HIRSEL_CORE_TASKS_H
#define HIRSEL_CORE_TASKS_H
#include "hirsel_core_rt.h"
/* clean: the value's resumable cleanup in place, run on the active drain;
   for a task input, which the child body always cleans, not a recipe but
   nonzero when that cleanup runs no program code, never waits and nests to
   a fixed depth, so a task cancelled before entry needs no stack. */
typedef struct {
    size_t bytes, alignment;
    uint64_t logical;
    HirselCoreDropRecipe clean;
} HirselCoreValueLayout;
typedef struct { HirselCoreValueLayout input, result; } HirselCoreTaskLayout;
typedef uint8_t (*HirselCoreTaskBody)(HirselCoreContext *, void *destination, void *input);
typedef struct HirselCoreTask HirselCoreTask;
typedef struct { HirselCoreTask *task; uint64_t available; uint8_t status; } HirselCoreSpawn;
#define HIRSEL_CORE_SPAWN_TAPE_REFUSED 2
/* FORM #121: an ended or faulted taped Tasks grant returns a null task,
   unchanged available and HIRSEL_CORE_SPAWN_TAPE_REFUSED. Capacity returns
   a null task and available with status zero. Input remains caller-owned
   on null spawn. */
HirselCoreSpawn hirsel_core_spawn(HirselCoreContext *, uint64_t tasks, uint64_t bytes, void *input,
    HirselCoreTaskBody, HirselCoreTaskLayout, uint64_t site);
void hirsel_core_cancel(HirselCoreContext *, HirselCoreTask *);
/* MEM-19 widen/give_back. admitted 1 on success, else 0 and available is
   the Capacity's room. Neither waits nor is a cancellation point. */
typedef struct { uint64_t admitted; uint64_t available; } HirselCoreResize;
HirselCoreResize hirsel_core_widen(HirselCoreContext *, HirselCoreTask *, uint64_t bytes);
HirselCoreResize hirsel_core_give_back(HirselCoreContext *, uint64_t bytes);
void hirsel_core_yield(HirselCoreContext *);
typedef struct { uint8_t kind; HirselCoreCauseCell *causes; uint8_t status; } HirselCoreJoin;
/* kind: 0 result, 1 Failed(chain), 2 Cancelled(chain).
   status 1 means the joiner failed, still owns the handle for cleanup. */
HirselCoreJoin hirsel_core_join(HirselCoreContext *, HirselCoreTask *, void *result, uint64_t site);
/* Never waits and never fails: kind as join's, or 3 while the child runs, a poll
   that leaves the handle with the caller. Not a cancellation point. */
typedef struct { uint8_t kind; HirselCoreCauseCell *causes; } HirselCoreTryJoin;
HirselCoreTryJoin hirsel_core_try_join(HirselCoreContext *, HirselCoreTask *, void *result);
/* Result finalizer failure belongs to the abandoning task: returns status 1. */
uint8_t hirsel_core_task_drop(HirselCoreContext *, HirselCoreTask *);
/* Inside a running drain, the holder's cleanup is handed over at point:
   these return whether it was (receiver and task always; Latest at its last handle). */
bool hirsel_core_task_release(HirselCoreContext *, HirselCoreTask *, HirselCoreWorklist *, uint64_t point);
typedef struct { HirselCoreChannel *sender, *receiver; uint64_t available; uint8_t status; } HirselCoreChannelNew;
HirselCoreChannelNew hirsel_core_channel_new(HirselCoreContext *, uint64_t capacity, HirselCoreValueLayout, uint64_t site);
uint64_t hirsel_core_channel_depth(const HirselCoreChannel *);
HirselCoreChannel *hirsel_core_channel_sender(HirselCoreChannel *);
typedef struct { bool transferred; uint8_t status; } HirselCoreTransfer;
HirselCoreTransfer hirsel_core_send(HirselCoreContext *, HirselCoreChannel *, void *input, uint64_t site);
/* Full is a no-effect poll, not a cancellation point. Poll fairness offers
   other runnable tasks a turn at least every 64 polls; Ok never switches.
   The decision is fixed before scheduling, including if a peer drains it. */
uint8_t hirsel_core_try_send(HirselCoreChannel *, void *input);
HirselCoreTransfer hirsel_core_receive(HirselCoreContext *, HirselCoreChannel *, void *destination, uint64_t site);
/* kind: 0 item, 1 Empty, 2 Closed. Status 1 is cancellation or clock failure. */
typedef struct { uint8_t kind, status; } HirselCoreReceiveUntil;
HirselCoreReceiveUntil hirsel_core_receive_until(HirselCoreContext *, HirselCoreChannel *,
    void *destination, uint8_t present, uint64_t clock, uint64_t deadline, uint64_t site);
/* Empty is a poll (scheduler choice, no cancellation); Closed is terminal. */
uint8_t hirsel_core_try_receive(HirselCoreChannel *, void *destination);
uint64_t hirsel_core_try_receive_many(HirselCoreChannel *, void *list, uint64_t width);
uint64_t hirsel_core_try_send_many(HirselCoreChannel *, void *list, uint64_t width);
uint64_t hirsel_core_try_relay(HirselCoreChannel *source, HirselCoreChannel *destination, uint64_t limit);
void hirsel_core_sender_drop(HirselCoreChannel *);
/* Ends sends and wakes the senders that wait. The items and the hold stay with the caller. */
void hirsel_core_receiver_close(HirselCoreChannel *);
uint8_t hirsel_core_receiver_drop(HirselCoreContext *, HirselCoreChannel *);
bool hirsel_core_receiver_release(HirselCoreContext *, HirselCoreChannel *, HirselCoreWorklist *, uint64_t point);
/* CONC-13 Latest[T]: one swappable Arc holder. new admits the root (null keeps
   node with the caller); read returns a new share of the root's Arc.
   publish installs node and releases the old holder. The Arc event immediately
   follows the Latest event.
   Events: SENDERS for the handle count, LATEST_PUBLISH, LATEST_READ
   (value 0). None waits, fails or observes cancellation. */
typedef struct HirselCoreLatest HirselCoreLatest;
typedef struct { HirselCoreLatest *latest; uint64_t available; } HirselCoreLatestNew;
HirselCoreLatestNew hirsel_core_latest_new(HirselCoreContext *, void *node, HirselCoreDropRecipe);
HirselCoreLatest *hirsel_core_latest_handle(HirselCoreLatest *);
void hirsel_core_latest_publish(HirselCoreContext *, HirselCoreLatest *, void *node);
void *hirsel_core_latest_read(HirselCoreLatest *);
void hirsel_core_latest_drop(HirselCoreContext *, HirselCoreLatest *);
bool hirsel_core_latest_release(HirselCoreLatest *, HirselCoreWorklist *, uint64_t point);
/* Shared nodes (CONC-15): node points at the atomic count, the payload at +8.
   new admits charge and moves the cross value at x, described by cross
   (bytes, owner rows, row count), into a node homed in the running unit (null
   node: Capacity). share and release are not events; the last release cleans
   and refunds at home. */
typedef struct { void *node; uint64_t available; } HirselCoreSharedNew;
HirselCoreSharedNew hirsel_core_shared_new(HirselCoreContext *, const void *x, const void *cross, uint64_t charge);
void *hirsel_core_shared_share(void *node);
void hirsel_core_shared_release(HirselCoreContext *, void *node);
/* CONC-15 Posted registers: the newest cap values, one Publisher and any number of
   Readers, each at its own position. A value is read from first or source and written
   to destination. shape is its width in bytes doubled, plus one when it is a Shared
   node, and item its logical size. A null publisher or reader is Capacity. Next answers
   0 and a version, 1 and the number missed, 2 for empty or 3 for closed; the waiting
   form answers the same as its kind, with 256 when cancelled. */
typedef struct HirselCorePostedRoot HirselCorePostedRoot;
typedef struct HirselCorePostedReader HirselCorePostedReader;
typedef struct { HirselCorePostedRoot *publisher; HirselCorePostedReader *reader; uint64_t available; } HirselCorePostedNew;
typedef struct { HirselCorePostedReader *reader; uint64_t available; } HirselCorePostedClone;
typedef struct { uint64_t code, number; } HirselCorePostedNext;
HirselCorePostedNew hirsel_core_posted_new(HirselCoreContext *, uint64_t cap, const void *first, uint64_t shape, uint64_t item);
HirselCorePostedClone hirsel_core_posted_reader(HirselCoreContext *, HirselCorePostedReader *);
uint64_t hirsel_core_posted_publish(HirselCoreContext *, HirselCorePostedRoot *, const void *source);
uint64_t hirsel_core_posted_read(HirselCorePostedReader *, void *destination);
HirselCorePostedNext hirsel_core_posted_try_next(HirselCorePostedReader *, void *destination);
HirselCorePostedNext hirsel_core_posted_next_until(HirselCoreContext *, HirselCorePostedReader *, void *destination, uint8_t present, uint64_t clock, uint64_t deadline, uint64_t site);
void hirsel_core_posted_publisher_drop(HirselCoreContext *, HirselCorePostedRoot *);
void hirsel_core_posted_reader_drop(HirselCoreContext *, HirselCorePostedReader *);
/* CAP-4 / CAP-7 / CONC-15 Cores budget handles and dedicated-shard unit spawn. */
typedef struct HirselCoreCores HirselCoreCores;
typedef struct { HirselCoreCores *cores; uint64_t requested; uint64_t available; } HirselCoreCoresSplit;
typedef struct { HirselCoreTask *task; uint64_t requested; uint64_t available; uint8_t status; } HirselCoreSpawnUnit;
uint32_t hirsel_core_cores_available(const HirselCoreCores *);
HirselCoreCoresSplit hirsel_core_cores_split(HirselCoreContext *, const HirselCoreCores *, uint32_t n);
void hirsel_core_cores_drop(HirselCoreContext *, HirselCoreCores *);
HirselCoreSpawnUnit hirsel_core_spawn_unit(HirselCoreContext *, uint64_t tasks, uint64_t bytes, void *input,
    const void *entry, uint64_t site);
HirselCoreSpawnUnit hirsel_core_spawn_unit_on(HirselCoreContext *, uint64_t tasks, const HirselCoreCores *,
    uint64_t bytes, void *input, const void *entry, uint64_t site);
/* Connection channels carry cross values between units. cross is (bytes, owner
   rows, row count); room bounds the charged content bytes in flight. wait false
   polls. Receive kind: 0 item, 1 Closed, 3 Empty, 256 failed or cancelled, or
   2 | (requested << 16) when the receiver lacks capacity, with available set. */
typedef struct { uint8_t kind, status; } HirselCoreConnSend;
typedef struct { uint64_t kind, available; } HirselCoreConnReceive;
HirselCoreChannelNew hirsel_core_conn_new(HirselCoreContext *, uint64_t capacity, uint64_t room, const void *cross,
    uint64_t logical, uint64_t site);
HirselCoreChannel *hirsel_core_conn_client(HirselCoreChannel *);
HirselCoreConnSend hirsel_core_conn_send(HirselCoreContext *, HirselCoreChannel *, void *input, uint64_t site, bool wait);
HirselCoreConnReceive hirsel_core_conn_receive(HirselCoreContext *, HirselCoreChannel *, void *destination,
    uint64_t site, bool wait);
HirselCoreConnReceive hirsel_core_conn_receive_until(HirselCoreContext *, HirselCoreChannel *, void *destination,
    uint8_t present, uint64_t clock, uint64_t deadline, uint64_t site);
void hirsel_core_client_drop(HirselCoreContext *, HirselCoreChannel *);
uint8_t hirsel_core_inbox_drop(HirselCoreContext *, HirselCoreChannel *);
/* Scheduler events include REFUND (foreign refund or hand-over), CHECK_CANCEL
   (no request) and CAPACITY (requested, available). Only Full, Empty, no-request
   check, failed Arc unwrap and Capacity count as polls. */
/* Event dispatch after an emitted Arc update/test. These do not change counts,
   admit storage or return a failure status. release_last follows the last event. */
#endif
