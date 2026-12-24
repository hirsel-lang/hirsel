// Reports events as the recorded program: its process, main thread, Unit and task. The first is
// answered. The other five go in one write, then a line that is too long and two short ones, and
// the sender leaves without reading the answers. Those last three are refused.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

static void ask(int fd, const char *line, char *reply, int size) {
    int used = 0;
    if (write(fd, line, strlen(line)) != (ssize_t)strlen(line))
        exit(3);
    while (used < size - 1 && (!used || reply[used - 1] != '\n')) {
        ssize_t n = read(fd, reply + used, size - 1 - used);
        if (n <= 0)
            exit(4);
        used += n;
    }
    reply[used] = 0;
    if (!strstr(reply, "\"ok\":true"))
        exit(5);
}

int main(void) {
    const char *path = getenv("HIRSEL_PROFILE_EVENTS");
    struct sockaddr_un to = {.sun_family = AF_UNIX};
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (!path || strlen(path) >= sizeof to.sun_path || fd < 0)
        return 1;
    strcpy(to.sun_path, path);
    if (connect(fd, (struct sockaddr *)&to, sizeof to))
        return 2;
    char reply[2048], lines[4096], session[65];
    unsigned long source;
    int pid, used = 0;
    ask(fd, "{\"op\":\"hello\",\"version\":1}\n", reply, sizeof reply);
    const char *s = strstr(reply, "\"session\":"), *n = strstr(reply, "\"source\":");
    const char *p = strstr(reply, "\"pid\":");
    if (!s || !n || !p || sscanf(s, "\"session\":\"%64[0-9a-f]\"", session) != 1 ||
        sscanf(n, "\"source\":%lu", &source) != 1 || sscanf(p, "\"pid\":%d", &pid) != 1)
        return 6;
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    long now = t.tv_sec * 1000000000 + t.tv_nsec;
    for (int i = 1; i <= 6; i++) {
        used += snprintf(lines + used, sizeof lines - used,
                         "{\"op\":\"begin\",\"session\":\"%s\",\"pid\":%d,\"source\":%lu,\"window\":1,"
                         "\"sequence\":%d,\"kind\":\"work\",\"start_ns\":%ld,\"tid\":%d,"
                         "\"thread_start_ns\":%ld,\"unit_id\":1,\"runtime_id\":1}\n",
                         session, pid, source, i, now, pid, now);
        if (i == 1) {
            ask(fd, lines, reply, sizeof reply);
            used = 0;
        }
    }
    char bad[3005];
    memset(bad, 'x', sizeof bad);
    memcpy(bad + sizeof bad - 5, "\n{}\n\n", 5);
    bad[sizeof bad - 1] = '\n';
    if (write(fd, lines, used) != used || write(fd, bad, sizeof bad) != sizeof bad)
        return 7;
    return 0;
}
