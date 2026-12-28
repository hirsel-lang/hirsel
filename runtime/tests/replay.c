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
static bool io_err(HirselCoreIoError e, uint8_t tag, uint32_t code) { return e.tag == tag && e.code == code; }
_Static_assert(offsetof(HirselCoreOsConfig, parameters) == 56 && offsetof(HirselCoreOsConfig, cred_grants_len) == 208 && offsetof(HirselCoreOsConfig, cores) == 304 && sizeof(HirselCoreOsConfig) == 312, "OsConfig ABI");
_Static_assert(offsetof(HirselCoreNetIpRule, bits) == 24 && offsetof(HirselCoreNetTlsRule, trust) == 48 && sizeof(HirselCoreNetRule) == 88, "RuleView ABI");
typedef struct { word code, length, revision; byte id[4]; } Descriptor;
typedef struct { byte (*bridge)(HirselCoreContext *, word *, void *); word adapter; HirselCoreValueLayout x, r; word crossing[10]; } Spawn;
static Descriptor descriptor = {.length=4, .id={3,'a','d','d'}};
static unsigned runs, helpers;
static int mismatch;
static struct { word now, result, tuned[2], dials[3], datagrams[2], bound; byte random[32], file[5], digest[32]; uint16_t port; } observed, saved;
static byte handover[] = {11,0,0,0,1,0,8,41,0,0,0,0,0,0,0};

static void check_epoch(HirselCoreContext *ctx, word clock, word expected) {
    assert(!hirsel_core_seat_right(ctx, clock, 12, 1));
    assert(hirsel_core_seat_right(ctx, clock, 12, 0) == expected);
    HirselCoreHostOutcome r = hirsel_core_host_clock(ctx, 12, clock, NULL, 0, 0);
    assert(!r.status && !r.error.tag && !r.written && r.value == expected);
    assert(hirsel_core_seat_right(ctx, clock, 12, 0) == expected);
}

static word expected_epoch;
static byte clock_root(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)out;
    check_epoch(ctx, 3, expected_epoch);
    if (cfg->grants_len) {
        HirselCoreHostOutcome now = hirsel_core_host_clock(ctx, 11, 3, NULL, 0, 0);
        assert(!now.status && !now.error.tag && (now.value != 0) == expected_epoch);
    }
    check_epoch(ctx, 4, 0);
    HirselCoreHostOutcome supplied = hirsel_core_provide_clock(ctx, 42, 0, 0);
    assert(!supplied.status && !supplied.error.tag && supplied.value);
    check_epoch(ctx, supplied.value, 0);
    return 0;
}

static byte closed_root(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)cfg; (void)out;
    word value = 7;
    HirselCoreChannelNew c = hirsel_core_channel_new(ctx, 1, (HirselCoreValueLayout){8,8,8,0}, 0);
    assert(!c.status && c.sender && c.receiver);
    assert(hirsel_core_send(ctx,c.sender,&value,0).transferred);
    hirsel_core_sender_drop(c.sender);
    value = 0;
    HirselCoreTransfer t = hirsel_core_receive(ctx,c.receiver,&value,0);
    assert(t.transferred && !t.status && value == 7);
    t = hirsel_core_receive(ctx,c.receiver,&value,0);
    assert(!t.transferred && !t.status && value == 7);
    assert(!hirsel_core_receiver_drop(ctx,c.receiver));
    c = hirsel_core_channel_new(ctx, 1, (HirselCoreValueLayout){8,8,8,0}, 0);
    assert(!c.status && c.sender && c.receiver);
    assert(!hirsel_core_receiver_drop(ctx,c.receiver));
    t = hirsel_core_send(ctx,c.sender,&value,0);
    assert(!t.transferred && !t.status && value == 7);
    hirsel_core_sender_drop(c.sender);
    return 0;
}

// Five variants: the first holds a list of words, the last a list of bytes, and
// the rest own nothing. Both lists cross in the three words after the payload.
// The skips after the fifth are spare.
static word sum_count, sum_tag;
static HirselCoreChannelNew sum_channel(HirselCoreContext *ctx) {
    word rows[] = {
        0, 8 | sum_count << 32, 32 | 96UL << 32, 96 | 96UL << 32,
        64 | 96UL << 32, 0, 0, 0,
        32, 32UL << 32, 8, 8,
        32, 0, 1, 1,
    };
    word cross[] = {56, (word)rows, 4};
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 1, 16, cross, 56, 0);
    assert(!c.status && c.sender && c.receiver);
    return c;
}

