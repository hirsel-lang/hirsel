// More threads than rings per thread can cover, all in a function whose line
// table is so long that the reader must not copy it for every lookup. The
// process reports the whole run as one event on the profiler's socket.
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

static long now_ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000000 + t.tv_nsec;
}

static long now_ms(void) {
    return now_ns() / 1000000;
}

static void request(FILE *socket, char *line, char *reply, int size) {
    if (fputs(line, socket) == EOF || fflush(socket) || !fgets(reply, size, socket) ||
        !strstr(reply, "\"ok\":true"))
        abort();
}

static FILE *connect_events(void) {
    const char *path = getenv("HIRSEL_PROFILE_EVENTS");
    struct sockaddr_un to = {.sun_family = AF_UNIX};
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (!path || strlen(path) >= sizeof to.sun_path || fd < 0)
        abort();
    strcpy(to.sun_path, path);
    if (connect(fd, (struct sockaddr *)&to, sizeof to))
        abort();
    FILE *socket = fdopen(fd, "r+");
    if (!socket)
        abort();
    return socket;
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
    char line[2048], reply[2048], session[65], identity[512];
    FILE *events = connect_events();
    request(events, "{\"op\":\"hello\",\"version\":1}\n", reply, sizeof reply);
    unsigned long source;
    const char *at = strstr(reply, "\"session\":");
    const char *from = strstr(reply, "\"source\":");
    if (!at || sscanf(at, "\"session\":\"%64[0-9a-f]\"", session) != 1 || !from ||
        sscanf(from, "\"source\":%lu", &source) != 1)
        abort();
    long start = now_ns();
    snprintf(identity, sizeof identity,
             "\"session\":\"%s\",\"pid\":%d,\"source\":%lu,\"window\":1,"
             "\"sequence\":1",
             session, getpid(), source);
    snprintf(line, sizeof line,
             "{\"op\":\"begin\",%s,\"kind\":\"work\",\"start_ns\":%ld,\"tid\":%ld,"
             "\"thread_start_ns\":%ld}\n",
             identity, start, syscall(SYS_gettid), start);
    request(events, line, reply, sizeof reply);
    end = now_ms() + 1500;
    for (long i = 0; i < 200; i++)
        if (pthread_create(&t[i], 0, work, (void *)i))
            abort();
    for (int i = 0; i < 200; i++)
        pthread_join(t[i], 0);
    snprintf(line, sizeof line, "{\"op\":\"end\",%s,\"end_ns\":%ld}\n", identity, now_ns());
    request(events, line, reply, sizeof reply);
    return 0;
}
