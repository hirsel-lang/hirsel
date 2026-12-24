#define _GNU_SOURCE
#include "hirsel_rt.h"
#include <assert.h>
#include <fcntl.h>
#include <stdio.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uint64_t word;
typedef uint8_t byte;
typedef struct { word size, align, logical, clean; } Layout;
typedef struct { word sender, receiver, available; byte status; } Channel;
typedef struct { byte kind, status; } Transfer;
extern Channel hirsel_core_channel_new(void *, word, Layout, word);
extern Transfer hirsel_core_send(void *, word, void *, word);
extern Transfer hirsel_core_receive(void *, word, void *, word);
extern void hirsel_core_sender_drop(word);
extern byte hirsel_core_receiver_drop(void *, word);
typedef struct { word ptr, requested, available; } Allocation;
typedef struct { word first, second; } Pair;
extern Channel hirsel_core_conn_new(void *, word, word, const word *, word, word);
extern Transfer hirsel_core_conn_send(void *, word, word *, word, bool);
extern Pair hirsel_core_conn_receive(void *, word, word *, word, bool);
extern void hirsel_core_client_drop(void *, word);
extern byte hirsel_core_inbox_drop(void *, word);
extern Allocation hirsel_core_alloc(void *, word, word, word, word, bool, byte);
extern void hirsel_core_free_value(void *, word, word);
extern void hirsel_core_raise_builtin(void *, byte, word);
extern void hirsel_core_raise_capacity(void *, word, word, word);
extern byte hirsel_core_work_steps(void *, word, word, word, word);
extern word hirsel_core_step_remaining(void *);
_Static_assert(offsetof(hirsel_os_config, parameters) == 56 && offsetof(hirsel_os_config, cred_grants_len) == 208 && offsetof(hirsel_os_config, cores) == 304 && sizeof(hirsel_os_config) == 312, "OsConfig ABI");
_Static_assert(offsetof(hirsel_net_rule, bits) == 24 && offsetof(hirsel_net_rule, trust) == 48, "RuleView ABI");
typedef struct { word code, length, revision; byte id[4]; } Descriptor;
typedef struct { byte (*bridge)(word *, word *, void *); word adapter; Layout x, r; word crossing[10]; } Spawn;
typedef struct { word task, requested, available; byte status; } Unit;
typedef struct { byte kind; word causes; byte status; } Join;
extern Unit hirsel_core_spawn_unit(void *, word, word, void *, const Spawn *, word);
extern Join hirsel_core_join(void *, word, void *, word);
extern byte hirsel_core_fail_causes(void *, word);
static Descriptor descriptor = {.length=4, .id={3,'a','d','d'}};
static unsigned runs, helpers;
static int mismatch;
static struct { word now, result, tuned[2], dials[3], datagrams[2], bound; byte random[32], file[5], digest[32]; uint16_t port; } observed, saved;
static byte handover[] = {11,0,0,0,1,0,8,41,0,0,0,0,0,0,0};

static void check_epoch(void *ctx, word clock, word expected) {
    assert(!hirsel_core_seat_right(ctx, clock, 12, 1));
    assert(hirsel_core_seat_right(ctx, clock, 12, 0) == expected);
    hirsel_outcome r = hirsel_core_host_clock(ctx, 12, clock, 0, 0, 0);
    assert(!r.status && !r.error && !r.written && r.value == expected);
    assert(hirsel_core_seat_right(ctx, clock, 12, 0) == expected);
}

static word expected_epoch;
static byte clock_root(void *ctx, word *cfg, byte *out) {
    (void)out;
    check_epoch(ctx, 3, expected_epoch);
    if (cfg[4]) {
        hirsel_outcome now = hirsel_core_host_clock(ctx, 11, 3, 0, 0, 0);
        assert(!now.status && !now.error && (now.value != 0) == expected_epoch);
    }
    check_epoch(ctx, 4, 0);
    hirsel_outcome supplied = hirsel_core_provide_clock(ctx, 42, 0, 0);
    assert(!supplied.status && !supplied.error && supplied.value);
    check_epoch(ctx, supplied.value, 0);
    return 0;
}

