// Two threads share one count through the runtime. A private count is not theirs to share,
// so ThreadSanitizer must stop `private` inside the runtime and pass `atomic`.
#include "../../include/hirsel_core_rt.h"
#include <assert.h>
#include <pthread.h>
#include <string.h>

static uint64_t count = 1;
static bool atomic;

static void *share(void *unused) {
    for (int i = 0; i < 1000; ++i) hirsel_core_share(&count, atomic);
    return unused;
}

int main(int argc, char **argv) {
    pthread_t threads[2];
    atomic = argc == 2 && !strcmp(argv[1], "atomic");
    for (int i = 0; i < 2; ++i) assert(!pthread_create(&threads[i], NULL, share, NULL));
    for (int i = 0; i < 2; ++i) assert(!pthread_join(threads[i], NULL));
    assert(!atomic || count == 2001);
    return 0;
}
