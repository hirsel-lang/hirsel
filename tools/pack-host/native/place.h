#ifndef PACK_HOST_PLACE_H
#define PACK_HOST_PLACE_H
#include "pack_exec.h"

typedef struct { uint64_t text, size, fd, entry, readers; } Record;
typedef struct Place Place;
typedef struct {
    size_t bytes, align;
    uint64_t logical;
    HirselCoreDropRecipe clean;
} PlaceLayout;
typedef struct { void *handle; uint64_t available; } HeldAdmission;
HeldAdmission hpr_place_held_new(HirselCoreContext *, const void *, const uint8_t *,
                                 uint64_t, const PlaceLayout *);
bool hpr_place_held_take(void *, const uint8_t *, void *);
uint8_t hpr_place_held_drop(HirselCoreContext *, void *);
bool hpr_place_held_release(HirselCoreContext *, void *, HirselCoreWorklist *, uint64_t);
int hpr_place_map(Place **, Record *, const uint8_t *, size_t, const uint8_t *, size_t,
              const uint64_t *, const uint8_t *, size_t);
int hpr_place_reserve(Place **, Record *, size_t, size_t, uint64_t *, size_t);
void hpr_place_free(Place *);
int hpr_place_start(Place *, HirselCoreContext *, const HirselCoreProcessConfig *);
int hpr_place_call(Place *, HirselCoreContext *, bool, uint64_t, uint64_t *, uint64_t);
int hpr_place_freeze(Place *, uint64_t, uint64_t *);
int hpr_place_finish(Place *, HirselCoreContext *);
int hpr_place_literal(Place *, uint8_t *, size_t);
int hpr_place_key(Place *, uint8_t *, size_t);
uint64_t hpr_place_data(Place *);
typedef struct { HirselCoreStringMessage message; void *held; } PlaceReply;
PlaceReply hpr_place_recorded(void);
bool hpr_place_child_held(void *);
bool hpr_place_reply(HirselCoreContext *, HirselCoreStringMessage, void *);
bool hpr_place_detach(Place *, void *);
int hpr_place_finalize(Place *, HirselCoreContext *, void *);
int hpr_transfer_held(uint64_t, uint64_t, uint64_t, uint64_t, void *, uint64_t *);
int hpr_escape_message(uint64_t, uint64_t, uint64_t, uint64_t, HirselCoreStringMessage, uint64_t *);
uint64_t hpr_place_allowance(Place *);
bool hpr_place_view(Place *, const uint8_t **, size_t *);
enum {
    SCOPE, EPOCH, MOUNTS, ALLOWANCE, ACTIVATE, FACT, KEY, DROP, FACTORY,
    ADAPTER, DESCRIPTOR, TABLE_SIZE, TABLE_ALIGN, NAME, NAME_LEN,
    GRANTED, GRANT_DESCRIPTOR, HANDOFF, OUTPUT, PLAN_WORDS = OUTPUT + 4
};
#endif