static byte bad_sum_root(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)cfg; (void)out;
    word item[7] = {sum_tag};
    hirsel_core_conn_send(ctx, sum_channel(ctx).sender, item, 0, false);
    return 0;
}

static byte sum_root(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)cfg; (void)out;
    static const struct { word tag, len, cap, width; } arms[] = {{0,2,3,8}, {4,9,16,1}};
    word room = **(word **)ctx;
    HirselCoreChannelNew c = sum_channel(ctx);
    word open = **(word **)ctx;
    for (word i = 0; i < 2; i++) {
        word bytes = arms[i].len * arms[i].width, charge = arms[i].cap * arms[i].width;
        word old = (word)hirsel_core_alloc(ctx, NULL, charge, 8, charge, false, 0).pointer;
        assert(old);
        memset((void *)old, 41 + (int)i, charge);
        word item[7] = {arms[i].tag, 0, 0, 0, old, arms[i].len, arms[i].cap};
        HirselCoreConnSend t = hirsel_core_conn_send(ctx, c.sender, item, 0, false);
        assert(!t.kind && !t.status && **(word **)ctx == open);
        HirselCoreConnReceive r = hirsel_core_conn_receive(ctx, c.receiver, item, 0, false);
        assert(!r.kind && item[0] == arms[i].tag);
        assert(item[4] != old && item[5] == arms[i].len && item[6] == arms[i].len);
        for (word j = 0; j < bytes; j++) assert(((byte *)item[4])[j] == 41 + i);
        assert(**(word **)ctx == open - ((bytes + 7) & ~7UL));
        hirsel_core_free_value(ctx, (void *)item[4], (bytes + 7) & ~7UL);
        assert(**(word **)ctx == open);
    }
    for (word tag = 1; tag < 4; tag++) {
        word item[7] = {tag, 5, 6, 7, 1, 4096, 4096}, sent[7];
        memcpy(sent, item, sizeof item);
        HirselCoreConnSend t = hirsel_core_conn_send(ctx, c.sender, item, 0, false);
        assert(!t.kind && !t.status);
        memset(item, 0, sizeof item);
        assert(!hirsel_core_conn_receive(ctx, c.receiver, item, 0, false).kind);
        assert(!memcmp(item, sent, sizeof item) && **(word **)ctx == open);
    }
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver) && **(word **)ctx == room);
    return 0;
}

static byte worker(HirselCoreContext *ctx, word *output, void *input) {
    word value = *(word *)input;
    assert(hirsel_core_step_remaining(ctx) == 25);
    assert(!hirsel_core_work_steps(ctx,3,0,0,90));
    if (value == 43) {
        hirsel_core_raise_builtin(ctx, 2, 91);
        hirsel_core_raise_capacity(ctx, 92, 100, 19);
        return 1;
    }
    HirselCoreHostOutcome cell = hirsel_core_provide_clock(ctx, value, 0, 0);
    assert(cell.value && !hirsel_core_clock_advance_to(ctx, cell.written, value + 1, 0).status);
    value = hirsel_core_host_clock(ctx, 11, cell.value, NULL, 0, 0).value;
    assert(value == 42);
    HirselCoreChannelNew c = hirsel_core_channel_new(ctx, 1, (HirselCoreValueLayout){8,8,8,0}, 0);
    assert(!c.status && c.sender && c.receiver);
    assert(hirsel_core_send(ctx,c.sender,&value,0).transferred);
    assert(hirsel_core_receive(ctx,c.receiver,output,0).transferred);
    hirsel_core_sender_drop(c.sender);
    assert(!hirsel_core_receiver_drop(ctx,c.receiver));
    return 0;
}

static byte child(HirselCoreContext *ctx, word *output, void *input) {
    word value;
    memcpy(&value, (byte *)input + 23, 8);
    assert(*(word *)input == 17 && ((word *)input)[1] == (word)child);
    assert(hirsel_core_step_remaining(ctx) == 50);
    helpers++;
    Spawn entry = {worker,0,{8,8,8,0},{8,8,8,0},{8,0,0,0,8,8,0,0,0,8}};
    HirselCoreSpawnUnit unit = hirsel_core_spawn_unit(ctx,10,4096,&value,&entry,0);
    assert(unit.task && !unit.status && hirsel_core_step_remaining(ctx) == 25);
    HirselCoreJoin joined = hirsel_core_join(ctx,unit.task,output,0);
    assert(!joined.status && hirsel_core_step_remaining(ctx) == 47);
    if (value == 43) {
        assert(joined.kind == 1 && joined.causes);
        return hirsel_core_fail_causes(ctx,joined.causes);
    }
    assert(!joined.kind && !joined.causes);
    return 0;
}

