#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

#include "hirsel_rt.h"
typedef HirselCorePair Pair;
typedef HirselCoreView View;
typedef HirselCoreBuffer Buffer;
typedef HirselEmbedBuffer Output;
typedef HirselCoreHostOutcome Outcome;
typedef HirselCoreEntry Entry;
typedef hirsel_call Call;
typedef hirsel_block Block;
typedef HirselEmbedConfig Config;
typedef HirselEmbedTransport Transport;
typedef HirselCoreStep Step;
typedef HirselCoreProvider Provider;
typedef uint64_t word;
typedef uint8_t byte;
static int decoded;
static void component(Call *call, word *ret) {
    decoded++;
    assert(call->plan.len == 1 && *call->plan.data == 42 && !call->execute);
    assert(call->limits[8] == 999 && call->input.len == 1);
    void *s = call->state, *p = NULL;
    Pair refusal;
    assert(!hirsel_data_decode_alloc(s, 8, 64, &p) && !((word)p & 63));
    *(word *)p = 0;
    Block root = {{p, 8}, 8, 0, 0, UINT64_MAX, 0};
    assert(!hirsel_data_decode_block(s, &root));
    if (*call->input.data == 0) {
        assert(hirsel_data_decode_admit(s, UINT64_MAX, &refusal) == 1);
        assert(refusal.value == UINT64_MAX && refusal.status < UINT64_MAX);
        assert(hirsel_data_decode_block(s, &root) == 1);
    } else {
        assert(!hirsel_data_decode_admit(s, 16, &refusal));
        *(word *)p = *call->input.data;
        Block child = {{p, 8}, 8, 8, 0, 0, 0};
        assert(!hirsel_data_decode_block(s, &child));
        *(word *)p = 99;
    }
    hirsel_data_decode_free(s, p, 8, 64);
    ret[0] = 0;
    ret[1] = 3;
}

static void decode(HirselCoreContext *ctx) {
    word envelope[9] = {0x101574448, 0, 0, 0, 0, 8, 8, 1, 42};
    word limits[9] = {32, 3, 5, 6, 9, 1, 2, 100, 999};
    byte data = 77;
    Buffer w = {(byte *)envelope, 65, 0}, in = {&data, 1, 0};
    word *out = NULL;
    word unguarded[96] = {0}, payer[8] = {65536};
    unguarded[0] = (word)payer;
    unguarded[2] = 65536;
    assert(__hirsel_decode_bound((HirselCoreContext *)unguarded, &w, &in, limits, &out, 1, component) && !out && !decoded);
    assert(!__hirsel_decode_bound(ctx, &w, &in, limits, &out, 1, component));
    assert(*out == 77);
    hirsel_core_free(out, 8);
    out = NULL;
    data = 0;
    assert(__hirsel_decode_bound(ctx, &w, &in, limits, &out, 1, component) && !out);
    envelope[1] = 1;
    assert(__hirsel_decode_bound(ctx, &w, &in, limits, &out, 1, component) && !out && decoded == 2);
}

static void flow(HirselCoreContext *ctx) {
    word a[4] = {0}, out[4];
    assert(!hirsel_core_flow(ctx, NULL, 0, NULL, &out, 1));
    void *g = (void *)out[1];
    assert(g && !hirsel_core_flow(ctx, g, 1, NULL, &out, 1));
    word reader = out[1], writer[2];
    for (int i = 0; i < 2; i++) {
        word args[] = {reader, 1, 8, 8};
        assert(!hirsel_core_flow(ctx, g, 3, args, &out, 1) && out[0] == 0);
        writer[i] = out[1];
    }
    word item = 123, dst = 0;
    word push[] = {writer[1], 3, (word)&item, 8};
    assert(!hirsel_core_flow(ctx, g, 4, push, &out, 1) && !out[0]);
    assert(!hirsel_core_flow(ctx, g, 4, push, &out, 1) && out[0] == 4);
    word pull[] = {reader, (word)&dst};
    assert(!hirsel_core_flow(ctx, g, 7, pull, &out, 1) && out[0] == 3 && dst == 0);
    a[0] = writer[0]; a[1] = 4;
    assert(!hirsel_core_flow(ctx, g, 5, a, &out, 1));
    assert(!hirsel_core_flow(ctx, g, 7, pull, &out, 1) && !out[0] && out[1] == 3 && out[2] == 1 && dst == 123);
    for (int i = 0; i < 2; i++) {
        a[0] = writer[i];
        assert(!hirsel_core_flow(ctx, g, 6, a, &out, 1));
    }
    assert(!hirsel_core_flow(ctx, g, 7, pull, &out, 1) && out[0] == 2);
    assert(!hirsel_core_flow(ctx, g, 8, NULL, &out, 1));
}

static void flow_merge_order(HirselCoreContext *ctx) {
    enum { Sinks = 2, Inputs = 130 };
    word out[4], readers[Sinks], writers[Inputs][Sinks];
    assert(!hirsel_core_flow(ctx, NULL, 0, NULL, &out, 1));
    void *g = (void *)out[1];
    for (int j = 0; j < Sinks; j++) {
        assert(!hirsel_core_flow(ctx, g, 1, NULL, &out, 1) && !out[0]);
        readers[j] = out[1];
    }
    assert(!hirsel_core_flow(ctx, NULL, 0, NULL, &out, 1));
    void *other = (void *)out[1];
    assert(!hirsel_core_flow(ctx, other, 1, NULL, &out, 1) && !out[0]);
    word foreign[] = {out[1], 1, 8, 8};
    assert(!hirsel_core_flow(ctx, g, 3, foreign, &out, 1) && out[0] == 1);
    hirsel_core_flow_drop(other);
    for (int i = 0; i < Inputs; i++) {
        for (int j = 0; j < Sinks; j++) {
            word args[] = {readers[j], 1, 8, 8};
            assert(!hirsel_core_flow(ctx, g, 3, args, &out, 1) && !out[0]);
            writers[i][j] = out[1];
        }
    }
    assert(hirsel_core_flow(ctx, g, 7, foreign, &out, 1) == 1);
    for (int i = Inputs - 1; i >= 0; i--) {
        for (int j = 0; j < Sinks; j++) {
            word item = i * Sinks + j, push[] = {writers[i][j], 7, (word)&item, 8};
            assert(!hirsel_core_flow(ctx, g, 4, push, &out, 1) && !out[0]);
            assert(!hirsel_core_flow(ctx, g, 6, push, &out, 1) && !out[0]);
        }
    }
    for (int j = 0; j < Sinks; j++) {
        word item, pull[] = {readers[j], (word)&item};
        for (word i = 0; i < Inputs; i++) {
            assert(!hirsel_core_flow(ctx, g, 7, pull, &out, 1) && !out[0]);
            assert(out[1] == 7 && out[2] == i && item == i * Sinks + j);
        }
        assert(!hirsel_core_flow(ctx, g, 7, pull, &out, 1) && out[0] == 2);
    }
    assert(!hirsel_core_flow(ctx, g, 8, NULL, &out, 1) && !out[0]);
}

