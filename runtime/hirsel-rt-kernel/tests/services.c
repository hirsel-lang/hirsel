#define _GNU_SOURCE
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef uintptr_t W;
typedef uint8_t B;
typedef struct { W value, error, written; B status, kind; } Result;
typedef struct { W data, len, cap; } Buffer;
typedef struct Cause { W data, len, cap, site; struct Cause *next; } Cause;
typedef B (*Entry)(W,W,B *);
extern Cause *hirsel_core_causes_take(W);
extern void hirsel_core_causes_drop(Cause *);
extern B hirsel_core_run(W *,Entry), hirsel_core_test_run_last(W *,Entry);
extern B hirsel_core_test_run_scripted(W *,Entry,W);
extern B hirsel_core_os_run_sim_world(W *,W,W,Entry,B,B,B);
extern B hirsel_core_os_run_recording_with_units(W *,W,W,Entry,W,W,W,W,W,bool);
extern W hirsel_core_entry_sim_clock(W,W,W), hirsel_core_entry_sim_random(W,W);
extern W hirsel_core_entry_sim_fs(W), hirsel_core_entry_sim_net(W);
extern W hirsel_core_entry_sim_telemetry(W,W);
extern W hirsel_core_front_session(W,W), hirsel_core_lifecycle_session(W,W);
extern W hirsel_core_ingress_right(W,W,W), hirsel_core_seat_right(W,W,W,W);
extern W hirsel_core_startup_scratch(W,W);
extern void hirsel_core_launch_target(W,Buffer *);
extern bool hirsel_core_describe_emit(W,Buffer *);
extern Result hirsel_core_provide_exec(W,W,W), hirsel_core_provide_net(W,W,W);
extern Result hirsel_core_provide_stdout(W,W,W,W), hirsel_core_provide_stderr(W,W,W,W);
extern Result hirsel_core_port_next(W,W,W), hirsel_core_call_word(W,W,W,W);
extern Result hirsel_core_call_secret(W,W,W,W), hirsel_core_call_payload(W,W,W,Buffer *,W);
extern Result hirsel_core_call_payload_prefix(W,W,W,W,Buffer *,W);
extern Result hirsel_core_port_fill(W,W,W,Buffer *,W), hirsel_core_udp_fill_packets(W,W,W,Buffer *,W);
extern Result hirsel_core_port_reply(W,W,W,W,W,W,W,W,W,W,W);
extern void hirsel_core_law_observe(W,W,W,W,W,W,W), hirsel_core_law_witness(W,B,W);
extern void hirsel_core_law_reach_sites(W,W,W), hirsel_core_law_reach(W,B), hirsel_core_law_reach_loop(W,W);
extern void hirsel_core_test_io_sweep(void);
extern void hirsel_core_test_flow_run(bool,W,W,void (*)(W,W));
extern void hirsel_core_test_flow_run_pool(W,W,W,void (*)(W,W));
extern B hirsel_core_flow(W,W,B,W,W *,W);
extern void hirsel_core_flow_drop(W);

static W runs, emitted;
static B simple(W ctx,W cfg,B *out) {
    assert(ctx && cfg);
    ++runs;
    out[0] = 2;
    out[1] = 32;
    return 0;
}
static bool describe(W user,W data,W len) {
    assert(user == 81 && len == 3 && !memcmp((void *)data,"abc",3));
    ++emitted;
    return true;
}
static void flow(W ctx,W state) {
    W out[4];
    assert(!hirsel_core_flow(ctx,0,0,0,out,0) && out[1]);
    hirsel_core_flow_drop(out[1]);
    ++*(W *)state;
}

