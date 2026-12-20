#define _GNU_SOURCE
#include "hirsel_rt.h"
#include <assert.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <unistd.h>

typedef uint64_t word;
typedef uint8_t byte;
typedef struct { word size, align, logical, clean; } Layout;
typedef struct { byte (*bridge)(void *, word *, word *); word adapter; Layout x, r; word crossing[10]; } Spawn;
typedef struct { word task, requested, available; byte status; } Unit;
typedef struct { byte kind; word causes; byte status; } Join;
typedef struct { word publisher, reader, available; } Posted;
typedef struct { word first, second; } Pair;
extern Unit hirsel_core_spawn_unit(void *, word, word, void *, const Spawn *, word);
extern Pair hirsel_core_try_join(void *, word, void *);
extern Join hirsel_core_join(void *, word, void *, word);
extern Pair hirsel_core_shared_new(void *, const word *, const word *, word);
extern void hirsel_core_shared_release(void *, word);
extern Posted hirsel_core_posted_new(void *, word);
extern Pair hirsel_core_posted_read(word);
extern word hirsel_core_posted_publish(void *, word, word);
extern void hirsel_core_posted_publisher_drop(void *, word);
extern void hirsel_core_posted_reader_drop(void *, word);

static struct { word clock[4], random[4], versions[4], last; byte digest[32]; } run, expected;
static pthread_barrier_t start;
static pthread_mutex_t gate = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t ready = PTHREAD_COND_INITIALIZER;
static byte arrival[4], recorded[4];
static int arrivals;
static pthread_t threads[4];
static word clock_key, random_key;
static Posted cell;
static int reverse, diverge, accepted, entered;

static word shared(void *ctx, word value) {
    word cross[5] = {8};
    Pair node = hirsel_core_shared_new(ctx,&value,cross,48);
    assert(node.first);
    return node.first;
}

static byte body(void *ctx, word *dst, word *src) {
    word i = *src;
    threads[i] = pthread_self();
    int rc = pthread_barrier_wait(&start);
    assert(!rc || rc == PTHREAD_BARRIER_SERIAL_THREAD);
    byte jitter;
    assert(getrandom(&jitter,1,0) == 1);
    usleep(100 + jitter * 15);
    assert(!pthread_mutex_lock(&gate));
    while (reverse && recorded[3-arrivals] != i) assert(!pthread_cond_wait(&ready,&gate));
    arrival[arrivals++] = i;
    assert(!pthread_cond_broadcast(&ready) && !pthread_mutex_unlock(&gate));
    hirsel_outcome now = hirsel_core_host_clock(ctx,11,clock_key,0,0,100+i);
    run.clock[i] = now.value;
    hirsel_buffer buf = {(byte *)&run.random[i],0,8};
    hirsel_outcome draw = hirsel_core_host_io(ctx,18,random_key,&buf,0,200+i);
    if (now.status || now.error || draw.status || draw.error || buf.len != 8) return 1;
    word value = run.random[i] ^ now.value ^ (diverge == 1 && i == 2);
    *dst = hirsel_core_posted_publish(ctx,cell.publisher,shared(ctx,value));
    return 0;
}

static byte queued(void *ctx, word *dst, word *src) {
    (void)ctx;
    *dst = *src + 1;
    return 0;
}

static byte root(void *ctx, word *cfg, byte *out) {
    (void)out;
    entered++;
    arrivals = 0;
    word *g = (word *)cfg[3], tasks[4];
    clock_key = g[1];
    random_key = g[2];
    cell = hirsel_core_posted_new(ctx,shared(ctx,0));
    assert(cell.publisher);
    Spawn entry = {body,0,{8,8,8,0},{8,8,8,0},{8,0,0,0,0,8}};
    for (word i=0;i<4;i++) {
        Unit u = hirsel_core_spawn_unit(ctx,g[0],8192,&i,&entry,10+i);
        assert(u.task && !u.status);
        tasks[i] = u.task;
        if (i == 0) assert(hirsel_core_try_join(ctx,u.task,&run.versions[i]).first == 3);
    }
    for (word i=0;i<4;i++) {
        Join j = hirsel_core_join(ctx,tasks[i],&run.versions[i],30+i);
        if (!diverge) assert(!j.kind && !j.status);
    }
    for (int i=0;i<4;i++) for (int j=0;j<i;j++) assert(!pthread_equal(threads[i],threads[j]));
    assert(arrivals == 4);
    if (reverse) for (int i=0;i<4;i++) assert(arrival[i] == recorded[3-i]);
    entry.bridge = queued;
    word extra[12];
    for (word i=0;i<12;i++) {
        Unit u = hirsel_core_spawn_unit(ctx,g[0],8192,&i,&entry,40+i);
        assert(u.task && !u.status);
        extra[i] = u.task;
    }
    for (word i=0;i<12;i++) {
        word result = 0;
        Join j = hirsel_core_join(ctx,extra[11-i],&result,60+i);
        assert(!j.kind && !j.status && result == 12-i);
    }
    Pair last = hirsel_core_posted_read(cell.reader);
    if (last.second) {
        run.last = ((word *)last.second)[1];
        hirsel_core_shared_release(ctx,last.second);
    }
    hirsel_core_posted_publisher_drop(ctx,cell.publisher);
    hirsel_core_posted_reader_drop(ctx,cell.reader);
    accepted = hirsel_core_trace_digest(ctx,run.digest);
    if (accepted) {
        word mask = 0;
        for (int i=0;i<4;i++) {
            assert(run.versions[i] >= 2 && run.versions[i] <= 5 && run.clock[i]);
            mask |= 1UL << run.versions[i];
            if (run.versions[i] == 5) assert(run.last == (run.random[i] ^ run.clock[i]));
        }
        assert(mask == 60 && last.first == 5);
    }
    return 0;
}

