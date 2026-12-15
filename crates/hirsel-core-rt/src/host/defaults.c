#include "hirsel_core_rt.h"

__attribute__((visibility("hidden"))) extern HirselCoreOpenProcess
__hirsel_default_process(const HirselCoreOsConfig *, const HirselCoreCompilerOperations *);

__attribute__((visibility("hidden"))) extern uint8_t
__hirsel_default_run(const HirselCoreCompilerOperations *, const HirselCoreOsConfig *,
                     const HirselCoreView *, HirselCoreEntry);

HirselCoreOpenProcess hirsel_core_os_process_new(const HirselCoreOsConfig *config) {
    return __hirsel_default_process(config, &hirsel_core_os_compiler_ops);
}

uint8_t hirsel_core_os_run(const HirselCoreOsConfig *config, const HirselCoreView *names,
                           HirselCoreEntry entry) {
    return __hirsel_default_run(&hirsel_core_os_compiler_ops, config, names, entry);
}