static byte closed_root(void *ctx, word *cfg, byte *out) {
    (void)cfg; (void)out;
    word value = 7;
    Channel c = hirsel_core_channel_new(ctx, 1, (Layout){8,8,8,0}, 0);
    assert(!c.status && c.sender && c.receiver);
    assert(hirsel_core_send(ctx,c.sender,&value,0).kind == 1);
    hirsel_core_sender_drop(c.sender);
    value = 0;
    Transfer t = hirsel_core_receive(ctx,c.receiver,&value,0);
    assert(t.kind == 1 && !t.status && value == 7);
    t = hirsel_core_receive(ctx,c.receiver,&value,0);
    assert(!t.kind && !t.status && value == 7);
    assert(!hirsel_core_receiver_drop(ctx,c.receiver));
    c = hirsel_core_channel_new(ctx, 1, (Layout){8,8,8,0}, 0);
    assert(!c.status && c.sender && c.receiver);
    assert(!hirsel_core_receiver_drop(ctx,c.receiver));
    t = hirsel_core_send(ctx,c.sender,&value,0);
    assert(!t.kind && !t.status && value == 7);
    hirsel_core_sender_drop(c.sender);
    return 0;
}

// Five variants: the first holds a list of words, the last a list of bytes, and
// the rest own nothing. Both lists cross in the three words after the payload.
// The skips after the fifth are spare.
static word sum_count, sum_tag;
static Channel sum_channel(void *ctx) {
    word rows[] = {
        0, 8 | sum_count << 32, 32 | 96UL << 32, 96 | 96UL << 32,
        64 | 96UL << 32, 0, 0, 0,
        32, 32UL << 32, 8, 8,
        32, 0, 1, 1,
    };
    word cross[] = {56, (word)rows, 4};
    Channel c = hirsel_core_conn_new(ctx, 1, 16, cross, 56, 0);
    assert(!c.status && c.sender && c.receiver);
    return c;
}

static byte bad_sum_root(void *ctx, word *cfg, byte *out) {
    (void)cfg; (void)out;
    word item[7] = {sum_tag};
    hirsel_core_conn_send(ctx, sum_channel(ctx).sender, item, 0, false);
    return 0;
}

static byte sum_root(void *ctx, word *cfg, byte *out) {
    (void)cfg; (void)out;
    static const struct { word tag, len, cap, width; } arms[] = {{0,2,3,8}, {4,9,16,1}};
    word room = **(word **)ctx;
    Channel c = sum_channel(ctx);
    word open = **(word **)ctx;
    for (word i = 0; i < 2; i++) {
        word bytes = arms[i].len * arms[i].width, charge = arms[i].cap * arms[i].width;
        word old = hirsel_core_alloc(ctx, 0, charge, 8, charge, false, 0).ptr;
        assert(old);
        memset((void *)old, 41 + (int)i, charge);
        word item[7] = {arms[i].tag, 0, 0, 0, old, arms[i].len, arms[i].cap};
        Transfer t = hirsel_core_conn_send(ctx, c.sender, item, 0, false);
        assert(!t.kind && !t.status && **(word **)ctx == open);
        Pair r = hirsel_core_conn_receive(ctx, c.receiver, item, 0, false);
        assert(!r.first && item[0] == arms[i].tag);
        assert(item[4] != old && item[5] == arms[i].len && item[6] == arms[i].len);
        for (word j = 0; j < bytes; j++) assert(((byte *)item[4])[j] == 41 + i);
        assert(**(word **)ctx == open - ((bytes + 7) & ~7UL));
        hirsel_core_free_value(ctx, item[4], (bytes + 7) & ~7UL);
        assert(**(word **)ctx == open);
    }
    for (word tag = 1; tag < 4; tag++) {
        word item[7] = {tag, 5, 6, 7, 1, 4096, 4096}, sent[7];
        memcpy(sent, item, sizeof item);
        Transfer t = hirsel_core_conn_send(ctx, c.sender, item, 0, false);
        assert(!t.kind && !t.status);
        memset(item, 0, sizeof item);
        assert(!hirsel_core_conn_receive(ctx, c.receiver, item, 0, false).first);
        assert(!memcmp(item, sent, sizeof item) && **(word **)ctx == open);
    }
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver) && **(word **)ctx == room);
    return 0;
}

