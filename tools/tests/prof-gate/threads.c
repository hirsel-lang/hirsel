// More threads than rings per thread can cover, all in a function whose line
// table is so long that the reader must not copy it for every lookup.
#include <pthread.h>
#include <stdlib.h>
#include <time.h>

static long now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static long end;

__attribute__((noinline)) unsigned long thread_spin(volatile unsigned long x) {
#include "lines.h"
    return x;
}

static void *work(void *seed) {
    volatile unsigned long x = (unsigned long)seed;
    const struct timespec nap = {0, 5000000};
    while (now_ms() < end) {
        x = thread_spin(x);
        nanosleep(&nap, 0);
    }
    return 0;
}

int main(void) {
    pthread_t t[200];
    end = now_ms() + 1500;
    for (long i = 0; i < 200; i++)
        if (pthread_create(&t[i], 0, work, (void *)i))
            abort();
    for (int i = 0; i < 200; i++)
        pthread_join(t[i], 0);
    return 0;
}