static void check_local_context(HirselCoreContext *ctx, word limit) {
    assert(!((word)ctx & 15));
    assert(hirsel_core_frame_admit(ctx, 64, false).pointer == ctx);
    HirselCoreAllocation block = hirsel_core_alloc(ctx, NULL, 32, 8, 32, false, 0);
    assert(block.pointer);
    HirselCoreAllocation refused = hirsel_core_frame_admit(ctx, limit, false);
    assert(!refused.pointer && refused.capacity.requested == limit && refused.capacity.available == limit - 96);

    hirsel_core_raise_capacity(ctx, 17, refused.capacity.requested, refused.capacity.available);
    hirsel_core_raise_builtin(ctx, 1, 18);
    HirselCoreCauseCell *head = hirsel_core_causes_take(ctx);
    assert(head && hirsel_core_cause_value(head)->site == 17);
    const HirselCoreCauseCell *next = hirsel_core_cause_next(head);
    assert(next && hirsel_core_cause_value(next)->site == 18 && !hirsel_core_cause_next(next));
    hirsel_core_causes_drop(head);

    hirsel_core_free(block.pointer, 32);
    hirsel_core_refunds_drain(ctx);
    hirsel_core_frame_refund(ctx, 64);
    assert(hirsel_core_frame_admit(ctx, limit, false).pointer == ctx);
    hirsel_core_frame_refund(ctx, limit);
}

static byte local_entry(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    check_local_context(ctx, cfg->root_limit - 288);
    out->kind = 2;
    out->exit = 42;
    return 0;
}

static void local_flow(word ctx, word state) {
    check_local_context((HirselCoreContext *)ctx, 4096);
    ++*(word *)state;
}

static unsigned transformed;
static byte transform(word *ctx, word *code, word *state, word key, word *in, word *out, byte *present, word site) {
    assert(ctx[2] == 50 && *code == 200 && site == 9);
    check_local_context((HirselCoreContext *)ctx, 4096);
    assert(*state == 10 + transformed);
    transformed++;
    *out = *in + (*state)++;
    *present = key != 1;
    return key == 4;
}

static void typed_flow(HirselCoreContext *ctx) {
    hirsel_core_refunds_drain(ctx);
    word before = hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available;
    for (unsigned change = 0; change < 5; ++change) {
        word out[4], mode = 1, code = 200, state = 10, result = 0, item = 11;
        assert(!hirsel_core_flow(ctx, NULL, 0, &mode, &out, 1));
        void *g = (void *)out[1];
        word sink[] = {8, 1, 2, 3, 4};
        assert(!hirsel_core_flow(ctx, g, 1, sink, &out, 1) && !out[0]);
        word reader = out[1];
        word op[] = {reader, 1, 4096, 50, (word)&state, 8, 8, 8, 8, (word)&code,
                     (word)transform, 1, 2, 3, 4, 8, 5, 6, 7, 8};
        word port[] = {reader, 1, 8, 8, 1, 2, 3, 4};
        port[3 + change] ^= 12;
        assert(hirsel_core_flow(ctx, g, 3, port, &out, 1) == 1);
        unsigned output = change ? 10 + change : 7;
        op[output] ^= 12;
        assert(hirsel_core_flow(ctx, g, 2, op, &out, 9) == 1);
        op[output] ^= 12;
        assert(!hirsel_core_flow(ctx, g, 2, op, &out, 9) && !out[0]);
        word input[] = {out[1], 1, 8, 8, 5, 6, 7, 8};
        input[3 + change] ^= 12;
        assert(hirsel_core_flow(ctx, g, 3, input, &out, 1) == 1);
        input[3 + change] ^= 12;
        assert(!hirsel_core_flow(ctx, g, 3, input, &out, 1) && !out[0]);
        word push[] = {out[1], 2, (word)&item, 8, 5, 6, 7, 8};
        word pull[] = {reader, (word)&result, 8, 1, 2, 3, 4};
        transformed = 0;
        push[3 + change] ^= 12;
        assert(hirsel_core_flow(ctx, g, 4, push, &out, 1) == 1);
        push[3 + change] ^= 12;
        assert(!hirsel_core_flow(ctx, g, 4, push, &out, 1) && !out[0]);
        pull[2 + change] ^= 12;
        assert(hirsel_core_flow(ctx, g, 7, pull, &out, 1) == 1);
        assert(!result && !transformed);
        pull[2 + change] ^= 12;
        assert(!hirsel_core_flow(ctx, g, 7, pull, &out, 1) && !out[0]);
        assert(out[1] == 2 && result == 21 && transformed == 1);
        hirsel_core_flow_drop(g);
        hirsel_core_refunds_drain(ctx);
        assert(hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available == before);
    }
}