static byte worker(word *ctx, word *output, void *input) {
    word value = *(word *)input;
    assert(hirsel_core_step_remaining(ctx) == 25);
    assert(!hirsel_core_work_steps(ctx,3,0,0,90));
    if (value == 43) {
        hirsel_core_raise_builtin(ctx, 2, 91);
        hirsel_core_raise_capacity(ctx, 92, 100, 19);
        return 1;
    }
    hirsel_outcome cell = hirsel_core_provide_clock(ctx, value, 0, 0);
    assert(cell.value && !hirsel_core_clock_advance_to(ctx, cell.written, value + 1, 0).status);
    value = hirsel_core_host_clock(ctx, 11, cell.value, 0, 0, 0).value;
    assert(value == 42);
    Channel c = hirsel_core_channel_new(ctx, 1, (Layout){8,8,8,0}, 0);
    assert(!c.status && c.sender && c.receiver);
    assert(hirsel_core_send(ctx,c.sender,&value,0).kind == 1);
    assert(hirsel_core_receive(ctx,c.receiver,output,0).kind == 1);
    hirsel_core_sender_drop(c.sender);
    assert(!hirsel_core_receiver_drop(ctx,c.receiver));
    return 0;
}

static byte child(word *ctx, word *output, void *input) {
    word value;
    memcpy(&value, (byte *)input + 23, 8);
    assert(*(word *)input == 17 && ((word *)input)[1] == (word)child);
    assert(hirsel_core_step_remaining(ctx) == 50);
    helpers++;
    Spawn entry = {worker,0,{8,8,8,0},{8,8,8,0},{8,0,0,0,8,8,0,0,0,8}};
    Unit unit = hirsel_core_spawn_unit(ctx,10,4096,&value,&entry,0);
    assert(unit.task && !unit.status && hirsel_core_step_remaining(ctx) == 25);
    Join joined = hirsel_core_join(ctx,unit.task,output,0);
    assert(!joined.status && hirsel_core_step_remaining(ctx) == 47);
    if (value == 43) {
        assert(joined.kind == 1 && joined.causes);
        return hirsel_core_fail_causes(ctx,joined.causes);
    }
    assert(!joined.kind && !joined.causes);
    return 0;
}

static hirsel_outcome call(hirsel_provider *p, hirsel_request *r, word task) {
    assert(p->wait(p->state,r,task).a == 0);
    hirsel_step step = p->issue(p->state,r,task);
    assert(!step.kind);
    return p->deliver(p->state,r,step.outcome);
}

// Refusals must leave the tape, the operands and the later sequence unchanged.
static void unrecorded(void *ctx, word net) {
    static const word changed[][2] = {{5,0},{5,3},{6,4096},{7,9},{7,9UL<<32},{8,1}};
    for (word i = 0; i < sizeof changed / sizeof *changed; i++) {
        word args[14] = {0,0,0x7f000001,0,0,1}, before[14];
        args[changed[i][0]] = changed[i][1];
        memcpy(before,args,sizeof args);
        for (byte op = 0; op < 3; op++) {
            hirsel_outcome r = hirsel_core_host_io(ctx,op ? 246 : 245,net,(hirsel_buffer *)args,op ? 6 + op : 0,0);
            assert(r.error == 0x4000000300000008 && !r.value && !r.status && !memcmp(before,args,sizeof args));
        }
    }
    for (byte mode = 0; mode < 7; mode++) {
        word args[14] = {0};
        assert(hirsel_core_host_io(ctx,246,net,mode == 2 ? NULL : (hirsel_buffer *)args,mode,0).error == 0x4000000300000008);
    }
    word invalid[14] = {0,0,0x7f000001,0,8,5};
    assert(hirsel_core_host_io(ctx,245,net,(hirsel_buffer *)invalid,0,0).error == 0x1600000008);
    invalid[5] = 0;
    assert(hirsel_core_host_io(ctx,245,net + 1,(hirsel_buffer *)invalid,0,0).error == 2);
    assert(hirsel_core_host_connect(ctx,net,0,0,0x7f000002,observed.port,0,0,0,0).error == 2);
    static const struct { word options[4], error; } udp[] = {
        {{64|1536UL<<32,0,50},0x4000000300000008},
        {{64|1536UL<<32,0,0x101UL<<32,3},0x4000000300000008},
        {{65|1536UL<<32,0,50},0x1600000008},
        {{64|1536UL<<32,1UL<<31},0x1600000008},
        {{64|1536UL<<32,0,1UL<<32,3},0x1600000008},
    };
    for (word i = 0; i < sizeof udp / sizeof *udp; i++) {
        word options[4];
        memcpy(options,udp[i].options,sizeof options);
        hirsel_outcome open = hirsel_core_host_udp_open(ctx,net,false,options,0);
        assert(open.error == udp[i].error && !open.value && !open.status);
        hirsel_address_outcome bind = hirsel_core_host_udp_bind(ctx,net,0,0,0x7f000001,0,options,0);
        assert(bind.error == udp[i].error && !bind.value && !bind.status && !bind.port);
    }
}