static void relink(void) {
    int fd = open("pool.htb",O_RDWR);
    byte block[512];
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
            if (changed) memcpy(block+42+81,link,8);
            else if (block[42] == 13 && block[38] != 1) {
                block[42+57] ^= 1;
                block[42+73] ^= 1;
                changed = 1;
            }
        }
        if (pos) {
            link[1] = hirsel_core_xxh3_short(block,n+36);
            if (changed) assert(pwrite(fd,block+36,n,pos+20) == n && pwrite(fd,&link[1],8,pos+20+n) == 8);
            link[0] = hirsel_core_xxh3_short((byte *)link,16);
        }
        if (block[16] == 2) break;
        pos += 28+n;
    }
    assert(changed && !close(fd));
}

int main(int argc, char **argv) {
    byte pin[32];
    if (argc > 1) {
        assert(strlen(argv[1]) == 64);
        for (int i=0;i<32;i++) assert(sscanf(argv[1]+2*i,"%2hhx",pin+i)==1);
    }
    hirsel_requirement grants[] = {{9,0},{2,0},{3,0}};
    hirsel_os_config config = {.root_limit=1048576,.parameters=grants,.parameters_len=3,
        .grant_mask=(1<<9)|(1<<2)|(1<<3),.workers=4};
    byte revision[32] = {5}, build[32] = {6};
    assert(!pthread_barrier_init(&start,NULL,4));
    if (argc == 1) {
        assert(!setenv("HIRSEL_RECORD","pool.htb",1));
        assert(!hirsel_core_os_run_recording(&config,NULL,NULL,root,"pool",revision,build) && accepted);
        int fd = open("pool.state",O_WRONLY|O_CREAT|O_EXCL,0600);
        assert(fd >= 0 && write(fd,&run,sizeof run) == sizeof run && !close(fd));
        fd = open("pool.arrivals",O_WRONLY|O_CREAT|O_EXCL,0600);
        assert(fd >= 0 && write(fd,arrival,4) == 4 && !close(fd));
    }
    int fd = open("pool.state",O_RDONLY);
    assert(fd >= 0 && read(fd,&expected,sizeof expected) == sizeof expected && !close(fd));
    fd = open("pool.arrivals",O_RDONLY);
    assert(fd >= 0 && read(fd,recorded,4) == 4 && !close(fd));
    reverse = 1;
    memset(&run,0,sizeof run);
#define REPLAY() hirsel_core_os_replay(&config,NULL,NULL,root,"pool.htb",1,"pool",revision,build,NULL,NULL)
#define PINNED() hirsel_core_os_replay_pinned(&config,NULL,NULL,root,"pool.htb",pin,"pool",revision,build,NULL,NULL)
    assert(!(argc == 1 ? REPLAY() : PINNED()) && accepted && !memcmp(&run,&expected,sizeof run));
    assert(!hirsel_core_test_replay_provider_calls());
    printf("4 pool workers final %016lx trace ",run.last);
    for (size_t i=0;i<32;i++) printf("%02x",run.digest[i]);
    fflush(stdout);
    diverge = 1;
    assert(REPLAY() == 1 && !accepted);
    diverge = 2;
    relink();
    if (argc > 1) {
        int before = entered;
        assert(PINNED() == 2 && entered == before);
    }
    assert(REPLAY() == 1 && !accepted);
    relink();
    assert(!pthread_barrier_destroy(&start));
    printf(" arrivals %d%d%d%d -> %d%d%d%d, 16 joins, provider bytes and commits matched, divergence and relinked edit refused\n",
        recorded[0],recorded[1],recorded[2],recorded[3],arrival[0],arrival[1],arrival[2],arrival[3]);
}