static void stage(HirselCoreContext *ctx) {
    word out[4], code = 200, state = 10, result = 0;
    transformed = 0;
    assert(!hirsel_core_flow(ctx, NULL, 0, NULL, &out, 1));
    void *g = (void *)out[1];
    assert(!hirsel_core_flow(ctx,g,1,NULL,&out,1));
    word reader = out[1];
    word op[] = {reader,1,4096,50,(word)&state,8,8,8,8,(word)&code,(word)transform};
    assert(!hirsel_core_flow(ctx,g,2,op,&out,9) && !out[0]);
    word args[] = {out[1],1,8,8};
    assert(!hirsel_core_flow(ctx,g,3,args,&out,1) && !out[0]);
    word item = 11, push[] = {out[1],1,(word)&item,8};
    for (word key = 1; key <= 3; key++) {
        push[1] = key;
        assert(!hirsel_core_flow(ctx,g,4,push,&out,1) && !out[0]);
    }
    push[1] = 4;
    assert(!hirsel_core_flow(ctx,g,4,push,&out,1) && out[0] == 4 && transformed == 3);
    word pull[] = {reader,(word)&result};
    assert(!hirsel_core_flow(ctx,g,7,pull,&out,1) && !out[0] && out[1] == 2 && result == 22);
    assert(!hirsel_core_flow(ctx,g,4,push,&out,1) && !out[0] && transformed == 3);
    assert(!hirsel_core_flow(ctx,g,7,pull,&out,1) && !out[0] && out[1] == 3 && result == 23);
    assert(!hirsel_core_flow(ctx,g,7,pull,&out,1) && out[0] == 1 && out[1] == 4);
    assert(!hirsel_core_flow(ctx,g,4,push,&out,1) && !out[0]);
    assert(!hirsel_core_flow(ctx,g,4,push,&out,1) && out[0] == 3);
    assert(!hirsel_core_flow(ctx,g,8,NULL,&out,1) && out[0] == 1 && out[1] == 0 && out[2] == 4 && out[3] == 1);
    assert(state == 10 && transformed == 4);
}

static long mapped_pages(void) {
    long pages = 0;
    FILE *f = fopen("/proc/self/statm", "r");
    assert(f && fscanf(f, "%ld", &pages) == 1 && !fclose(f));
    return pages;
}

// A stage has a context of its own. Closing it unmaps the 64 KiB slab that
// context allocates from, however many stages a run closes.
static void repeated_stages(HirselCoreContext *ctx) {
    enum { Laps = 256 };
    for (int i = 0; i < Laps; i++) stage(ctx);
    long before = mapped_pages();
    for (int i = 0; i < Laps; i++) stage(ctx);
    assert((mapped_pages() - before) * sysconf(_SC_PAGESIZE) < Laps / 2 * 65536);
}

static void failed(HirselCoreContext *ctx, Outcome r, word site, word requested, word available) {
    HirselCoreCauseCell *cell = hirsel_core_causes_take(ctx);
    const HirselCoreCause *cause = cell ? hirsel_core_cause_value(cell) : NULL;
    assert(r.status == 1 && cause && cause->site == site && !hirsel_core_cause_next(cell));
    assert((word)cause->message.data == requested && cause->message.len == available);
    hirsel_core_causes_drop(cell);
}

static void served_failures(HirselCoreContext *ctx) {
    typedef struct { word next, id, fields[9], data, len, dst, room, written, reply, secret; } Row;
    typedef struct { word next, family, lock, reserved[4], closed, id, hand, kind, a, b, boot, length; Row *pending, *held; } Cell;
    _Static_assert(sizeof(Row) == 144, "hirsel-core-rt RequestRow ABI drift");
    _Static_assert(sizeof(Cell) == 136, "hirsel-core-rt Cell size ABI drift");
    _Static_assert(offsetof(Cell, next) == 0 && offsetof(Cell, family) == 8 && offsetof(Cell, lock) == 16, "hirsel-core-rt Cell header ABI drift");
    _Static_assert(offsetof(Cell, closed) == 56 && offsetof(Cell, id) == 64 && offsetof(Cell, hand) == 72 && offsetof(Cell, kind) == 80, "hirsel-core-rt Cell provider ABI drift");
    _Static_assert(offsetof(Cell, a) == 88 && offsetof(Cell, b) == 96 && offsetof(Cell, boot) == 104 && offsetof(Cell, length) == 112, "hirsel-core-rt Cell data ABI drift");
    _Static_assert(offsetof(Cell, pending) == 120 && offsetof(Cell, held) == 128, "hirsel-core-rt Cell queue ABI drift");
    word net = hirsel_core_provide_net(ctx, 1, 0).written;
    Cell *port = (Cell *)((word *)ctx)[42];
    assert(net && port->hand == net && !port->pending && !port->held);
    word reply[7] = {0};
    byte output[3] = {0}, storage[4] = {0};
    Row row = {.data=(word)"abc", .len=3, .dst=(word)output, .room=3, .reply=(word)reply};
    port->pending = &row;
    word id = hirsel_core_port_next(ctx, net, 0).value;
    Buffer b = {storage, 2, 4};
    assert(id);
    failed(ctx, hirsel_core_call_payload(ctx, id, 1, &b, 61), 61, 0, 0);
    failed(ctx, hirsel_core_call_payload(ctx, id, 0, &b, 62), 62, 3, 2);
    failed(ctx, hirsel_core_call_secret(ctx, id, 0, 63), 63, 0, 0);
    failed(ctx, hirsel_core_port_fill(ctx, net + 1, id, &b, 64), 64, 0, 0);
    failed(ctx, hirsel_core_udp_fill_packets(ctx, net, id, &b, 65), 65, 0, 0);
    failed(ctx, hirsel_core_port_reply(ctx, net + 1, id, 0, 0, 0, 0, 0, 0, 0, 66), 66, 0, 0);
    assert(!row.written && port->held == &row);
    assert(!hirsel_core_port_reply(ctx, net, id, 0, 0, 0, 0, 0, 0, 0, 0).status && !port->held);
    failed(ctx, hirsel_core_call_word(ctx, id, 0, 67), 67, 0, 0);
    failed(ctx, hirsel_core_port_next(ctx, net + 1, 68), 68, 0, 0);
}

