#ifndef HIRSEL_CORE_DIRECT_H
#define HIRSEL_CORE_DIRECT_H
#include "hirsel_core_rt.h"
/* Direct host entries that emitted code calls. */
HirselCoreSpawnUnit hirsel_core_spawn_unit(HirselCoreContext *, uint64_t tasks, uint64_t bytes, void *input,
    const void *entry, uint64_t site);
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
/* Offers other runnable tasks a turn. */
bool hirsel_core_direct_yield(HirselCoreContext *);
/* Foreign calls. resolve returns null when the library or symbol is missing.
   cleanup releases the live foreign handles the path table finds in value. */
void *hirsel_core_foreign_resolve(HirselCoreContext *, const void *library, const void *name, const void *version);
uint8_t hirsel_core_foreign_call(HirselCoreContext *, const void *call, void *args, void *out, uint64_t site);
void hirsel_core_foreign_cleanup(HirselCoreContext *, void *value, const void *paths, uint64_t words);
HirselCoreHostOutcome hirsel_core_protected_invoke(HirselCoreContext *, const void *, const void *, uint64_t, uint64_t,
    const void *, const void *, uint64_t, void *, void *, void *, uint64_t);
/* Typed decode: the limits in order, then the output slot. Returns the status. */
uint8_t hirsel_core_data_decode(HirselCoreContext *, const void *witness, const void *bytes,
    uint64_t input, uint64_t depth, uint64_t nodes, uint64_t collection, uint64_t decoded,
    uint64_t comparison, uint64_t diagnostics, uint64_t validation_steps, uint64_t validation_bytes,
    void *output, uint64_t site);
#endif
