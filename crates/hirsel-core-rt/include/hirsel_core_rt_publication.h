#ifndef HIRSEL_CORE_RT_PUBLICATION_H
#define HIRSEL_CORE_RT_PUBLICATION_H
#include "hirsel_core_rt.h"
#include <string.h>

struct HirselCoreCompilerOperations {
    const struct CompilerTable *table;
    uint8_t source_pin[32], guest_pin[32];
};
extern const struct CompilerTable hirsel_core_os_compiler_table;

typedef struct {
    uint64_t compiler, input;
    uint8_t kind, digest[32];
    uint64_t recipe_bytes, closure_objects, object_bytes, decoded_bytes, members, edges, nesting;
} HirselCorePublicationRequest;

/* Only the checked caller and verifier know the owned result slot's layout. */
typedef struct HirselCorePublicationResult HirselCorePublicationResult;
typedef uint8_t (*HirselCorePublicationEntry)(HirselCoreContext *,
    const HirselCorePublicationRequest *, HirselCorePublicationResult *);

typedef struct {
    HirselCoreCompilerOperations grant;
    uint8_t compiler_id[32], checker_id[32];
    HirselCorePublicationEntry verify;
} HirselCorePublicationCompiler;

_Static_assert(sizeof(HirselCoreCompilerOperations) == 72, "Compiler grant ABI");
_Static_assert(offsetof(HirselCorePublicationCompiler, verify) == 136, "publication entry ABI");
_Static_assert(offsetof(HirselCorePublicationRequest, recipe_bytes) == 56, "publication limits ABI");
_Static_assert(sizeof(HirselCorePublicationRequest) == 112, "publication request ABI");

/* Only the installed receiver defines this relocation in read-only storage.
   Its launch binds compiler_ops to &__hirsel_publication_grant_v1.grant. */
__attribute__((visibility("hidden"))) extern const HirselCorePublicationCompiler
    __hirsel_publication_grant_v1;
__attribute__((visibility("hidden"))) extern bool __hirsel_compiler_bound_to_v1(
    const HirselCoreContext *, uint64_t, uint64_t, const HirselCoreCompilerOperations *);

typedef struct { uint8_t status; bool denied; } HirselCorePublicationCall;

/* Denial and task failure both leave the result uninitialized. */
static inline HirselCorePublicationCall hirsel_core_admit_publication(
    HirselCoreContext *context, const uint8_t compiler_id[32], const uint8_t checker_id[32],
    const HirselCorePublicationRequest *request, HirselCorePublicationResult *result, uint64_t site) {
    const HirselCorePublicationCompiler *installed = &__hirsel_publication_grant_v1;
    const uint8_t zero[32] = {0};
    if (!__hirsel_compiler_bound_to_v1(context, request->compiler, request->input, &installed->grant)
        || !installed->verify || !memcmp(installed->compiler_id, zero, 32)
        || !memcmp(installed->checker_id, zero, 32)
        || memcmp(compiler_id, installed->compiler_id, 32)
        || memcmp(checker_id, installed->checker_id, 32))
        return (HirselCorePublicationCall){.denied = true};
    uint8_t status = hirsel_core_check_cancel(context, site);
    if (!status) status = installed->verify(context, request, result);
    return (HirselCorePublicationCall){.status = status};
}
#endif