static byte exercise(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *result) {
    assert(hirsel_core_args_len(ctx, 0) == 1 && hirsel_core_args_get(ctx, 0, 0) == cfg->args);
    assert(!hirsel_core_args_get(ctx, 0, 1));
    word bound[8];
    assert(hirsel_core_contain_enter(ctx, bound, 0, 2048, 50, 0).layers == 2);
    hirsel_core_contain_leave(ctx, 0x12);
    Outcome process = hirsel_core_provide_process(ctx, 0);
    assert(process.value && process.written && process.written != process.value);
    failed(ctx, hirsel_core_process_trigger(ctx, process.value, 59), 59, 0, 0);
    assert(!hirsel_core_process_trigger(ctx, process.written, 0).status);
    Outcome port = hirsel_core_provide_dir(ctx, 256, 0);
    assert(port.written && !hirsel_core_port_next(ctx, port.written, 0).written);
    failed(ctx, hirsel_core_port_next(ctx, process.written, 60), 60, 0, 0);
    served_failures(ctx);
    Outcome clock = hirsel_core_provide_clock(ctx, 100, 7, 0);
    assert(clock.value && !hirsel_core_clock_advance_to(ctx, clock.written, 130, 0).status);
    assert(!hirsel_core_clock_advance_to(ctx, clock.written, 90, 0).status);
    assert(hirsel_core_host_clock(ctx, 11, clock.value, NULL, 0, 0).value == 130);
    assert(!hirsel_core_clock_set_wall(ctx, clock.written, 3, 0).status);
    assert(hirsel_core_host_clock(ctx, 10, clock.value, NULL, 0, 0).value == 3);
    assert(hirsel_core_contain_enter(ctx,bound,0,2048,50,0).layers == 2);
    word nested[4];
    assert(!hirsel_core_flow(ctx,NULL,0,NULL,&nested,1));
    void *scoped = (void *)nested[1];
    assert(!hirsel_core_flow(ctx,scoped,1,NULL,&nested,1));
    word args[] = {nested[1],1,8,8};
    assert(!hirsel_core_flow(ctx,scoped,3,args,&nested,1) && nested[0] == 0);
    hirsel_core_contain_leave(ctx,0x12);
    assert(!hirsel_core_flow(ctx,scoped,8,NULL,&nested,1) && nested[0] == 0);
    flow(ctx);
    flow_merge_order(ctx);
    typed_flow(ctx);
    stage(ctx);
    repeated_stages(ctx);
    decode(ctx);
    result->kind = 2;
    result->exit = 42;
    return 0;
}

static int closed, stopped;
static int dial(void *state, word id, byte *token, word len) {
    assert(state == &closed && id && len == 9 && !memcmp(token, "Bearer ab", 9));
    return 0;
}
static int send_frame(void *state, word id, byte *data, word n, Output *reply, word sequence) {
    assert(state == &closed && id && sequence == 1 && n <= reply->cap);
    for (word i = 0; i < n; i++) reply->data[i] = data[n-1-i];
    reply->len = n;
    return 0;
}
static void hangup(void *state, word id) { assert(id); ++*(int *)state; }
static void stop(void *state) { assert(state == &closed); stopped++; }
static byte launch(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)ctx; (void)out;
    *(Transport *)cfg->state = (Transport){64, &closed, dial, send_frame, hangup, stop};
    return 0;
}
static void embed(const HirselCoreOsConfig *os) {
    byte json[] = "{\"entries\":[],\"tables\":[],\"version\":2}";
    byte digest[] = {0xb3,0x9e,0x30,0x57,0x78,0xac,0x19,0xe5,0xa1,0xa7,0x3d,0xc5,0xe6,0x60,0x1a,0x51,
                     0x6e,0x93,0x6c,0x14,0x1b,0x84,0x0c,0xc8,0x7b,0x40,0x23,0xd6,0x15,0xd4,0xa5,0x64};
    byte fp[32], data[16];
    assert(!__hirsel_default_embed(NULL, os, NULL, NULL, launch, json, sizeof(json)-1, 0));
    View manifest = hirsel_embed_v4_manifest();
    assert(manifest.len == sizeof(json)-1 && !memcmp(manifest.data, json, manifest.len));
    assert(!hirsel_embed_harness_manifest_fp(json, sizeof(json)-1, fp) && !memcmp(fp, digest, 32));
    byte launched[] = " { \"version\": 2, \"tables\": [],\"launch\":{\"n\": 1}, \"entries\": [] } ";
    assert(!hirsel_embed_harness_manifest_fp(launched,sizeof(launched)-1,fp) && !memcmp(fp,digest,32));
    byte canonical[] = "{\"entries\":[{\"a\":true,\"z\":null}],\"tables\":[],\"version\":2}";
    byte revision[] = "{\"version\":2,\"entries\":[{\"z\":null,\"revision\":\"foo\",\"a\":true}],\"tables\":[]}";
    byte plain[32], projected[32];
    assert(!hirsel_embed_harness_manifest_fp(canonical,sizeof(canonical)-1,plain));
    assert(!hirsel_embed_harness_manifest_fp(revision,sizeof(revision)-1,projected) && !memcmp(plain,projected,32));
    byte invalid[] = "{\"entries\":[1],\"tables\":[],\"version\":2}";
    assert(hirsel_embed_harness_manifest_fp(invalid,sizeof(invalid)-1,projected) == -2);
    Config cfg = {.size=sizeof(cfg), .abi=4, .fp={fp,32}, .limit=65536, .credit=128, .timeout=1000};
    Output out = {data,sizeof(data),0};
    word gen = 0, max, seq;
    fp[0] ^= 1;
    assert(hirsel_embed_v4_start(&cfg, &gen, &out) == 1 && !gen);
    fp[0] ^= 1;
    cfg.grants = (View){(byte *)"grant",5};
    assert(hirsel_embed_v4_start(&cfg,&gen,&out) == 2 && !gen);
    cfg.grants = (View){0};
    assert(!hirsel_embed_v4_start(&cfg, &gen, &out) && gen);
    Pair s;
    assert(!hirsel_embed_v4_dial(gen, (View){(byte *)"ab",2}, &max, &s) && max == 64);
    assert(!hirsel_embed_v4_send(s, (View){(byte *)"abc",3}));
    uint32_t ready;
    assert(!hirsel_embed_v4_wait(s, 1, 1, 0, &seq, &ready) && (ready&1) && seq == 2);
    out.cap = 1;
    assert(hirsel_embed_v4_recv(s, &out) == 6 && out.len == 3);
    out.cap = sizeof(data);
    assert(!hirsel_embed_v4_recv(s, &out) && out.len == 3 && !memcmp(data,"cba",3));
    assert(!hirsel_embed_v4_hangup(s) && closed == 1);
    out.cap = 0;
    assert(hirsel_embed_v4_stop(gen, &out) == 6 && out.len == 8 && !stopped);
    out.cap = sizeof(data);
    assert(!hirsel_embed_v4_stop(gen, &out) && stopped && out.len == 8 && data[4] == 232 && data[5] == 3);
    assert(hirsel_embed_v4_recv(s, &out) == 3);
}