static HirselCoreHostOutcome call(const HirselCoreProvider *p, HirselCoreHostRequest *r, word task) {
    assert(p->wait(p->state,r,task).kind == 0);
    HirselCoreStep step = p->issue(p->state,r,task);
    assert(!step.kind);
    return p->deliver(p->state,r,step.outcome);
}

// Refusals must leave the tape, the operands and the later sequence unchanged.
static void unrecorded(HirselCoreContext *ctx, word net) {
    static const word changed[][2] = {{5,0},{5,3},{6,4096},{7,9},{7,9UL<<32},{8,1}};
    for (word i = 0; i < sizeof changed / sizeof *changed; i++) {
        word args[14] = {0,0,0x7f000001,0,0,1}, before[14];
        args[changed[i][0]] = changed[i][1];
        memcpy(before,args,sizeof args);
        for (byte op = 0; op < 3; op++) {
            HirselCoreHostOutcome r = hirsel_core_host_io(ctx,op ? 246 : 245,net,(HirselCoreBuffer *)args,op ? 6 + op : 0,0);
            assert(io_err(r.error, 8, 0x40000003u) && !r.value && !r.status && !memcmp(before,args,sizeof args));
        }
    }
    for (byte mode = 0; mode < 7; mode++) {
        word args[14] = {0};
        assert(io_err(hirsel_core_host_io(ctx,246,net,mode == 2 ? NULL : (HirselCoreBuffer *)args,mode,0).error, 8, 0x40000003u));
    }
    word invalid[14] = {0,0,0x7f000001,0,8,5};
    assert(io_err(hirsel_core_host_io(ctx,245,net,(HirselCoreBuffer *)invalid,0,0).error, 8, 0x16u));
    invalid[5] = 0;
    assert(io_err(hirsel_core_host_io(ctx,245,net + 1,(HirselCoreBuffer *)invalid,0,0).error, 2, 0));
    assert(io_err(hirsel_core_host_connect(ctx,net,0,0,0x7f000002,observed.port,0,0,0,0).error, 2, 0));
    static const struct { word options[4]; uint8_t tag; uint32_t code; } udp[] = {
        {{64|1536UL<<32,0,50},8,0x40000003u},
        {{64|1536UL<<32,0,0x101UL<<32,3},8,0x40000003u},
        {{65|1536UL<<32,0,50},8,0x16u},
        {{64|1536UL<<32,1UL<<31},8,0x16u},
        {{64|1536UL<<32,0,1UL<<32,3},8,0x16u},
    };
    for (word i = 0; i < sizeof udp / sizeof *udp; i++) {
        word options[4];
        memcpy(options,udp[i].options,sizeof options);
        HirselCoreHostOutcome open = hirsel_core_host_udp_open(ctx,net,false,options,0);
        assert(io_err(open.error, udp[i].tag, udp[i].code) && !open.value && !open.status);
        HirselCoreAddressOutcome bind = hirsel_core_host_udp_bind(ctx,net,0,0,0x7f000001,0,options,0);
        assert(io_err(bind.error, udp[i].tag, udp[i].code) && !bind.value && !bind.status && !bind.port);
    }
}

