// Linux ties PR_SET_PDEATHSIG to the creating thread. Foreign wait helpers
// exit on return, so keep one creator for the lifetime of the host. The
// caller retains its borrowed descriptors and byte slices until exec reports.
#include "pack_runtime.h"
#include <pthread.h>
#define hpr_spawn hpr_spawn_on_parent
#include "pack_spawn.c"
#undef hpr_spawn

typedef struct {
    int image, dir, group;
    const uint8_t *path, *argv, *env;
    const int32_t *map;
    uint64_t length, n, argc, envc, data, files;
    int32_t *error;
    void *result;
    bool done;
} Spawn;

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t changed = PTHREAD_COND_INITIALIZER;
static Spawn *pending;

static void *parent_thread(void *unused) {
    (void)unused;
    pthread_mutex_lock(&lock);
    for (;;) {
        while (!pending) pthread_cond_wait(&changed, &lock);
        Spawn *s = pending;
        s->result = hpr_spawn_on_parent(s->image, s->path, s->length, s->dir, s->group,
                                        s->map, s->n, s->argv, s->argc, s->env, s->envc,
                                        s->data, s->files, s->error, 1);
        s->done = true;
        pending = NULL;
        pthread_cond_broadcast(&changed);
    }
    return NULL;
}

void *hpr_spawn(int32_t image, const uint8_t *path, uint64_t length, int32_t dir,
                int32_t group, const int32_t *map, uint64_t n, const uint8_t *argv,
                uint64_t argc, const uint8_t *env, uint64_t envc, uint64_t data,
                uint64_t files, int32_t *error, uint64_t count) {
    static bool started;
    if (count != 1) return NULL;
    Spawn job = {image, dir, group, path, argv, env, map, length, n, argc, envc,
                 data, files, error, NULL, false};
    pthread_mutex_lock(&lock);
    if (!started) {
        pthread_t thread;
        *error = pthread_create(&thread, NULL, parent_thread, NULL);
        started = !*error;
    }
    if (started) {
        while (pending) pthread_cond_wait(&changed, &lock);
        pending = &job;
        pthread_cond_broadcast(&changed);
        while (!job.done) pthread_cond_wait(&changed, &lock);
    }
    pthread_mutex_unlock(&lock);
    return job.result;
}