#include "embed_grants.h"

static int runs, code = 8, refuse;
static byte simple(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    assert(ctx && cfg->root_limit == 65536);
    assert(hirsel_core_args_len(ctx,0) == 1);
    const Buffer *arg = hirsel_core_args_get(ctx,0,0);
    assert(arg && arg->len == 3 && !memcmp(arg->data,"arg",3));
    if (refuse) {
        const Provider *provider = cfg->provider;
        assert(provider && !provider->wait(provider->state,NULL,0).kind);
        Step step = provider->issue(provider->state,NULL,0);
        assert(!step.kind && step.outcome.status == 2);
        assert(provider->resume(provider->state,NULL,0).outcome.status == 2);
        assert(provider->abort(provider->state,NULL,0,1).status == 2);
        assert(provider->deliver(provider->state,NULL,step.outcome).status == 2);
    }
    runs++;
    out->kind = 2;
    out->exit = code;
    return 0;
}

static void tape(const char *path) {
    View arg = {(const byte *)"arg",3};
    HirselCoreOsConfig config = {.root_limit=65536, .args=&arg, .args_len=1};
    HirselCoreOsConfig *os = &config;
    char identity[2049];
    memset(identity, 'a', sizeof(identity)-1);
    identity[sizeof(identity)-1] = 0;
    byte revision[32] = {7}, build[32] = {42};
    os->grant_mask = 1;
    assert(hirsel_core_os_run_recording(os,NULL,NULL,simple,identity,revision,build) == 103 && !runs);
    os->grant_mask = 0;
    assert(!setenv("HIRSEL_RECORD", path, 1));
    assert(hirsel_core_os_run_recording(os, NULL, NULL, simple, identity, revision, build) == 8);
    assert(!getenv("HIRSEL_RECORD") && runs == 1);
#define REPLAY() hirsel_core_os_replay(os, NULL, NULL, simple, path, 1, identity, revision, build, NULL, NULL)
    assert(REPLAY() == 0 && runs == 2 && !hirsel_core_test_replay_provider_calls());
    code++;
    assert(REPLAY() == 1 && runs == 3);
    revision[0]++;
    assert(REPLAY() == 2 && runs == 3);
    revision[0]--;
    arg.len--;
    assert(REPLAY() == 2 && runs == 3);
    arg.len++;
    code--;
    refuse = 1;
    assert(REPLAY() == 1 && runs == 4 && hirsel_core_test_replay_provider_calls() == 5);
    int fd = open(path, O_RDWR);
    byte head[24];
    assert(fd >= 0 && read(fd,head,24) == 24);
    assert(!memcmp(head,"\0HTB",4) && head[20] == 36 && head[21] == 0 && head[22] == 1);
    byte tape_bytes[4096];
    ssize_t size = pread(fd,tape_bytes,sizeof(tape_bytes),0);
    int copy = open("native.htb",O_WRONLY|O_CREAT|O_TRUNC|O_NOFOLLOW,0600);
    assert(size > 2048 && size < 4096 && copy >= 0 && write(copy,tape_bytes,size) == size && !close(copy));
    byte bad = tape_bytes[size-1] ^ 1;
    assert(pwrite(fd,&bad,1,size-1) == 1 && REPLAY() == 2 && runs == 4);
    assert(pwrite(fd,tape_bytes+size-1,1,size-1) == 1);
    assert(lseek(fd,0,SEEK_END) > 0 && write(fd,"Y",1) == 1);
    assert(REPLAY() == 2 && runs == 4);
    assert(!ftruncate(fd,32) && !close(fd));
    assert(REPLAY() == 2 && runs == 4);
    assert(!unlink(path));
}

static byte read_tape_arg(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    const Buffer *arg = hirsel_core_args_get(ctx, 0, 0);
    assert(cfg->grants_len == 1 && arg && arg->len);
    out->kind = 2;
    out->exit = arg->data[arg->len - 1];
    return 0;
}

static void tape_checksum_boundaries(const char *path) {
    const size_t totals[] = {
        43, 47, 48, 63, 64, 65, 95, 96, 97, 127, 128, 129, 143, 144, 145, 159, 160, 161,
        167, 169, 170, 172, 175, 176, 177, 191, 192, 193, 207, 208, 209, 223, 224, 225,
        239, 240, 241, 1023, 1024, 1025, 2049
    };
    byte payload[2049], revision[32] = {7}, build[32] = {42};
    for (size_t i = 0; i < sizeof payload; i++) payload[i] = 1 + i % 97;
    View arg = {payload, 0};
    HirselCoreEntryRequirement grant = {10, 0};
    HirselCoreOsConfig os = {.root_limit=65536, .args=&arg, .args_len=1,
                             .parameters=&grant, .parameters_len=1};
    for (size_t i = 0; i < sizeof totals / sizeof *totals; i++) {
        size_t frame = totals[i] - 36 - 3;
        size_t field = frame - (frame <= 128 ? 1 : 2) - 1;
        arg.len = field - (field <= 128 ? 1 : 2);
        assert(!setenv("HIRSEL_RECORD", path, 1));
        assert(hirsel_core_os_run_recording(&os, NULL, NULL, read_tape_arg, "args", revision, build)
               == payload[arg.len - 1]);
        if (totals[i] <= 240) {
            byte block[240];
            uint32_t first_size, size;
            word recorded;
            int fd = open(path, O_RDONLY);
            assert(fd >= 0 && pread(fd, &first_size, 4, 16) == 4);
            assert(pread(fd, block, 16, 23) == 16);
            off_t offset = first_size + 28;
            size_t body = totals[i] - 16;
            assert(pread(fd, block + 16, body, offset) == (ssize_t)body);
            memcpy(&size, block + 32, 4);
            assert(size + 36 == totals[i]);
            assert(pread(fd, &recorded, 8, offset + body) == 8 && !close(fd));
            assert(recorded == hirsel_core_xxh3_short(block, totals[i]));
        }
        assert(!hirsel_core_os_replay(&os, NULL, NULL, read_tape_arg, path, 1, "args",
                                      revision, build, NULL, NULL));
        assert(!unlink(path));
    }
}