static byte root(void *ctx, word *cfg, byte *out) {
    runs++;
    hirsel_provider *p = (void *)cfg[5];
    word *grants = (void *)cfg[3];
    assert(cfg[4] == 5 && grants[0] == 3 && grants[1] == 4 && grants[2] == 1 && grants[3] == 2 && grants[4] == 10);
    check_epoch(ctx, grants[0], 0);
    observed.now = hirsel_core_host_clock(ctx,11,grants[0],0,0,0).value;
    assert(observed.now);
    hirsel_buffer buf = {observed.random, 0, sizeof observed.random};
    hirsel_outcome random = hirsel_core_host_io(ctx,18,mismatch == 1 ? grants[0] : grants[1],&buf,0,0);
    if (mismatch == 1 || mismatch == 5) {
        byte empty[32] = {0};
        assert((random.error || random.status) && !buf.len && !memcmp(observed.random,empty,32));
        return 0;
    }
    assert(!random.status && !random.error && buf.len == sizeof observed.random);
    hirsel_request read = {.op=1, .handle=grants[2], .data=mismatch == 2 ? "other" : "input", .size=5, .buf=observed.file, .cap=5};
    hirsel_outcome file = call(p, &read, 2);
    if (mismatch == 2) {
        assert(file.status && !read.len && !observed.file[0]);
        return 0;
    }
    assert(!file.error && file.value == 5 && read.len == 5 && !memcmp(read.buf, "abcde", 5));
    hirsel_address_outcome net = hirsel_core_host_listen(ctx, grants[3], 0, 0, mismatch == 3 ? 0x7f000002 : 0x7f000001, 0, 8, 0);
    if (mismatch == 3) {
        assert(net.error && !net.value && !net.port);
        return 0;
    }
    assert(!net.error && !net.status && net.value && net.port && net.lo == 0x7f000001);
    observed.port = net.port;
    unrecorded(ctx, grants[3]);
    for (byte extended = 0; extended < 2; extended++) {
        word args[14] = {0,0,0x7f000001,0,8,1};
        hirsel_outcome tuned = hirsel_core_host_io(ctx,245 + extended,grants[3],(hirsel_buffer *)args,extended ? 8 : 0,0);
        assert(!tuned.error && !tuned.status && tuned.value && args[3] && args[2] == 0x7f000001);
        observed.tuned[extended] = args[3];
    }
    hirsel_outcome dial = hirsel_core_host_connect(ctx,grants[3],0,0,0x7f000001,observed.port,0,0,0,0);
    assert(!dial.error && !dial.status && dial.value);
    observed.dials[0] = dial.value;
    word target[14] = {0,0,0x7f000001,observed.port,0,1};
    dial = hirsel_core_host_io(ctx,246,grants[3],(hirsel_buffer *)target,7,0);
    assert(!dial.error && !dial.status && dial.value && dial.value != observed.dials[0]);
    observed.dials[1] = dial.value;
    dial = hirsel_core_host_connect(ctx,grants[3],0,0,0x7f000001,1,0,0,0,0);
    assert((dial.error & 255) == 5 && dial.error >> 32 && !dial.value && !dial.status);
    observed.dials[2] = dial.error;
    word options[4] = {64|1536UL<<32,4096|4096UL<<32};
    hirsel_outcome open = hirsel_core_host_udp_open(ctx,grants[3],false,options,0);
    assert(!open.error && !open.status && open.value);
    observed.datagrams[0] = open.value;
    options[1] = 0;
    hirsel_address_outcome bind = hirsel_core_host_udp_bind(ctx,grants[3],0,0,0x7f000001,0,options,0);
    assert(!bind.error && !bind.status && bind.value && bind.lo == 0x7f000001 && bind.port);
    observed.datagrams[1] = bind.value;
    observed.bound = bind.port;
    word room = **(word **)ctx;
    word bound[8];
    assert(hirsel_core_step_enter_at(ctx, bound, 500, 0));
    for (word i = 0; i < 2; i++) {
        handover[7] = mismatch == 4 ? 47 : 41 + 2*i;
        hirsel_helper_call spawn = {&descriptor,8192,50,handover,sizeof handover};
        hirsel_request req = {.op=164, .handle=grants[4], .data=&spawn, .size=sizeof spawn, .buf=&observed.result, .cap=8};
        hirsel_outcome end = call(p, &req, 1);
        assert(**(word **)ctx == room);
        if (mismatch == 4) {
            assert((end.error || end.status) && !req.len && !observed.result);
            assert(hirsel_core_step_remaining(ctx) == 500);
            hirsel_core_step_leave(ctx);
            return 0;
        }
        assert(hirsel_core_step_remaining(ctx) == 500 - 3*(i+1));
        if (!i) assert(!end.status && !end.error && end.value == 1 && req.len == 8 && observed.result == 42);
        else assert(end.status == 1 && !req.len && observed.result == 42);
    }
    hirsel_core_step_leave(ctx);
    assert(hirsel_core_trace_digest(ctx, observed.digest));
    out[0] = 2;
    out[1] = 42;
    return 0;
}

