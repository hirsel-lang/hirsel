#include "hirsel_core_rt.h"

__attribute__((visibility("hidden"))) extern int32_t
__hirsel_default_embed(const HirselCoreCompilerOperations *, const HirselCoreOsConfig *,
                       const HirselCoreView *, const HirselCoreSourceTable *, HirselCoreEntry,
                       const uint8_t *, size_t, uint8_t);

int32_t hirsel_embed_harness_register(const HirselCoreOsConfig *config, const HirselCoreView *names,
                                      const HirselCoreSourceTable *sources, HirselCoreEntry entry,
                                      const uint8_t *manifest, size_t len, uint8_t waits) {
    return __hirsel_default_embed(&hirsel_core_os_compiler_ops, config, names, sources, entry,
                                  manifest, len, waits);
}
