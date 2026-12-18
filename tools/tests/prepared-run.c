// Fixed compiler outputs embedded by prepared_run_laws.py. No input channel.
#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef struct { const void *data; Word len, cap; } List;
typedef struct { Word tag, fd, dev, ino; } Held;
typedef struct { Word tag, proc, detail; } Child;
extern void prepared_seal_run(const List **, Held *);
extern void prepared_issue_run(const Word *, Child *);
extern void probe_wait(const Word *, Word *);
extern void probe_drop(Word);
#define FIXTURE(name) extern const unsigned char _binary_##name##_start[], _binary_##name##_end[]
FIXTURE(member);
FIXTURE(holding);
FIXTURE(passing);
FIXTURE(failing);
#define SEAL(name) seal(_binary_##name##_start, _binary_##name##_end)

static Held seal(const unsigned char *start, const unsigned char *end) {
    List bytes = {start, end - start, 0};
    const List *slot = &bytes;
    Held out = {0};
    prepared_seal_run(&slot, &out);
    assert(out.tag == 0 && out.fd >= 3);
    assert(fcntl(out.fd, F_GETFD) == FD_CLOEXEC);
    assert(pwrite(out.fd, "!", 1, 0) < 0 && errno == EPERM);
    assert(ftruncate(out.fd, 0) < 0 && errno == EPERM);
    return out;
}

static Child issue(Held h, int dir) {
    List name = {"app", 4, 0};
    const List *item = &name;
    List argv = {&item, 1, 0};
    Word request[] = {h.fd, h.dev, h.ino, dir, (Word)&argv};
    Child child = {0};
    prepared_issue_run(request, &child);
    return child;
}

static int execute(Held h, int dir, int expected) {
    Child child = issue(h, dir);
    if (child.tag) fprintf(stderr, "launch error %lu (%lu)\n", child.proc, child.detail);
    assert(child.tag == 0);
    assert(fcntl(h.fd, F_GETFD) < 0 && errno == EBADF);
    Child replay = issue(h, dir);
    assert(replay.tag == 1 && replay.proc == 0);
    Word wait[] = {child.proc, 0, 0, 0}, result[3] = {0};
    probe_wait(wait, result);
    assert(result[0] == 0 && result[1] == 0 && result[2] == (Word)expected);
    probe_drop(child.proc);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    return result[2];
}

static void cancel(int dir) {
    // The launcher has an open descriptor without CLOEXEC. The child must lose it.
    int spare = fcntl(dir, F_DUPFD, 55);
    assert(spare >= 55);
    Child child = issue(SEAL(holding), dir);
    assert(child.tag == 0);
    int pid = (int)child.proc, pidfd = child.proc >> 32;
    assert(waitpid(pid, NULL, WNOHANG) == 0);
    char path[80];
    snprintf(path, sizeof(path), "/proc/%d/fd/%d", pid, spare);
    struct stat st;
    assert(lstat(path, &st) == -1 && errno == ENOENT);
    assert(fcntl(pidfd, F_GETFD) >= 0);
    probe_drop(child.proc);
    assert(fcntl(pidfd, F_GETFD) < 0 && errno == EBADF);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    close(spare);
}

int main(void) {
    int dir = open(".", O_DIRECTORY | O_CLOEXEC);
    assert(dir >= 3);
    Held stale = SEAL(member);
    Held changed = SEAL(failing);
    assert(dup3(changed.fd, stale.fd, O_CLOEXEC) == (int)stale.fd);
    Child refused = issue(stale, dir);
    assert(refused.tag == 1 && refused.proc == 0);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    close(changed.fd);
    cancel(dir);
    int status = execute(SEAL(member), dir, 41);
    int pass = execute(SEAL(passing), dir, 0);
    int fail = execute(SEAL(failing), dir, 1);
    printf("%d %d %d\n", status, pass, fail);
    close(dir);
}