static byte direct(void *ctx, word *cfg, byte *out) {
    (void)out;
    word *grants = (void *)cfg[3];
    check_epoch(ctx, grants[0], 1);
    check_epoch(ctx, grants[1], 0);
    byte data[32] = {0};
    hirsel_buffer buf = {data,0,sizeof data};
    assert(!hirsel_core_host_io(ctx,18,grants[1],&buf,0,0).error && buf.len == 32);
    hirsel_address_outcome net = hirsel_core_host_listen(ctx,grants[3],0,0,0x7f000001,0,8,0);
    assert(net.port && !net.error);
    assert(hirsel_core_secret_wrap(ctx,grants[0],grants[1],&buf,0).error == 1);
    return 0;
}

// Change a grant or answer and recompute its XXH3, exercising checks
// beyond transport corruption. Restore the original block on a second call.
static void reseal(int fd, word sequence, size_t byte_offset) {
    byte block[240];
    assert(pread(fd,block,16,23) == 16);
    off_t pos = 0;
    for (;;) {
        uint32_t stream, n;
        word seq;
        assert(pread(fd,block+16,20,pos) == 20);
        memcpy(&stream,block+20,4);
        memcpy(&seq,block+24,8);
        memcpy(&n,block+32,4);
        if (!stream && seq == sequence) {
            assert(byte_offset < n && n+44 <= sizeof block);
            assert(pread(fd,block+36,n,pos+20) == n);
            block[36 + byte_offset] ^= 1;
            word hash = hirsel_core_xxh3_short(block,n+36);
            memcpy(block+36+n,&hash,8);
            assert(pwrite(fd,block+36,n+8,pos+20) == n+8);
            return;
        }
        pos += 28+n;
    }
}

static hirsel_step wrap_issue(void *state, void *raw, word task) {
    (void)state; (void)raw; (void)task;
    abort();
}

static byte wrap_entry(void *ctx, word *cfg, byte *out) {
    (void)cfg;
    (void)out;
    check_epoch(ctx, 3, 0);
    byte data[4] = {0};
    hirsel_buffer buf = {data,0,sizeof data};
    hirsel_outcome result = hirsel_core_secret_wrap(ctx,17,23,&buf,18);
    assert(result.error && !buf.len);
    return 0;
}