static int secret_runs, secret_denials;
static bool expect_absent;
static byte holds_secret(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    static const byte expected[32] = {
        0x5b,0xdc,0xc1,0x46,0xbf,0x60,0x75,0x4e,0x6a,0x04,0x24,0x26,0x08,0x95,0x75,0xc7,
        0x5a,0x00,0x3f,0x08,0x9d,0x27,0x39,0x83,0x9d,0xec,0x58,0xb9,0x64,0xec,0x38,0x43
    };
    Buffer message = {(byte *)"what do ya want for nothing?",28,0};
    byte tag[32] = {0}, untouched[32] = {0};
    assert(!getenv("HIRSEL_RECORD_MODE") && !getenv("HIRSEL_RECORD_KEY"));
    const word *grants = cfg->grants;
    Outcome r = hirsel_core_secret_hmac_sha256(ctx,grants[0],&message,tag,0);
    assert(!r.status);
    if (expect_absent) {
        assert(r.error.tag == 2 && !r.written && !memcmp(tag,untouched,sizeof tag));
        secret_denials++;
    } else {
        assert(!r.error.tag && !memcmp(tag,expected,sizeof tag));
        secret_runs++;
    }
    out->kind = 2;
    out->exit = 8;
    return 0;
}

/* A source-free replay may still enter recorded code that never reads the Secret. This
 * keeps the default recording contract test separate from the sealed round trip
 * below, which exercises the actual secret bytes. */
static byte holds_secret_unused(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg,
                                HirselCoreMainResult *out) {
    (void)ctx;
    assert(cfg->grants_len == 1);
    out->kind = 2;
    out->exit = 8;
    return 0;
}

