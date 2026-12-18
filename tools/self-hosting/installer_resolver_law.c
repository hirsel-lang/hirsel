// Link the private installer object with resolver_worker.c and resolver.c.
// Wrap getaddrinfo and freeaddrinfo so the test never contacts a name server.
#define _POSIX_C_SOURCE 200809L
#undef NDEBUG
#include <assert.h>
#include <netdb.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

struct hs_resolver_job {
    pthread_t issuer;
    const char *name;
    int rows;
};

extern int hs_resolver_start(struct hs_resolver_job *);
extern int hirsel_kernel_resolve_installer(const char *, size_t, struct hs_resolver_job *);
extern int __real_getaddrinfo(const char *, const char *, const struct addrinfo *, struct addrinfo **);
extern void __real_freeaddrinfo(struct addrinfo *);

static int gate[2], notice[2];
static struct addrinfo *owner;
static int released;

int __wrap_getaddrinfo(const char *name, const char *service, const struct addrinfo *hints, struct addrinfo **out) {
    assert(!owner && !released && !strcmp(name, "ReLeAsE.invalid."));
    assert(!service && !*out && hints->ai_family == AF_UNSPEC && hints->ai_socktype == SOCK_STREAM);
    assert(write(notice[1], "B", 1) == 1);
    char c;
    assert(read(gate[0], &c, 1) == 1 && c == 'G');
    int rc = __real_getaddrinfo("127.0.0.1", service, hints, out);
    assert(!rc && *out);
    owner = *out;
    return rc;
}

void __wrap_freeaddrinfo(struct addrinfo *head) {
    assert(!released && head == owner);
    __real_freeaddrinfo(head);
    released = 1;
}

int hirsel_resolver_row_installer(struct hs_resolver_job *job, int family, const void *row, size_t count) {
    assert(!released && !job->rows && family == AF_INET);
    assert(row == owner->ai_addr && count == sizeof(struct sockaddr_in));
    ++job->rows;
    return 0;
}

void *hs_resolver_worker(void *arg) {
    struct hs_resolver_job *job = arg;
    assert(!pthread_equal(job->issuer, pthread_self()));
    assert(!hirsel_kernel_resolve_installer(job->name, strlen(job->name), job));
    assert(released == 1 && job->rows == 1);
    free(job);
    assert(write(notice[1], "F", 1) == 1);
    return NULL;
}

static void *issue(void *unused) {
    (void)unused;
    struct hs_resolver_job *job = malloc(sizeof *job);
    assert(job);
    *job = (struct hs_resolver_job){pthread_self(), "ReLeAsE.invalid.", 0};
    assert(!hs_resolver_start(job));
    char c;
    assert(read(notice[0], &c, 1) == 1 && c == 'B');
    return NULL;
}

int main(void) {
    assert(!pipe(gate) && !pipe(notice));
    pthread_t issuer;
    assert(!pthread_create(&issuer, NULL, issue, NULL));
    assert(!pthread_join(issuer, NULL));
    assert(write(gate[1], "G", 1) == 1);
    char c;
    assert(read(notice[0], &c, 1) == 1 && c == 'F');
    pthread_exit(NULL);
}
