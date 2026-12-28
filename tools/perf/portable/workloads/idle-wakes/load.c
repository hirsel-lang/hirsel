#include "../../netload/net.h"
#include <endian.h>

enum { MOST = 100000 };
static int fd[MOST];
static u64 sent[MOST], times[2 * MOST];

typedef struct {
    u64 rss, stack;
} Memory;

static Memory memory(pid_t pid) {
    char path[64], line[512];
    snprintf(path, sizeof path, "/proc/%d/smaps", pid);
    FILE *f = fopen(path, "r");
    CHECK(f);
    Memory m = {0};
    u64 rss = 0;
    while (fgets(line, sizeof line, f)) {
        if (!strncmp(line, "Rss:", 4)) {
            rss = strtoul(line + 4, NULL, 10);
            m.rss += rss * 1024;
        }
        if (!strncmp(line, "VmFlags:", 8) && strstr(line, " gd ")) m.stack += rss * 1024;
    }
    CHECK(feof(f) && m.rss);
    fclose(f);
    return m;
}

static int connect_from(int port, int id, unsigned subnet) {
    struct sockaddr_in to = loopback(port), from = loopback(32768 + id / 16);
    from.sin_addr.s_addr = htonl(0x7f000000u | (subnet << 4) | (id % 16));
    int s = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    CHECK(s >= 0 && !bind(s, (void *)&from, sizeof from));
    CHECK(!connect(s, (void *)&to, sizeof to));
    nodelay(s);
    return s;
}

static u64 expected(u64 id, int pass) {
    u64 x = 1 + id % 251;
    return 257 * id + 17 * (x % 8) + pass * x;
}

static int compare(const void *a, const void *b) {
    u64 x = *(const u64 *)a, y = *(const u64 *)b;
    return (x > y) - (x < y);
}

static u64 exchange(int ep, int n) {
    int batch = n / 100, used = 0;
    u64 sum = 0;
    for (int round = 0; round < 200; ++round) {
        int base = (round % 100) * batch;
        for (int i = base; i < base + batch; ++i) {
            unsigned char x = 1 + i % 251;
            sent[i] = clock_ns(CLOCK_MONOTONIC);
            send_all(fd[i], &x, 1);
        }
        for (int left = batch; left;) {
            struct epoll_event events[128];
            int count = epoll_wait(ep, events, 128, 5000);
            CHECK(count > 0 && count <= left);
            for (int k = 0; k < count; ++k) {
                int i = events[k].data.u32;
                CHECK(i >= base && i < base + batch && sent[i]);
                u64 answer;
                CHECK(recv(fd[i], &answer, 8, MSG_WAITALL) == 8);
                times[used++] = clock_ns(CLOCK_MONOTONIC) - sent[i];
                sent[i] = 0;
                CHECK(le64toh(answer) == expected(i, 1 + round / 100));
                sum += le64toh(answer);
            }
            left -= count;
        }
    }
    return sum;
}

static FILE *launch(char **argv, int cpu, pid_t *pid, int *counter) {
    int out[2], go[2];
    CHECK(!pipe2(out, O_CLOEXEC) && !pipe2(go, O_CLOEXEC));
    *pid = fork();
    CHECK(*pid >= 0);
    if (!*pid) {
        CHECK(!prctl(PR_SET_PDEATHSIG, SIGKILL) && getppid() != 1);
        cpu_set_t pin;
        CPU_ZERO(&pin);
        CPU_SET(cpu, &pin);
        CHECK(!sched_setaffinity(0, sizeof pin, &pin));
        CHECK(dup2(out[1], STDOUT_FILENO) == STDOUT_FILENO);
        close(go[1]);
        char token;
        CHECK(read(go[0], &token, 1) == 1);
        execl(argv[1], argv[1], argv[2], argv[3], argv[4], NULL);
        _exit(127);
    }
    close(go[0]);
    close(out[1]);
    struct perf_event_attr a = {.type = PERF_TYPE_HARDWARE, .size = sizeof a,
                                .config = PERF_COUNT_HW_INSTRUCTIONS, .disabled = 1,
                                .inherit = 1, .exclude_kernel = 1, .exclude_hv = 1,
                                .read_format = PERF_FORMAT_TOTAL_TIME_ENABLED |
                                               PERF_FORMAT_TOTAL_TIME_RUNNING};
    *counter = syscall(SYS_perf_event_open, &a, *pid, -1, -1, PERF_FLAG_FD_CLOEXEC);
    CHECK(*counter >= 0 && write(go[1], "!", 1) == 1);
    close(go[1]);
    FILE *f = fdopen(out[0], "r");
    CHECK(f);
    return f;
}