static byte root(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    runs++;
    const HirselCoreProvider *p = cfg->provider;
    const word *grants = cfg->grants;
    assert(cfg->grants_len == 5 && grants[0] == 3 && grants[1] == 4 && grants[2] == 1 && grants[3] == 2 && grants[4] == 10);
    check_epoch(ctx, grants[0], 0);
    observed.now = hirsel_core_host_clock(ctx,11,grants[0],NULL,0,0).value;
    assert(observed.now);
    HirselCoreBuffer buf = {observed.random, 0, sizeof observed.random};
    HirselCoreHostOutcome random = hirsel_core_host_io(ctx,18,mismatch == 1 ? grants[0] : grants[1],&buf,0,0);
    if (mismatch == 1 || mismatch == 5) {
        byte empty[32] = {0};
        assert((random.error.tag || random.status) && !buf.len && !memcmp(observed.random,empty,32));
        return 0;
    }
    assert(!random.status && !random.error.tag && buf.len == sizeof observed.random);
    HirselCoreHostRequest read = {.operation=1, .handle=grants[2], .path=(const byte *)(mismatch == 2 ? "other" : "input"), .path_len=5, .buffer={observed.file, 0, 5}};
    HirselCoreHostOutcome file = call(p, &read, 2);
    if (mismatch == 2) {
        assert(file.status && !read.buffer.len && !observed.file[0]);
        return 0;
    }
    assert(!file.error.tag && file.value == 5 && read.buffer.len == 5 && !memcmp(read.buffer.data, "abcde", 5));
    HirselCoreAddressOutcome net = hirsel_core_host_listen(ctx, grants[3], 0, 0, mismatch == 3 ? 0x7f000002 : 0x7f000001, 0, 8, 0);
    if (mismatch == 3) {
        assert(net.error.tag && !net.value && !net.port);
        return 0;
    }
    assert(!net.error.tag && !net.status && net.value && net.port && net.lo == 0x7f000001);
    observed.port = net.port;
    unrecorded(ctx, grants[3]);
    for (byte extended = 0; extended < 2; extended++) {
        word args[14] = {0,0,0x7f000001,0,8,1};
        HirselCoreHostOutcome tuned = hirsel_core_host_io(ctx,245 + extended,grants[3],(HirselCoreBuffer *)args,extended ? 8 : 0,0);
        assert(!tuned.error.tag && !tuned.status && tuned.value && args[3] && args[2] == 0x7f000001);
        observed.tuned[extended] = args[3];
    }
    HirselCoreHostOutcome dial = hirsel_core_host_connect(ctx,grants[3],0,0,0x7f000001,observed.port,0,0,0,0);
    assert(!dial.error.tag && !dial.status && dial.value);
    observed.dials[0] = dial.value;
    word target[14] = {0,0,0x7f000001,observed.port,0,1};
    dial = hirsel_core_host_io(ctx,246,grants[3],(HirselCoreBuffer *)target,7,0);
    assert(!dial.error.tag && !dial.status && dial.value && dial.value != observed.dials[0]);
    observed.dials[1] = dial.value;
    dial = hirsel_core_host_connect(ctx,grants[3],0,0,0x7f000001,1,0,0,0,0);
    assert(dial.error.tag == 5 && dial.error.code && !dial.value && !dial.status);
    observed.dials[2] = ((word)dial.error.code << 32) | dial.error.tag;
    word options[4] = {64|1536UL<<32,4096|4096UL<<32};
    HirselCoreHostOutcome open = hirsel_core_host_udp_open(ctx,grants[3],false,options,0);
    assert(!open.error.tag && !open.status && open.value);
    observed.datagrams[0] = open.value;
    options[1] = 0;
    HirselCoreAddressOutcome bind = hirsel_core_host_udp_bind(ctx,grants[3],0,0,0x7f000001,0,options,0);
    assert(!bind.error.tag && !bind.status && bind.value && bind.lo == 0x7f000001 && bind.port);
    observed.datagrams[1] = bind.value;
    observed.bound = bind.port;
    word room = **(word **)ctx;
    word bound[8];
    assert(hirsel_core_step_enter_at(ctx, bound, 500, 0));
    for (word i = 0; i < 2; i++) {
        handover[7] = mismatch == 4 ? 47 : 41 + 2*i;
        HirselCoreHelperCall spawn = {&descriptor,8192,50,handover,sizeof handover};
        HirselCoreHostRequest req = {.operation=164, .handle=grants[4], .path=(const byte *)&spawn, .path_len=sizeof spawn, .buffer={(byte *)&observed.result, 0, 8}};
        HirselCoreHostOutcome end = call(p, &req, 1);
        assert(**(word **)ctx == room);
        if (mismatch == 4) {
            assert((end.error.tag || end.status) && !req.buffer.len && !observed.result);
            assert(hirsel_core_step_remaining(ctx) == 500);
            hirsel_core_step_leave(ctx);
            return 0;
        }
        assert(hirsel_core_step_remaining(ctx) == 500 - 3*(i+1));
        if (!i) assert(!end.status && !end.error.tag && end.value == 1 && req.buffer.len == 8 && observed.result == 42);
        else assert(end.status == 1 && !req.buffer.len && observed.result == 42);
    }
    hirsel_core_step_leave(ctx);
    assert(hirsel_core_trace_digest(ctx, observed.digest));
    out->kind = 2;
    out->exit = 42;
    return 0;
}

