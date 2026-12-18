// Link with resolver_worker.c and -pthread -Wl,--wrap=pthread_create.
#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <errno.h>
#include <netdb.h>
#include <pthread.h>
#include <stdlib.h>
#include <unistd.h>

struct hs_resolver_job {
    pthread_t issuer;
    int gate, ready;
};

extern int hs_resolver_start(struct hs_resolver_job *);

static int refuse;
extern int __real_pthread_create(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
int __wrap_pthread_create(pthread_t *thread, const pthread_attr_t *attr, void *(*start)(void *), void *job) {
    if (refuse) return EAGAIN;
    return __real_pthread_create(thread, attr, start, job);
}

void *hs_resolver_worker(void *owned) {
    struct hs_resolver_job *job = owned;
    assert(!pthread_equal(job->issuer, pthread_self()));
    int ready = job->ready;
    assert(write(ready, "B", 1) == 1);
    char c;
    assert(read(job->gate, &c, 1) == 1 && c == 'G');
    struct addrinfo hints = {.ai_socktype = SOCK_STREAM, .ai_flags = AI_NUMERICHOST};
    struct addrinfo *head = NULL;
    assert(getaddrinfo("127.0.0.1", NULL, &hints, &head) == 0 && head);
    freeaddrinfo(head);
    free(job);
    assert(write(ready, "F", 1) == 1);
    return NULL;
}

static int gate[2], ready[2];

static void *issue(void *unused) {
    (void)unused;
    struct hs_resolver_job *job = malloc(sizeof *job);
    assert(job);
    *job = (struct hs_resolver_job){pthread_self(), gate[0], ready[1]};
    refuse = 1;
    assert(hs_resolver_start(job) == EAGAIN);
    refuse = 0;
    assert(hs_resolver_start(job) == 0);
    char c;
    assert(read(ready[0], &c, 1) == 1 && c == 'B');
    return NULL;
}

int main(void) {
    assert(pipe(gate) == 0 && pipe(ready) == 0);
    pthread_t issuer;
    assert(pthread_create(&issuer, NULL, issue, NULL) == 0);
    assert(pthread_join(issuer, NULL) == 0);
    assert(write(gate[1], "G", 1) == 1);
    char c;
    assert(read(ready[0], &c, 1) == 1 && c == 'F');
    for (int i = 0; i < 2; ++i) {
        assert(close(gate[i]) == 0);
        assert(close(ready[i]) == 0);
    }
    pthread_exit(NULL);
}
