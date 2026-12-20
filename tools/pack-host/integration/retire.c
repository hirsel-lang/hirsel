#define _GNU_SOURCE
#include "native.h"
#include <assert.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

static int mapped(void **out) {
    FILE *f = fopen("/proc/self/maps", "r");
    assert(f);
    int count = 0;
    char line[1024];
    while (fgets(line, sizeof line, f)) {
        if (!strstr(line, "memfd:hmod")) continue;
        assert(strstr(line, "r-xs"));
        if (out) *out = (void *)strtoull(line, NULL, 16);
        count++;
    }
    fclose(f);
    return count;
}

static int descriptors(int *out) {
    DIR *dir = opendir("/proc/self/fd");
    assert(dir);
    int count = 0;
    struct dirent *entry;
    while ((entry = readdir(dir))) {
        char target[256] = {0};
        if (readlinkat(dirfd(dir), entry->d_name, target, sizeof target - 1) < 0 ||
            !strstr(target, "memfd:hmod")) continue;
        int fd = atoi(entry->d_name);
        assert((fcntl(fd, F_GET_SEALS) & 15) == 15);
        if (out) *out = fd;
        count++;
    }
    closedir(dir);
    return count;
}

static uint64_t issue(uint8_t answer, uint8_t kind) {
    uint8_t code[] = {0xb8, answer, 0, 0, 0, 0xc3}, binding[64] = {4};
    uint64_t id;
    assert(!hpr_offer_leaf(code, sizeof code, 0, binding, sizeof binding, 1, 2, 0, kind, &id, 1));
    return id;
}

static uint64_t owner;
static pthread_barrier_t held, resume;

static void *reader(void *unused) {
    (void)unused;
    uint64_t pin[2], answer;
    assert(!hpr_checkout(owner, pin, 2) && pin[1] == 1);
    assert(!hpr_invoke(owner, pin[0], &answer, 1) && answer == 41);
    pthread_barrier_wait(&held);
    pthread_barrier_wait(&resume);
    assert(!hpr_invoke(owner, pin[0], &answer, 1) && answer == 41);
    assert(!hpr_unpin(owner, pin[0]));
    return NULL;
}

static uint64_t resize_inside_unit(void) {
    uint64_t room;
    assert(hpr_widen_unit_root(1, 7 << 20, &room, 1) == 0);
    assert(hpr_widen_unit_root((4 << 20) + 1, 8 << 20, &room, 1) == 2 && room == (4 << 20));
    assert(hpr_widen_unit_root(1024, 8 << 20, &room, 1) == 1 && !room);
    assert(hpr_give_back_unit_root(1024, &room, 1) == 1 && !room);
    assert(hpr_give_back_unit_root(8 << 20, &room, 1) == 2);
    return 42;
}

static void check_unit_root(void) {
    uint8_t jump[12] = {0x48, 0xb8}, binding[64] = {4};
    uintptr_t entry = (uintptr_t)resize_inside_unit;
    memcpy(jump + 2, &entry, 8);
    jump[10] = 0xff;
    jump[11] = 0xe0;
    uint64_t id, pin[2], answer;
    int error;
    assert(!hpr_offer_leaf(jump, sizeof jump, 0, binding, sizeof binding, 1, 2, 0, 0, &id, 1));
    void *slot = hpr_open(id, 0, 1, 2, 0, 1024, &error, 1);
    assert(slot && !hpr_publish(slot, 0, hpr_registration(slot), 0));
    assert(!hpr_admit_entry(slot) && !hpr_checkout(id, pin, 2));
    assert(!hpr_invoke(id, pin[0], &answer, 1) && answer == 42);
    hpr_retire(slot);
    assert(!mapped(NULL) && !descriptors(NULL));
    puts("funded Unit widened and gave back 1024 bytes, wrong ceiling and excess refused");
}

int main(void) {
    assert(!mapped(NULL) && !descriptors(NULL));
    owner = issue(41, 0);
    int error, fd;
    void *base;
    assert(mapped(&base) == 1 && descriptors(&fd) == 1);
    assert(mprotect(base, 1, PROT_READ | PROT_WRITE) == -1 && errno == EACCES);
    void *slot = hpr_open(owner, 0, 1, 2, 0, 1024, &error, 1);
    assert(slot && !hpr_publish(slot, 0, hpr_registration(slot), 0));
    assert(!hpr_admit_entry(slot));
    enum { N = 8 };
    pthread_t threads[N];
    assert(!pthread_barrier_init(&held, NULL, N+1) && !pthread_barrier_init(&resume, NULL, N+1));
    for (int i = 0; i < N; i++) assert(!pthread_create(&threads[i], NULL, reader, NULL));
    pthread_barrier_wait(&held);
    assert(!hpr_stage(slot, issue(42, 2), 1, 0));
    assert(!hpr_publish(slot, 1, hpr_registration(slot), 0));
    uint64_t pin[2], answer, info[4];
    assert(!hpr_checkout(owner, pin, 2) && pin[1] == 2);
    assert(!hpr_invoke(owner, pin[0], &answer, 1) && answer == 42);
    assert(!hpr_collect(slot, info, 4) && info[1] == 6);
    pthread_barrier_wait(&resume);
    for (int i = 0; i < N; i++) assert(!pthread_join(threads[i], NULL));
    assert(!hpr_collect(slot, info, 4) && info[1] == 0);
    assert(mapped(NULL) == 2 && descriptors(NULL) == 2);
    assert(!hpr_request_stop(slot, 0));
    hpr_retire(slot);
    assert(hpr_invoke(owner, pin[0], &answer, 1) == EACCES);
    unsigned char resident;
    assert(mincore(base, 1, &resident) == -1 && errno == ENOMEM);
    assert(fcntl(fd, F_GETFD) == -1 && errno == EBADF);
    assert(!mapped(NULL) && !descriptors(NULL));
    uint64_t prep = issue(23, 1);
    slot = hpr_open(prep, 1, 1, 2, 0, 0, &error, 1);
    assert(slot && !hpr_admit_entry(slot));
    do {
        assert(!hpr_collect(slot, info, 4));
        if (!info[2]) sched_yield();
    } while (!info[2]);
    assert(info[3] == 23);
    hpr_retire(slot);
    assert(!mapped(NULL) && !descriptors(NULL));
    assert(!hpr_widen_unit_root(1, 8 << 20, &answer, 1));
    assert(!hpr_give_back_unit_root(1, &answer, 1));
    check_unit_root();
    puts("8 pinned readers, 41 -> 42, sealed RX, stop revoked checkout, 0 hmod maps and fds");
}
