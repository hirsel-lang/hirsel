#include "hirsel_core_rt.h"

struct HirselCoreCompilerOperations {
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

const HirselCoreCompilerOperations hirsel_core_os_compiler_ops = {
    &__hirsel_compiler_methods, __hirsel_settings_bind};