void replay_checks(void) {
    word clock = 3, plain[32] = {65536,0,0,(word)&clock,0};
    assert(!hirsel_core_run(plain,clock_root));
    assert(!hirsel_core_run(plain,closed_root));
    assert(!hirsel_core_run(plain,sum_root));
    sum_count = 5;
    assert(!hirsel_core_run(plain,sum_root));
    // The second tag has a valid low half, and four times it wraps to a valid skip.
    const word tags[] = {5, 1UL << 62 | 1};
    for (int i = 0; i < 2; i++) {
        sum_tag = tags[i];
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) _exit(hirsel_core_run(plain,bad_sum_root));
        int status;
        assert(waitpid(pid,&status,0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 102);
    }
    plain[4] = 1;
    expected_epoch = 1;
    assert(!hirsel_core_run(plain,clock_root));
    expected_epoch = 0;
    assert(!setenv("HIRSEL_TEST_SIM_SEED","37",1));
    assert(!hirsel_core_run(plain,clock_root));
    assert(!unsetenv("HIRSEL_TEST_SIM_SEED"));
    hirsel_provider fixture = {.state="test",.issue=wrap_issue};
    word custom[32] = {65536,0,0,(word)&clock,1,(word)&fixture};
    assert(!hirsel_core_run(custom,wrap_entry));
    hirsel_requirement grants[] = {{2,0},{3,0},{0,0},{1,0},{9,0}};
    hirsel_net_rule rules[] = {
        {.dir=0,.family=1,.reach=1,.first=443,.last=443},
        {.dir=1,.family=1,.lo=1,.bits=128,.last=65535},
        {.dir=1,.lo=0x7f000001,.bits=32,.last=65535},
        {.dir=0,.lo=0x7f000001,.bits=32,.first=1,.last=65535},
        {.dir=6,.lo=0x7f000001,.bits=32,.last=65535},
    };
    hirsel_view directory = {(byte *)".",1};
    hirsel_os_config config = {
        .root_limit=65536, .directories=&directory, .directories_len=1,
        .grant_mask=(1<<1)|(1<<2)|(1<<3)|(1<<9), .parameters=grants,
        .parameters_len=5, .net_rules=rules, .net_rules_len=5,
    };
    hirsel_os_config *os = &config;
    descriptor.code = (word)child - (word)&descriptor;
    Spawn bridge = {child,17,{31,8,31,0},{8,8,8,0},{31,0,0,16,15,8,0,0,0,8}};
    word descriptors[] = {1,(word)&descriptor}, rows[] = {1,(word)&descriptor,(word)&bridge,0};
    byte revision[32] = {1}, build[32] = {2};
    assert(!hirsel_core_os_run(os,NULL,direct));
    int fd = open("input", O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(fd >= 0 && write(fd,"abcde",5)==5 && !close(fd));
    assert(!setenv("HIRSEL_RECORD","units.htb",1));
#define RECORD() hirsel_core_os_run_recording_with_units(os,NULL,NULL,root,"units",revision,build,descriptors,rows,false)
#define REPLAY() hirsel_core_os_replay(os,NULL,NULL,root,"units.htb",1,"units",revision,build,descriptors,rows)
    grants[0].index = 1;
    assert(RECORD() == 103 && !runs && access("units.htb",F_OK) != 0);
    grants[0].index = 0;
    assert(RECORD() == 42 && runs == 1 && helpers == 2);
    saved = observed;
    memset(&observed,0,sizeof observed);
    assert(!unlink("input"));
    assert(REPLAY() == 0 && runs == 2 && helpers == 4);
    assert(!memcmp(&observed,&saved,sizeof saved));
    assert(!hirsel_core_test_replay_provider_calls());
    fd = open("trace.bin",O_CREAT|O_WRONLY|O_EXCL,0600);
    assert(fd >= 0 && write(fd,saved.digest,32) == 32 && !close(fd));
    assert(hirsel_core_os_run_sim_world(os,NULL,NULL,root,0,0,0) == 103 && runs == 2);
    rules[2].roots[31] = 1;
    assert(REPLAY() == 2 && runs == 2);
    rules[2].roots[31] = 0;
    os->cores = 2;
    assert(REPLAY() == 2 && runs == 2);
    os->cores = 0;
    rules[0].last++;
    assert(REPLAY() == 2 && runs == 2);
    rules[0].last--;
    os->grant_mask ^= 8;
    assert(REPLAY() == 2 && runs == 2);
    os->grant_mask ^= 8;
    grants[2].kind = 2;
    assert(REPLAY() == 2 && runs == 2);
    grants[2].kind = 0;
    rows[3] = 1;
    assert(REPLAY() == 2 && runs == 2);
    rows[3] = 0;
    fd = open("units.htb", O_RDWR);
    assert(fd >= 0);
    reseal(fd,1,2);
    assert(REPLAY() == 2 && runs == 2);
    reseal(fd,1,2);
    for (mismatch = 1; mismatch <= 4; mismatch++) {
        memset(&observed,0,sizeof observed);
        assert(REPLAY() == 1 && helpers == 4);
    }
    memset(&observed,0,sizeof observed);
    reseal(fd,7,15); // random written count
    assert(REPLAY() == 1 && helpers == 4);
    reseal(fd,7,15);
    assert(!close(fd) && !hirsel_core_test_replay_provider_calls());
    puts("Format 36 passed with Clock, Random, Fs, Net, Tasks, channels, two helpers, funding, causes and matching trace");
}
