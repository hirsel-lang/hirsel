#include "pack_runtime.h"
#include <assert.h>
#include <dirent.h>
#include <signal.h>
#include <stdio.h>
#include <sys/mman.h>
#include <sys/wait.h>

extern void *hpo_seal(const uint8_t *, uint64_t);
extern int32_t hpo_image(void *, uint8_t *, uint64_t);
extern void hpo_close(void *);

#define TEXT(s) (const uint8_t *)(s), strlen(s)
#define WIRE(s) (const uint8_t *)(s), sizeof(s)

static unsigned descriptors(void) {
    DIR *dir = opendir("/proc/self/fd");
    assert(dir);
    unsigned count = 0;
    while (readdir(dir)) ++count;
    closedir(dir);
    return count;
}

static void *run(int image, int dir, int group, int *map, bool hold) {
    int error;
    const uint8_t args[] = "worker\0held";
    void *child = hpr_spawn(image, NULL, 0, dir, group, map, 4,
                            hold ? args : (const uint8_t *)"worker\0exit", sizeof(args),
                            WIRE("PACK=yes"), 64 << 20, 32, &error, 1);
    if (error) fprintf(stderr, "spawn: %s\n", strerror(error));
    assert(child && !error && hpr_pid(child) > 0);
    return child;
}

static void check_exit(void *p, int status, int signal) {
    uint64_t usage[5];
    assert(hpr_observe(p, -1, 2000) == 1);
    assert(hpr_observe(p, -1, 0) == 1);
    assert(hpr_reap(p, usage, 5) == 1);
    assert(usage[0] == (unsigned)status && usage[1] == (unsigned)signal);
    assert(hpr_reap(p, usage, 5) == -ECHILD && hpr_signal(p, 1) == ECHILD);
    hpr_close(p);
}

static void refused(int image, int dir, int group, int *map, int expected) {
    int error;
    assert(!hpr_spawn(image, NULL, 0, dir, group, map, 4, WIRE("worker"), NULL, 0,
                      0, 0, &error, 1) && error == expected);
}

static void acknowledge(int reader) {
    char text[2];
    struct pollfd fd = {reader, POLLIN, 0};
    assert(poll(&fd, 1, 2000) == 1);
    assert(read(reader, text, 2) == 2 && !memcmp(text, "ok", 2));
}

int main(int argc, char **argv) {
    assert(argc == 3);
    unsigned before = descriptors();
    int dir = open(".", O_DIRECTORY);
    int input = open(argv[1], O_RDONLY);
    struct stat s;
    assert(dir >= 0 && !fstat(input, &s));
    uint8_t *bytes = mmap(NULL, s.st_size, PROT_READ, MAP_PRIVATE, input, 0);
    assert(bytes != MAP_FAILED);
    void *sealed = hpo_seal(bytes, s.st_size);
    assert(sealed);
    int image = hpo_image(sealed, NULL, 0);
    assert(image >= 0);
    assert(!munmap(bytes, s.st_size));
    int pair[2];
    assert(!pipe(pair));
    int map[] = {pair[1], 3, 2, 2};
    assert(!fchmod(input, 0500));
    refused(input, dir, -1, map, EPERM);
    refused(image, input, -1, map, EINVAL);
    refused(image, dir, dir, map, ENODEV);
    refused(image, dir, -1, (int[]){pair[1], 3, 2, 3}, EINVAL);
    void *bad = hpo_seal(TEXT("bad"));
    assert(bad);
    refused(hpo_image(bad, NULL, 0), dir, -1, map, ENOEXEC);
    hpo_close(bad);
    void *p = run(image, dir, -1, map, false);
    check_exit(p, 17, 0);
    acknowledge(pair[0]);
    p = run(image, dir, -1, map, true);
    assert(hpr_observe(p, pair[0], 2000) == 2);
    acknowledge(pair[0]);
    uint64_t info[7];
    assert(!hpr_observe(p, -1, 0) && !hpr_reap(p, info, 5));
    assert(!hpr_signal(p, 0));
    check_exit(p, 0, SIGTERM);
    p = run(image, dir, -1, map, true);
    int pid = hpr_pid(p);
    acknowledge(pair[0]);
    hpr_close(p);
    assert(waitpid(pid, NULL, WNOHANG) == -1 && errno == ECHILD);
    int parent = open(argv[2], O_DIRECTORY | O_CLOEXEC);
    assert(parent >= 0 && !hpr_inspect(parent, info, 7));
    int error;
    assert(!hpr_group(parent, TEXT(".."), 1, &error, 1) && error == EINVAL);
    char name[64];
    snprintf(name, sizeof(name), "hirsel-pack-test-%d", getpid());
    void *root = hpr_group(parent, TEXT(name), 1, &error, 1);
    assert(root && !error);
    int rootfd = hpr_descriptor(root);
    assert(!hpr_enable(rootfd, 3));
    assert(!hpr_inspect(rootfd, info, 7) && (info[3] & 3) == 3);
    void *group = hpr_group(rootfd, TEXT("worker"), 1, &error, 1);
    assert(group && !error);
    int fd = hpr_descriptor(group);
    assert(!hpr_limit(fd, 1, 128 << 20) && !hpr_limit(fd, 2, 8));
    assert(!hpr_inspect(fd, info, 7) && info[1] && !info[4] && info[5] && !info[6]);
    assert(hpr_remove(parent, TEXT(name), fd) == ESTALE);
    p = run(image, dir, fd, map, true);
    acknowledge(pair[0]);
    assert(!hpr_inspect(fd, info, 7) && info[4] && !info[6]);
    assert(hpr_empty(fd, 0) == ETIMEDOUT);
    assert(!hpr_kill_group(fd));
    check_exit(p, 0, SIGKILL);
    assert(!hpr_empty(fd, 2000));
    assert(!hpr_remove(rootfd, TEXT("worker"), fd));
    hpr_release(group);
    assert(!hpr_remove(parent, TEXT(name), rootfd));
    hpr_release(root);
    close(parent);
    close(dir);
    close(input);
    close(pair[0]);
    close(pair[1]);
    hpo_close(sealed);
    assert(descriptors() == before);
    puts("sealed spawn, pidfd, interrupts, usage, delegated cgroup and cleanup passed");
}