int main(int argc, char **argv) {
    CHECK(argc == 6);
    int tcp = !strcmp(argv[2], "tcp"), n = atoi(argv[4]), cpu = atoi(argv[5]);
    CHECK((tcp || !strcmp(argv[2], "tasks")) && (n == 1000 || n == 10000 || n == MOST));
    CHECK(cpu >= 0 && cpu < CPU_SETSIZE);
    alarm(90);
    many_files();
    int counter;
    pid_t pid;
    FILE *f = launch(argv, cpu, &pid, &counter);
    cpu_set_t client;
    CHECK(!sched_getaffinity(0, sizeof client, &client));
    CPU_CLR(cpu, &client);
    CHECK(!sched_setaffinity(0, sizeof client, &client));
    int port;
    CHECK(fscanf(f, "%d", &port) == 1 && port > 0);
    int control = dial(SOCK_STREAM, port), ep = epoll_create1(EPOLL_CLOEXEC);
    CHECK(ep >= 0);
    char ready[16];
    CHECK(fscanf(f, "%15s", ready) == 1 && !strcmp(ready, "base"));
    Memory base = memory(pid);
    send_all(control, "!", 1);
    unsigned subnet = 1 + ((unsigned)pid * 65537u + port) % 1048574;
    for (int i = 0; tcp && i < n; ++i) {
        fd[i] = connect_from(port, i, subnet);
        struct epoll_event event = {.events = EPOLLIN, .data.u32 = i};
        CHECK(!epoll_ctl(ep, EPOLL_CTL_ADD, fd[i], &event));
        if ((i + 1) % 256 == 0) CHECK(fscanf(f, "%15s", ready) == 1 && !strcmp(ready, "+"));
    }
    CHECK(fscanf(f, "%15s", ready) == 1 && !strcmp(ready, "idle"));
    Memory idle = memory(pid);
    CHECK(idle.rss > base.rss && idle.stack >= base.stack);
    u64 wall, p99, sum, counts[3];
    double before, after;
    CHECK(getloadavg(&before, 1) == 1);
    CHECK(!ioctl(counter, PERF_EVENT_IOC_ENABLE, 0));
    send_all(control, "!", 1);
    if (tcp) {
        u64 start = clock_ns(CLOCK_MONOTONIC);
        sum = exchange(ep, n);
        wall = clock_ns(CLOCK_MONOTONIC) - start;
    } else {
        CHECK(fscanf(f, "%lu", &wall) == 1);
    }
    CHECK(!ioctl(counter, PERF_EVENT_IOC_DISABLE, 0));
    CHECK(getloadavg(&after, 1) == 1);
    CHECK(read(counter, counts, sizeof counts) == sizeof counts && counts[0] && counts[1] == counts[2]);
    close(counter);
    send_all(control, "!", 1);
    close(ep);
    if (tcp) {
        for (int i = 0; i < n; ++i) close(fd[i]);
        qsort(times, 2 * n, sizeof *times, compare);
        p99 = times[2 * n * 99 / 100 - 1];
    } else {
        CHECK(fscanf(f, "%lu %lu", &p99, &sum) == 2);
    }
    close(control);
    fclose(f);
    int status;
    CHECK(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
    u64 want = 0;
    for (int i = 0; i < n; ++i) want += expected(i, 1) + expected(i, 2);
    CHECK(sum == want);
    printf("{\"mode\":\"%s\",\"arm\":\"%s\",\"n\":%d,\"ops\":%d,\"sum\":%lu,"
           "\"base\":%lu,\"rss\":%lu,\"stack\":%lu,\"wall_ns\":%lu,\"instructions\":%lu,"
           "\"p99_ns\":%lu,\"load1\":%.2f,\"epoch\":%ld}\n", argv[2], argv[3], n, 2 * n,
           sum, base.rss, idle.rss - base.rss, idle.stack - base.stack, wall, counts[0],
           p99, before > after ? before : after, time(NULL));
    return 0;
}
