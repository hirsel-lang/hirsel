#ifndef HIRSEL_PACK_EXEC_H
#define HIRSEL_PACK_EXEC_H

#include "../../../runtime/include/hirsel_core_rt.h"

/* Runtime-owned opaque values. Only the installed worker can construct these. */
typedef struct HirselPackPlan HirselPackPlan;
typedef struct HirselPackExecution HirselPackExecution;
typedef struct HirselPackInputs HirselPackInputs;
typedef struct HirselPackRefusal HirselPackRefusal;
typedef struct HirselHostPool HirselHostPool;
typedef struct HirselPackRun HirselPackRun;

typedef void (*PackEnded)(uintptr_t, uint16_t);
typedef HirselPackRun *PackOpen(const HirselPackPlan *, const HirselPackExecution *,
                               HirselPackInputs *, HirselPackRefusal *);
typedef bool PackAdmit(const HirselHostPool *, HirselPackRun *, HirselCoreEntry,
                       uintptr_t, PackEnded);
typedef bool PackStop(const HirselPackRun *, bool);
typedef void PackClose(HirselPackRun *);
typedef HirselCoreResize PackWiden(HirselCoreContext *, uint64_t, uint64_t);
typedef HirselCoreResize PackGiveBack(HirselCoreContext *, uint64_t);

extern PackOpen hirsel_core_pack_open;
extern PackAdmit hirsel_core_pack_admit;
extern PackStop hirsel_core_pack_stop;
extern PackClose hirsel_core_pack_close;
extern PackWiden hirsel_core_widen_unit_root;
extern PackGiveBack hirsel_core_give_back_unit_root;

enum PackKind { PACK_SERVING, PACK_PREPARE, PACK_REPLACEMENT, PACK_CANDIDATE };

/* The loader supplies checked bindings, never an address from a guest.
   The owner pins the entry, registration and resident mounts until release. */
typedef struct {
    void *owner;
    uint64_t scope, epoch, mounts, code_bytes;
    HirselCoreEntry entry;
} PackImage;

typedef struct {
    const HirselPackPlan *plan;
    const HirselPackExecution *execution;
    HirselPackInputs *inputs;
    HirselPackRefusal *refusal;
    const HirselHostPool *pool;
} PackLaunch;

/* Installed once before starting workers. All operations run on the trusted
   host side. load consumes a checked offer on success. open consumes inputs
   even on refusal. publish must check the lease and expected head together
   with the registration commit. A failed stage owns no registration.
   retire waits for final pins with wait=true, else returns EBUSY if held. None may reenter Hirsel
   on a Foreign caller's stack. */
typedef struct {
    int (*load)(uint64_t offer, enum PackKind, PackImage *);
    void (*release)(void *owner);
    int (*launch)(void *owner, PackLaunch *);
    PackOpen *open;
    PackAdmit *admit;
    PackStop *stop;
    PackClose *close;
    int (*stage)(void *owner, HirselPackRun *, enum PackKind, uint64_t head,
                 uint64_t lease, uint64_t *registration);
    int (*publish)(void *owner, uint64_t registration, uint64_t head, uint64_t lease);
    void (*abandon)(void *owner, uint64_t registration);
    int (*retire)(void *owner, uint64_t registration, bool wait);
    /* Resolve only inside a funded operation of the calling Unit. */
    HirselCoreContext *(*unit)(uint64_t *ceiling);
    PackWiden *widen;
    PackGiveBack *give_back;
} PackRuntime;

bool hpr_install(const PackRuntime *);

#define HIRSEL_PACK_KERNEL_OPS \
    .open = hirsel_core_pack_open, .admit = hirsel_core_pack_admit, \
    .stop = hirsel_core_pack_stop, .close = hirsel_core_pack_close, \
    .widen = hirsel_core_widen_unit_root, .give_back = hirsel_core_give_back_unit_root

#endif