static void ports(W ctx) {
    Result exec = hirsel_core_provide_exec(ctx,1,0);
    Result net = hirsel_core_provide_net(ctx,1,0);
    assert(exec.value && net.value && net.written != exec.written);
    // Seed a pending provider request using the Cell and RequestRow C layouts.
    typedef struct { W next, id, fields[9], data, len, dst, room, written, reply, secret; } Row;
    typedef struct { W next, family, lock, reserved[4], closed, id, hand, kind, a, b, boot, length; Row *pending, *held; } Cell;
    Cell *port = (Cell *)((W *)ctx)[42];
    W reply[7] = {0};
    B output[8] = {0}, payload[8] = {0};
    Row row = {.fields={31}, .data=(W)"abc", .len=3, .dst=(W)output, .room=3, .reply=(W)reply, .secret=53};
    assert(port->hand == net.written && !port->pending && !port->held);
    port->pending = &row;
    W id = hirsel_core_port_next(ctx,net.written,0).value;
    assert(id && hirsel_core_call_word(ctx,id,0,0).value == 31);
    assert(hirsel_core_call_secret(ctx,id,0,0).value == 53);
    Buffer b = {(W)payload,0,8};
    assert(hirsel_core_call_payload_prefix(ctx,id,0,2,&b,0).value == 1 && b.len == 2);
    assert(!hirsel_core_call_payload(ctx,id,0,&b,0).status && !memcmp(payload,"ababc",5));
    assert(hirsel_core_port_fill(ctx,exec.written,id,&b,0).status && !row.written);
    assert(hirsel_core_udp_fill_packets(ctx,net.written,id,&b,0).status && !output[0]);
    assert(hirsel_core_port_fill(ctx,net.written,id,&b,0).value == 3 && !memcmp(output,"aba",3));
    assert(!hirsel_core_port_reply(ctx,net.written,id,1,2,3,4,5,6,7,0).status);
    assert(reply[0] == 1 && reply[6] == 7 && !port->held && hirsel_core_call_word(ctx,id,0,0).status);
    // The wrong port, the unfit buffer and the finished call each leave their cause.
    Cause *causes = hirsel_core_causes_take(ctx);
    W refused = 0;
    for (Cause *c = causes; c; c = c->next) ++refused;
    assert(refused == 3);
    hirsel_core_causes_drop(causes);
    assert(hirsel_core_provide_stdout(ctx,1,16,0).value && hirsel_core_provide_stderr(ctx,1,16,0).value);
}

static B exercise(W ctx,W cfg,B *out) {
    ports(ctx);
    assert(hirsel_core_entry_sim_clock(ctx,1,2) && hirsel_core_entry_sim_random(ctx,3));
    assert(hirsel_core_entry_sim_fs(ctx) && hirsel_core_entry_sim_net(ctx));
    assert(hirsel_core_entry_sim_telemetry(ctx,7)==7);
    assert(!hirsel_core_front_session(ctx,1) && !hirsel_core_lifecycle_session(ctx,1));
    assert(!hirsel_core_ingress_right(ctx,1,1) && !hirsel_core_seat_right(ctx,1,1,1));
    assert(!hirsel_core_startup_scratch(ctx,1));
    Buffer b = {1,1,1};
    hirsel_core_launch_target(ctx,&b);
    assert(!b.data && !b.len && !b.cap);
    b = (Buffer){(W)"abc",3,0};
    assert(hirsel_core_describe_emit(ctx,&b));
    hirsel_core_law_observe(ctx,0,0,0,0,0,0);
    hirsel_core_law_observe(ctx,7,0,0,(W)&b,0,0);
    hirsel_core_law_witness((W)&b,1,ctx);
    hirsel_core_law_observe(ctx,7,3,0,0,0,0);
    hirsel_core_law_observe(ctx,3,0,0,0,0,0);
    return simple(ctx,cfg,out);
}

void service_tests(void) {
    // The launcher configuration ends with its core count, at word 38.
    W cfg[32] = {65536}, input[39] = {65536}, flows = 0;
    cfg[6] = 81;
    cfg[17] = (W)describe;
    assert(!setenv("HIRSEL_LAWS","1",1));
    hirsel_core_law_reach_sites((W)"ab",2,2);
    hirsel_core_law_reach(0,0);
    hirsel_core_law_reach_loop(1,7);
    hirsel_core_test_io_sweep();
    assert(hirsel_core_run(cfg,exercise)==32 && emitted==1);
    assert(hirsel_core_test_run_last(cfg,simple)==32);
    assert(hirsel_core_test_run_scripted(cfg,simple,37)==32);
    // A descriptor index without its spawn table is refused before either is read.
    assert(hirsel_core_os_run_recording_with_units(input,0,0,simple,0,0,0,1,0,false)==103);
    assert(hirsel_core_os_run_sim_world(input,0,0,simple,0,1,0)==103 && runs==3);
    assert(hirsel_core_os_run_sim_world(input,0,0,simple,0,0,0)==32 && runs==4);
    hirsel_core_test_flow_run(true,4096,(W)&flows,flow);
    hirsel_core_test_flow_run_pool(2,4096,(W)&flows,flow);
    assert(flows==2);
}
