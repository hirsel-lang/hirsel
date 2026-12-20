#if (defined(__linux__) && (defined(__x86_64__) || defined(__aarch64__))) || \
    (defined(__APPLE__) && defined(__aarch64__))
#include <pthread.h>

#pragma GCC visibility push(hidden)
struct hs_resolver_job;
extern void *hs_resolver_worker(void *);

// Only a successful create transfers the first owned job to the fixed entry.
// No other thread receives the fresh joinable handle.
int hs_resolver_start(struct hs_resolver_job *job) {
    pthread_t thread;
    int error = pthread_create(&thread, NULL, hs_resolver_worker, job);
    if (error != 0) return error;
    if (pthread_detach(thread) != 0) __builtin_trap();
    return 0;
}
#pragma GCC visibility pop
#endif
