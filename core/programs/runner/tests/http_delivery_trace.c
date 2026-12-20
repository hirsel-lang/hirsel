#include "hirsel_rt.h"
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct { uint64_t size, align, logical, clean; } Layout;
typedef struct { uint64_t sender, receiver, available; uint8_t status; } Channel;
extern Channel __real_hirsel_core_channel_new(void *, uint64_t, Layout, uint64_t);
extern uint8_t __real_hirsel_core_try_send(uint64_t, uint64_t);

enum { BODY_SENDS = 37, OBJECTS = 65536 };
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static struct { uint64_t sender, sends; } bodies[OBJECTS];
static unsigned count;

Channel __wrap_hirsel_core_channel_new(void *ctx, uint64_t capacity, Layout item, uint64_t site) {
    Channel channel = __real_hirsel_core_channel_new(ctx, capacity, item, site);
    if (!channel.sender) return channel;
    pthread_mutex_lock(&lock);
    // A channel allocation can reuse a previous body's sender address.
    for (unsigned i = 0; i < count; ++i) {
        if (bodies[i].sender == channel.sender) bodies[i].sender = 0;
    }
    if (capacity == BODY_SENDS) {
        if (count == OBJECTS) abort();
        bodies[count++].sender = channel.sender;
    }
    pthread_mutex_unlock(&lock);
    return channel;
}

uint8_t __wrap_hirsel_core_try_send(uint64_t sender, uint64_t data) {
    pthread_mutex_lock(&lock);
    for (unsigned i = 0; i < count; ++i) {
        if (bodies[i].sender == sender) bodies[i].sends++;
    }
    pthread_mutex_unlock(&lock);
    return __real_hirsel_core_try_send(sender, data);
}

__attribute__((destructor)) static void report(void) {
    unsigned runs = 0;
    for (unsigned i = 0; i < count; ++i) runs += bodies[i].sends == BODY_SENDS;
    fprintf(stderr, "L15 body runs: %u\n", runs);
    const char *expected = getenv("HIRSEL_L15_BODY_RUNS");
    if (!expected || runs != strtoul(expected, NULL, 10)) _Exit(1);
}
