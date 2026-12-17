#include "hirsel_core_rt.h"

struct CompilerTable {
    const void *methods;
    void (*install)(void);
};

__attribute__((visibility("hidden"))) extern const unsigned char
    __hirsel_compiler_methods;
#if defined(__linux__) || (defined(__APPLE__) && !__ENVIRONMENT_IPHONE_OS_VERSION_MIN_REQUIRED__)
__attribute__((visibility("hidden"))) extern void __hirsel_settings_bind(void);
#else
static void __hirsel_settings_bind(void) {}
#endif

struct HirselCoreCompilerOperations {
    const struct CompilerTable *table;
    unsigned char source_pin[32];
    unsigned char guest_role[8];
    unsigned char guest_executable[32];
    unsigned char guest_manifest[32];
    unsigned char guest_providers[32];
};

const struct CompilerTable hirsel_core_os_compiler_workers = {
    &__hirsel_compiler_methods, __hirsel_settings_bind};

const HirselCoreCompilerOperations hirsel_core_os_compiler_ops = {
    .table = &hirsel_core_os_compiler_workers};