// The same launch runs without a tape and confirms the live Secret source remains usable.
static void secret_tape(const char *path) {
    HirselCoreEntryRequirement grant = {11,0};
    View secret[1][3] = {{{(const byte *)"proof",5},{(const byte *)"file:proof.key",14},{(const byte *)"mac",3}}};
    HirselCoreOsConfig config = {.root_limit=65536, .parameters=&grant, .parameters_len=1,
        .secret_grants=secret, .secret_grants_len=1};
    byte revision[32] = {7}, build[32] = {42}, kept[24] = {0};
    int fd = open("proof.key",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(fd >= 0 && write(fd,"Jefe",4) == 4 && !close(fd));
#define CLEAR_SECRET_CONTROLS() \
    (unsetenv("HIRSEL_RECORD_MODE"), unsetenv("HIRSEL_RECORD_KEY"))
#undef REPLAY
#define REPLAY() hirsel_core_os_replay(&config,NULL,NULL,holds_secret,path,1,"secret",revision,build,NULL,NULL)
#define RECORD() hirsel_core_os_run_recording(&config,NULL,NULL,holds_secret,"secret",revision,build)

    /* The default remains source-free. It may capture a Secret-bearing program,
     * but a replayed Secret operation refuses when the source is absent. */
    CLEAR_SECRET_CONTROLS();
    assert(!unsetenv("HIRSEL_RECORD") && RECORD() == 8 && secret_runs == 1);
    assert(!setenv("HIRSEL_RECORD",path,1) && RECORD() == 8 && secret_runs == 2);
    assert(!unlink(path));
    assert(!setenv("HIRSEL_RECORD_MODE","none",1) && !setenv("HIRSEL_RECORD",path,1)
        && RECORD() == 8 && secret_runs == 3);
    assert(!rename("proof.key","original.key"));
    fd = open(path,O_RDONLY);
    assert(fd >= 0 && pread(fd,kept,24,0) == 24 && kept[20] == 36 && !close(fd));
    assert(!unsetenv("HIRSEL_RECORD"));
    assert(hirsel_core_os_replay(&config,NULL,NULL,holds_secret_unused,path,1,"secret",revision,build,NULL,NULL) == 0
        && secret_runs == 3);
    /* The same source-free tape must refuse the Secret operation when the
     * recorded program consumes the absent Secret. */
    word calls = hirsel_core_test_replay_provider_calls();
    expect_absent = true;
    assert(REPLAY() == 0 && secret_denials == 1 && secret_runs == 3);
    assert(hirsel_core_test_replay_provider_calls() == calls);
    expect_absent = false;
    assert(!unlink(path) && !rename("original.key","proof.key"));

    /* Explicit modes fail closed when their key contract is not met. The
     * recorded program must not run and a failed capture must not leave a tape behind. */
    assert(!setenv("HIRSEL_RECORD_MODE","sealed",1) && !unsetenv("HIRSEL_RECORD_KEY")
        && !setenv("HIRSEL_RECORD",path,1));
    assert(RECORD() != 8 && secret_runs == 3 && access(path,F_OK) != 0);
    assert(!setenv("HIRSEL_RECORD_MODE","unknown",1) && !setenv("HIRSEL_RECORD",path,1));
    assert(RECORD() != 8 && secret_runs == 3 && access(path,F_OK) != 0);

    /* Sealed capture requires a separate 32-byte key and round-trips the live
     * Secret. Neither the source bytes nor the key are present in the tape. */
    byte key[32];
    for (size_t i = 0; i < sizeof key; ++i) key[i] = (byte)(i + 1);
    fd = open("secret.key",O_CREAT|O_TRUNC|O_WRONLY,0600);
    assert(fd >= 0 && write(fd,key,sizeof key) == (ssize_t)sizeof key && !close(fd));
    assert(!setenv("HIRSEL_RECORD_MODE","sealed",1) && !setenv("HIRSEL_RECORD_KEY","secret.key",1)
        && !setenv("HIRSEL_RECORD",path,1));
    assert(RECORD() == 8 && secret_runs == 4 && !rename("proof.key","original.key"));
    fd = open(path,O_RDONLY);
    assert(fd >= 0 && pread(fd,kept,24,0) == 24 && kept[20] == 37 && !close(fd));
    size_t size = 0;
    fd = open(path,O_RDONLY);
    assert(fd >= 0 && (size = (size_t)lseek(fd,0,SEEK_END)) > 0);
    byte *bytes = malloc(size);
    assert(bytes && pread(fd,bytes,size,0) == (ssize_t)size && !close(fd));
    assert(!memmem(bytes,size,"Jefe",4) && !memmem(bytes,size,key,sizeof key));
    free(bytes);
    assert(!setenv("HIRSEL_RECORD_MODE","sealed",1) && !setenv("HIRSEL_RECORD_KEY","secret.key",1));
    assert(REPLAY() == 0 && secret_runs == 5);
    assert(!unsetenv("HIRSEL_RECORD_KEY"));
    assert(REPLAY() != 0 && secret_runs == 5);
    assert(!setenv("HIRSEL_RECORD_MODE","plaintext",1));
    assert(REPLAY() != 0 && secret_runs == 5);

    /* A wrong key or a damaged tape must not start the recorded program. */
    byte wrong[32];
    memset(wrong,0xa5,sizeof wrong);
    fd = open("wrong.key",O_CREAT|O_TRUNC|O_WRONLY,0600);
    assert(fd >= 0 && write(fd,wrong,sizeof wrong) == (ssize_t)sizeof wrong && !close(fd));
    assert(!setenv("HIRSEL_RECORD_KEY","wrong.key",1));
    assert(REPLAY() != 0 && secret_runs == 5);
    fd = open(path,O_RDWR);
    assert(fd >= 0 && (size = (size_t)lseek(fd,0,SEEK_END)) > 64);
    bytes = malloc(size);
    assert(bytes && pread(fd,bytes,size,0) == (ssize_t)size);
    // The last byte is covered by the final block checksum.
    byte saved = bytes[size - 1];
    bytes[size - 1] ^= 1;
    assert(pwrite(fd,bytes,size,0) == (ssize_t)size && !close(fd));
    assert(!setenv("HIRSEL_RECORD_KEY","secret.key",1));
    assert(REPLAY() != 0 && secret_runs == 5);
    bytes[size - 1] = saved;
    fd = open(path,O_WRONLY|O_TRUNC);
    assert(fd >= 0 && write(fd,bytes,size) == (ssize_t)size && !close(fd));
    free(bytes);
    assert(!setenv("HIRSEL_RECORD_KEY","secret.key",1));
    assert(REPLAY() == 0 && secret_runs == 6);
    assert(!unlink(path) && !rename("original.key","proof.key"));

    /* Plaintext is deliberately explicit for local development. */
    assert(!setenv("HIRSEL_RECORD_MODE","plaintext",1) && !unsetenv("HIRSEL_RECORD_KEY")
        && !setenv("HIRSEL_RECORD",path,1));
    assert(RECORD() == 8 && secret_runs == 7 && !unlink("proof.key"));
    fd = open(path,O_RDONLY);
    assert(fd >= 0 && (size = (size_t)lseek(fd,0,SEEK_END)) > 0);
    bytes = malloc(size);
    assert(bytes && pread(fd,bytes,size,0) == (ssize_t)size && !close(fd));
    assert(memmem(bytes,size,"Jefe",4));
    free(bytes);
    assert(!setenv("HIRSEL_RECORD_MODE","plaintext",1));
    assert(REPLAY() == 0 && secret_runs == 8);

    CLEAR_SECRET_CONTROLS();
    assert(!unlink(path) && !unlink("secret.key") && !unlink("wrong.key"));
#undef RECORD
#undef REPLAY
#undef CLEAR_SECRET_CONTROLS
}

typedef struct { word code, length, revision; byte id[4]; } Descriptor;
static Descriptor fails = {.length=4, .id={3,'b','a','d'}};
static byte cause_text[64 << 20];
static bool second_cause;

static byte raise_texts(HirselCoreContext *ctx, word *output, void *input) {
    (void)output;
    (void)input;
    hirsel_core_raise_string(ctx,1,cause_text,64980,0);
    if (second_cause) hirsel_core_raise_string(ctx,2,cause_text,sizeof cause_text,0);
    return 1;
}

static byte await_failure(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)ctx;
    const Provider *p = cfg->provider;
    word result = 0;
    HirselCoreHelperCall spawn = {&fails,8192,0,NULL,0};
    HirselCoreHostRequest r = {.operation=164, .handle=cfg->grants[0], .path=(const byte *)&spawn,
        .path_len=sizeof spawn, .buffer={(byte *)&result,0,8}};
    assert(p->wait(p->state,&r,1).kind == 0);
    Step step = p->issue(p->state,&r,1);
    assert(!step.kind);
    Outcome end = p->deliver(p->state,&r,step.outcome);
    assert(end.status == 1 && !r.buffer.len && !result);
    out->kind = 2;
    out->exit = 8;
    return 0;
}

/* A tape holds 65000 bytes of causes. The first text fits with six bytes left, fewer than the
 * second cause's header, so recording must fail without copying the second text. */