static byte direct(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)out;
    const word *grants = cfg->grants;
    check_epoch(ctx, grants[0], 1);
    check_epoch(ctx, grants[1], 0);
    byte data[32] = {0};
    HirselCoreBuffer buf = {data,0,sizeof data};
    assert(!hirsel_core_host_io(ctx,18,grants[1],&buf,0,0).error.tag && buf.len == 32);
    HirselCoreAddressOutcome net = hirsel_core_host_listen(ctx,grants[3],0,0,0x7f000001,0,8,0);
    assert(net.port && !net.error.tag);
    assert(io_err(hirsel_core_secret_wrap(ctx,grants[0],grants[1],&buf,0).error, 1, 0));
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

static HirselCoreStep wrap_issue(void *state, HirselCoreHostRequest *raw, word task) {
    (void)state; (void)raw; (void)task;
    abort();
}

static byte wrap_entry(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)cfg;
    (void)out;
    check_epoch(ctx, 3, 0);
    byte data[4] = {0};
    HirselCoreBuffer buf = {data,0,sizeof data};
    HirselCoreHostOutcome result = hirsel_core_secret_wrap(ctx,17,23,&buf,18);
    assert(result.error.tag && !buf.len);
    return 0;
}

void replay_checks(void) {
    word clock = 3;
    HirselCoreProcessConfig plain = {.root_limit=65536, .grants=&clock, .grants_len=0};
    assert(!hirsel_core_run(&plain,clock_root));
    assert(!hirsel_core_run(&plain,closed_root));
    assert(!hirsel_core_run(&plain,sum_root));
    sum_count = 5;
    assert(!hirsel_core_run(&plain,sum_root));
    // The second tag has a valid low half, and four times it wraps to a valid skip.
    const word tags[] = {5, 1UL << 62 | 1};
    for (int i = 0; i < 2; i++) {
        sum_tag = tags[i];
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) _exit(hirsel_core_run(&plain,bad_sum_root));
        int status;
        assert(waitpid(pid,&status,0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 102);
    }
    plain.grants_len = 1;
    expected_epoch = 1;
    assert(!hirsel_core_run(&plain,clock_root));
    expected_epoch = 0;
    assert(!setenv("HIRSEL_TEST_SIM_SEED","37",1));
    assert(!hirsel_core_run(&plain,clock_root));
    assert(!unsetenv("HIRSEL_TEST_SIM_SEED"));
    HirselCoreProvider fixture = {.state="test",.issue=wrap_issue};
    HirselCoreProcessConfig custom = {.root_limit=65536,.grants=&clock,.grants_len=1,.provider=&fixture};
    assert(!hirsel_core_run(&custom,wrap_entry));
    HirselCoreEntryRequirement grants[] = {{2,0},{3,0},{0,0},{1,0},{9,0}};
    HirselCoreCidr excluded = {.bits=8,.lo=0x0a000000};
    HirselCoreNetRule rules[] = {
        {.ip={.kind=HIRSEL_CORE_NET_CONNECT,.family=HIRSEL_CORE_NET_V6,.exclusions=&excluded,.count=1,.first=443,.last=443}},
        {.ip={.kind=HIRSEL_CORE_NET_LISTEN,.family=HIRSEL_CORE_NET_V6,.lo=1,.bits=128,.last=65535}},
        {.ip={.kind=HIRSEL_CORE_NET_LISTEN,.lo=0x7f000001,.bits=32,.last=65535}},
        {.ip={.kind=HIRSEL_CORE_NET_CONNECT,.lo=0x7f000001,.bits=32,.first=1,.last=65535}},
        {.ip={.kind=HIRSEL_CORE_NET_UDP_BIND,.lo=0x7f000001,.bits=32,.last=65535}},
    };
    HirselCoreView directory = {(const byte *)".",1};
    HirselCoreOsConfig config = {
        .root_limit=65536, .directories=&directory, .directories_len=1,
        .grant_mask=(1<<1)|(1<<2)|(1<<3)|(1<<9), .parameters=grants,
        .parameters_len=5, .net_rules=rules, .net_rules_len=5,
    };
    HirselCoreOsConfig *os = &config;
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
    rules[2].tls.roots[31] = 1;
    assert(REPLAY() == 2 && runs == 2);
    rules[2].tls.roots[31] = 0;
    os->cores = 2;
    assert(REPLAY() == 2 && runs == 2);
    os->cores = 0;
    excluded.bits++;
    assert(REPLAY() == 2 && runs == 2);
    excluded.bits--;
    rules[0].ip.last++;
    assert(REPLAY() == 2 && runs == 2);
    rules[0].ip.last--;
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
