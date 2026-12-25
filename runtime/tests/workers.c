#define _GNU_SOURCE
#include "hirsel_rt.h"
#include <assert.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef uint64_t word;
typedef uint8_t byte;
typedef struct {
    word steps[32], count, now, prior, final, message;
    byte random[16];
} Observation;
typedef struct {
    word clock, random;
    Observation observations[4];
    byte digest[32];
} Run;
static Run run, saved;
static int reverse, diverge, accepted;
static pthread_barrier_t barrier;

static byte work(void *slot, word id, HirselCoreContext *ctx, void *raw) {
    Run *r = raw;
    Observation *seen = &r->observations[id-1];
    int wait = pthread_barrier_wait(&barrier);
    assert(!wait || wait == PTHREAD_BARRIER_SERIAL_THREAD);
    usleep(1000 * (reverse ? 5-id : id));
    HirselCoreHostOutcome now = hirsel_core_host_clock(ctx,11,r->clock,NULL,0,0);
    if (now.error.tag || now.status) return 1;
    seen->now = now.value;
    HirselCoreBuffer random = {seen->random,0,16};
    HirselCoreHostOutcome filled = hirsel_core_host_io(ctx,18,r->random,&random,0,0);
    if (filled.status || filled.error.tag || random.len != 16) return 1;
    byte frame[] = {11,0,0,0,1,0,8,0,0,0,0,0,0,0,0};
    frame[7] = id;
    HirselCoreHostOutcome a;
#define EVENT(kind,obj,arg,old) do { \
    a = hirsel_core_worker_event(slot,kind,obj,arg,old,kind == HIRSEL_HANDOVER ? frame : NULL,kind == HIRSEL_HANDOVER ? sizeof frame : 0); \
    if (a.status || a.error.tag) return 1; \
    seen->steps[seen->count++] = a.written; \
} while(0)
    EVENT(HIRSEL_TIMER,id,seen->now + 100000,0);
    EVENT(HIRSEL_CELL_WRITE,7,id,0);
    EVENT(HIRSEL_CELL_READ,7,0,0);
    word old = a.value;
    EVENT(HIRSEL_CAS,7,id + 40,old);
    seen->prior = a.value;
    EVENT(HIRSEL_HANDOVER,5,0,0);
    EVENT(HIRSEL_SEND,id,100 + id + (diverge && id == 2),0);
    EVENT(HIRSEL_RECEIVE,id == 1 ? 4 : id-1,0,0);
    seen->message = a.value;
    for (word i = 0; i < 8; ++i) {
        EVENT(HIRSEL_CELL_READ,9,0,0);
        old = a.value;
        EVENT(HIRSEL_CAS,9,old + id,old);
    }
    EVENT(HIRSEL_SEND,20,1,0);
    if (id == 1) {
        for (int i = 0; i < 4; ++i) EVENT(HIRSEL_RECEIVE,20,0,0);
        EVENT(HIRSEL_CELL_READ,9,0,0);
        seen->final = a.value;
    }
    return 0;
}

static byte root(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)out;
    const word *grants = cfg->grants;
    run.clock = grants[1];
    run.random = grants[2];
    word before = **(word **)ctx;
    accepted = hirsel_core_workers(ctx,grants[0],4,8192,work,&run);
    assert(before == **(word **)ctx);
    if (accepted) assert(hirsel_core_trace_digest(ctx,run.digest));
    return 0;
}

static void change_edge(int relink) {
    int fd = open("workers.htb",O_RDWR);
    byte block[240];
    assert(fd >= 0 && pread(fd,block,16,23) == 16);
    off_t pos = 0;
    int changed = 0;
    word link[2] = {0,0};
    for (;;) {
        uint32_t n;
        assert(pread(fd,block+16,20,pos) == 20);
        memcpy(&n,block+32,4);
        assert(n + 44 <= sizeof block && pread(fd,block+36,n,pos+20) == n);
        if (n > 90 && block[36] == 24) {
            assert(block[37] == 0 && block[38] <= 4 && block[41] < 128);
            if (changed) memcpy(block+42+81,link,8);
            else if (block[42] == HIRSEL_RECEIVE) {
                block[42+49] ^= 1;
                changed = 1;
            }
        }
        if (pos) {
            link[1] = hirsel_core_xxh3_short(block,n+36);
            if (changed) {
                memcpy(block+36+n,&link[1],8);
                assert(pwrite(fd,block+36,n+8,pos+20) == n+8);
            }
            link[0] = hirsel_core_xxh3_short((byte *)link,16);
        }
        if (block[16] == 2 || (changed && !relink)) break;
        pos += 28+n;
    }
    assert(changed && !close(fd));
}

int main(void) {
    HirselCoreEntryRequirement grants[] = {{9,0},{2,0},{3,0}};
    HirselCoreOsConfig config = {.root_limit=1048576, .parameters=grants, .parameters_len=3,
        .grant_mask=(1<<9)|(1<<2)|(1<<3), .workers=4};
    byte revision[32] = {5}, build[32] = {6};
    assert(!pthread_barrier_init(&barrier,NULL,4));
    assert(!setenv("HIRSEL_RECORD","workers.htb",1));
    assert(!hirsel_core_os_run_recording(&config,NULL,NULL,root,"workers",revision,build));
    assert(accepted && run.observations[0].final > 0);
    for (int i=0;i<4;i++) {
        assert(run.observations[i].message == (word)(i ? 100+i : 104));
        assert(run.observations[i].count == (word)(i ? 24 : 29));
    }
    saved = run;
    memset(&run,0,sizeof run);
    reverse = 1;
#define REPLAY() hirsel_core_os_replay(&config,NULL,NULL,root,"workers.htb",1,"workers",revision,build,NULL,NULL)
    assert(!REPLAY() && accepted && !memcmp(&run,&saved,sizeof run));
    assert(!hirsel_core_test_replay_provider_calls());
    printf("4 workers, final %lu, trace ",run.observations[0].final);
    for (size_t i=0;i<32;i++) printf("%02x",run.digest[i]);
    int fd = open("workers.trace",O_WRONLY|O_CREAT|O_EXCL,0600);
    assert(fd >= 0 && write(fd,run.digest,32) == 32 && write(fd,&run.observations[0].final,8) == 8 && !close(fd));
    config.workers = 3;
    assert(REPLAY() == 2);
    config.workers = 4;
    diverge = 1;
    memset(&run,0,sizeof run);
    assert(REPLAY() == 1 && !accepted);
    diverge = 0;
    change_edge(0);
    memset(&run,0,sizeof run);
    assert(REPLAY() == 2 && !accepted && !run.clock);
    change_edge(0);
    change_edge(1);
    assert(REPLAY() == 1 && !accepted && run.clock);
    change_edge(1);
    assert(!pthread_barrier_destroy(&barrier));
    puts(", reversed arrival replay matched, divergence, resealed and fully relinked false receive rejected");
}
