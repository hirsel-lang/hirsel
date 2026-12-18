#include <unistd.h>

__attribute__((visibility("hidden"))) long hs_sample_tick_rate(void) {
    return sysconf(_SC_CLK_TCK);
}