static void cause_tape(const char *path) {
    HirselCoreEntryRequirement grant = {9,0};
    HirselCoreOsConfig config = {.root_limit=65536, .grant_mask=1<<9, .parameters=&grant, .parameters_len=1};
    struct { byte (*bridge)(HirselCoreContext *, word *, void *); word adapter; HirselCoreValueLayout x, r; word crossing[10]; }
        row = {raise_texts,0,{16,8,16,0},{8,8,8,0},{16,0,0,16,0,8,0,0,0,8}};
    fails.code = (word)raise_texts - (word)&fails;
    word descriptors[] = {1,(word)&fails}, rows[] = {1,(word)&fails,(word)&row,0};
    byte revision[32] = {7}, build[32] = {42};
    int shown = dup(2), quiet = open("/dev/null",O_WRONLY);
    assert(shown >= 0 && quiet >= 0);
    for (int i = 0; i < 2; i++) {
        second_cause = i;
        assert(!setenv("HIRSEL_RECORD",path,1));
        assert(dup2(quiet,2) == 2);
        byte status = hirsel_core_os_run_recording_with_units(&config,NULL,NULL,await_failure,"causes",revision,build,
            descriptors,rows,false);
        assert(dup2(shown,2) == 2 && status == (i ? 103 : 8));
        assert(!unlink(path));
    }
    assert(!close(shown) && !close(quiet));
}

/* The compiler's `memory_point` without a free descriptor for /proc/self/statm. A system call on
 * the refused open's errno kills the child, and the point must say that the read failed. */
__asm__(".section .text.memory_point,\"ax\"\nmemory_point:\n"
        ".include \"../compiler/hirsel-compiler/native_heap.s\"\n.att_syntax\n.text\n");

static void unread_resident(void) {
    word *state = mmap((void *)0x3ff000,4096,3,MAP_PRIVATE|MAP_ANONYMOUS|MAP_FIXED_NOREPLACE,-1,0);
    word *page = mmap(NULL,4096,3,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);
    assert(state == (void *)0x3ff000 && page != MAP_FAILED);
    const int out = memfd_create("points",MFD_CLOEXEC);
    assert(out >= 0);
    page[256] = out;
    state[2272/8] = (word)page;
    state[2312/8] = 1;
    __asm__("movq %%fs:0, %0" : "=r"(state[2320/8]));
    struct sock_filter rows[] = {
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS,offsetof(struct seccomp_data,nr)),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,SYS_read,1,0),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,SYS_close,0,2),
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS,offsetof(struct seccomp_data,args)),
        BPF_JUMP(BPF_JMP|BPF_JSET|BPF_K,0x80000000,1,0),
        BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ALLOW),
        BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_KILL_PROCESS),
    };
    const struct sock_fprog filter = {sizeof rows/sizeof *rows,rows};
    for (int full=0; full<2; ++full) {
        const pid_t child = fork();
        assert(child >= 0);
        if (!child) {
            const struct rlimit none = {0,0};
            if ((full && setrlimit(RLIMIT_NOFILE,&none)) || prctl(PR_SET_NO_NEW_PRIVS,1,0,0,0)
                || prctl(PR_SET_SECCOMP,SECCOMP_MODE_FILTER,&filter)) _exit(1);
            const word words[3] = {(word)"point",5,1}, *given = words;
            __asm__ volatile("subq $128,%%rsp\n\tcall memory_point\n\taddq $128,%%rsp" : "+D"(given) : :
                             "rax","rbx","rcx","rdx","rsi","r8","r9","r10","r11","r12","r13","r14",
                             "r15","xmm0","cc","memory");
            _exit(0);
        }
        int status;
        word row[36] = {0};
        assert(waitpid(child,&status,0) == child && status == 0);
        assert(pread(out,row,sizeof row,full*sizeof row) == sizeof row);
        const int64_t got = (int64_t)row[26];
        assert(full ? got == -EMFILE : got > 0 && got <= 64);
    }
    assert(!close(out) && !munmap(page,4096) && !munmap(state,4096));
}

void core_checks(void) {
    unread_resident();
    puts("memory point without a descriptor passed");
    assert(hirsel_core_prof_runtime == 1 && hirsel_core_sim_world_runtime == 1 && hirsel_core_isa_level >= 2);
    assert(hirsel_embed_net_ops[1] && hirsel_embed_secret_ops[2] && hirsel_embed_exec_ops[0]);
    word id = hirsel_core_dest_id();
    assert(id && hirsel_core_dest_id() == id + 1);
    word reactor[128] = {0};
    assert(hirsel_core_reactor_now(reactor) > 0);
    Buffer arg = {(byte *)"arg",3,0};
    HirselCoreProcessConfig cfg = {.root_limit=65536, .args=&arg, .args_len=1};
    HirselCoreOsConfig os = {.root_limit=65536};
    assert(hirsel_core_run(&cfg, exercise) == 42);
    assert(hirsel_core_test_run_scripted(&cfg, local_entry, 0) == 42);
    word flows = 0;
    hirsel_core_test_flow_run(true, 4096, (word)&flows, local_flow);
    hirsel_core_test_flow_run_pool(2, 4096, (word)&flows, local_flow);
    assert(flows == 2);
    puts("process, containment, providers, flow and decode passed");
    embed(&os);
    embed_grants();
    puts("embed passed");
    tape("record.htb");
    tape_checksum_boundaries("args.htb");
    puts("record and replay passed");
    secret_tape("secret.htb");
    puts("Secret recording modes passed");
    cause_tape("causes.htb");
    puts("Cause recording bound passed");
    byte *flags = mmap(NULL,4096,3,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);
    assert(flags != MAP_FAILED && !setenv("HIRSEL_COVERAGE","flags.raw",1));
    hirsel_core_coverage_open(flags,16,NULL);
    flags[3] = 1;
    hirsel_core_coverage_outcome(0);
    int fd = open("flags.raw",O_RDONLY);
    byte header[4100];
    assert(fd >= 0 && read(fd,header,sizeof(header)) == sizeof(header));
    assert(!memcmp(header,"HIRSELCV",8) && header[36] == 1 && !memcmp(header+48,"NODE",4) && header[4099] == 1);
    assert(!close(fd) && !unlink("flags.raw") && !munmap(flags,4096));
    puts("coverage passed");
}
