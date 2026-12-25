#ifndef HIRSEL_RT_H
#define HIRSEL_RT_H
#ifdef HIRSEL_CORE_DIRECT_H
#error "the shell and the unified runtime define hirsel_core_exec_wait differently"
#endif
#include "hirsel_core_rt.h"
#include "../hirsel-rt-tls/native/pq.h"

void hirsel_core_mldsa65_keygen(const uint8_t seed[32], uint8_t pk[1952], uint8_t sk[4032]);
uint64_t hirsel_core_mldsa65_sign_ctx(const uint8_t sk[4032], const uint8_t rnd[32],
                                      const uint8_t *msg, uint64_t n, const uint8_t *ctx,
                                      uint64_t ctx_len, uint8_t sig[3309]);
uint64_t hirsel_core_mldsa65_verify_ctx(const uint8_t pk[1952], const uint8_t *msg, uint64_t n,
                                        const uint8_t *ctx, uint64_t ctx_len,
                                        const uint8_t *sig, uint64_t sig_len);

uint64_t hirsel_core_host_bind(uint64_t, const void *, uint64_t);
uint64_t hirsel_core_host_sys_listen(uint64_t, uint64_t);
uint64_t hirsel_core_host_sys_connect(uint64_t, const void *, uint64_t);
uint64_t hirsel_core_host_getsockname(uint64_t, void *, uint32_t *);
uint64_t hirsel_core_host_close(uint64_t);

void hirsel_core_coverage_open(void *, uint64_t, void *);
void hirsel_core_coverage_outcome(uint32_t);
extern uint8_t hirsel_core_isa_level, hirsel_core_prof_runtime, hirsel_core_sim_world_runtime;
extern void *hirsel_embed_net_ops[], *hirsel_embed_secret_ops[], *hirsel_embed_exec_ops[];

typedef struct { void *state; HirselCoreView plan, ops, input; uint64_t limits[9], key[4]; uint8_t execute; } hirsel_call;
typedef struct { HirselCoreView data; uint64_t align, charge, graph, parent, offset; } hirsel_block;
uint8_t hirsel_data_decode_admit(void *, uint64_t, HirselCorePair *);
uint8_t hirsel_data_decode_alloc(void *, uint64_t, uint64_t, void **);
void hirsel_data_decode_free(void *, void *, uint64_t, uint64_t);
uint8_t hirsel_data_decode_block(void *, hirsel_block *);
uint8_t __hirsel_decode_bound(HirselCoreContext *, HirselCoreBuffer *, HirselCoreBuffer *, uint64_t *, void *, uint64_t, void (*)(hirsel_call *, uint64_t *));

typedef struct { uint8_t *data; size_t cap, len; } HirselEmbedBuffer;
typedef struct {
    uint32_t size, abi;
    HirselCoreView fp, digest;
    uint64_t limit, credit;
    uint32_t timeout;
    HirselCoreView grants, bases, store, helper;
    void *inputs;
} HirselEmbedConfig;
typedef struct {
    uint64_t maximum;
    void *state;
    int (*dial)(void *, uint64_t, uint8_t *, uint64_t);
    int (*send)(void *, uint64_t, uint8_t *, uint64_t, HirselEmbedBuffer *, uint64_t);
    void (*close)(void *, uint64_t);
    void (*stop)(void *);
} HirselEmbedTransport;
int __hirsel_default_embed(void *, const HirselCoreOsConfig *, const HirselCoreView *, const HirselCoreSourceTable *, HirselCoreEntry, uint8_t *, uint64_t, uint8_t);
HirselCoreView hirsel_embed_v4_manifest(void);
int hirsel_embed_harness_manifest_fp(uint8_t *, uint64_t, uint8_t *);
int hirsel_embed_v4_start(HirselEmbedConfig *, uint64_t *, HirselEmbedBuffer *);
int hirsel_embed_v4_dial(uint64_t, HirselCoreView, uint64_t *, HirselCorePair *);
int hirsel_embed_v4_send(HirselCorePair, HirselCoreView);
int hirsel_embed_v4_wait(HirselCorePair, uint32_t, uint64_t, uint32_t, uint64_t *, uint32_t *);
int hirsel_embed_v4_recv(HirselCorePair, HirselEmbedBuffer *);
int hirsel_embed_v4_hangup(HirselCorePair);
int hirsel_embed_v4_stop(uint64_t, HirselEmbedBuffer *);
void hirsel_embed_harness_measure_fibers(uint32_t);
uint64_t hirsel_embed_harness_live_fibers(void);
int32_t hirsel_embed_archive_start(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, HirselCoreEntry, uint64_t);
int32_t hirsel_embed_gate_reads(uint64_t, uint64_t, uint32_t);
int32_t hirsel_embed_gate_pause_empty_recv(uint64_t, uint64_t);
int32_t hirsel_embed_gate_bytes(uint64_t, uint64_t, uint32_t, uint64_t);
int32_t hirsel_embed_gate_inject(uint64_t, uint64_t, uint64_t, uint64_t);

typedef struct {
    uint64_t compiler, input;
    uint8_t kind, digest[32];
    uint64_t recipe_bytes, closure_objects, object_bytes, decoded_bytes, members, edges, nesting;
} HirselCorePublicationRequest;
typedef struct {
    HirselCoreCompilerOperations grant;
    uint8_t compiler_id[32], checker_id[32];
    uint8_t (*verify)(HirselCoreContext *, const void *, void *);
} HirselCorePublicationGrant;
extern const uint64_t hirsel_core_os_compiler_table[2];
extern const HirselCorePublicationGrant __hirsel_publication_grant_v1;
bool __hirsel_compiler_bound_to_v1(HirselCoreContext *, uint64_t, uint64_t, const HirselCoreCompilerOperations *);
HirselCoreHostOutcome hirsel_core_compiler_verify_image(HirselCoreContext *, uint64_t, bool, const HirselCoreBuffer *);
HirselCoreHostOutcome hirsel_core_publication_receive(HirselCoreContext *, const HirselCorePublicationGrant *, const uint8_t *, const uint8_t *, const HirselCorePublicationRequest *, const HirselCoreBuffer *, uint64_t);

typedef struct {
    const void *descriptor;
    uint64_t limit, steps;
    const void *value;
    uint64_t length;
} HirselCoreHelperCall;

uint8_t hirsel_core_os_replay_pinned(const HirselCoreOsConfig *, const HirselCoreView *, const HirselCoreSourceTable *, HirselCoreEntry, const char *, const uint8_t [32], const char *, const uint8_t [32], const uint8_t [32], const uint64_t *, const uint64_t *);
uint64_t hirsel_core_test_replay_provider_calls(void);
uint8_t hirsel_core_os_run_foreign_with_sources(const HirselCoreOsConfig *, const HirselCoreView *, const HirselCoreSourceTable *, HirselCoreEntry, bool);
uint8_t hirsel_core_os_run_recording_with_units(const HirselCoreOsConfig *, const HirselCoreView *, const HirselCoreSourceTable *, HirselCoreEntry, const char *, const uint8_t [32], const uint8_t [32], void *, void *, bool);
uint8_t hirsel_core_os_run_sim_world(const HirselCoreOsConfig *, const HirselCoreView *, const HirselCoreSourceTable *, HirselCoreEntry, uint8_t, uint8_t, uint8_t);
uint64_t hirsel_core_secret_share(HirselCoreContext *, uint64_t);
void hirsel_core_secret_drop(HirselCoreContext *, uint64_t);

enum hirsel_crossing {
    HIRSEL_SEND=6, HIRSEL_RECEIVE=8, HIRSEL_CELL_WRITE=13, HIRSEL_CELL_READ=14,
    HIRSEL_CAS=36, HIRSEL_TIMER=37, HIRSEL_HANDOVER=34
};
typedef uint8_t (*HirselCoreWorker)(void *slot, uint64_t id, HirselCoreContext *ctx, void *data);
bool hirsel_core_workers(HirselCoreContext *, uint64_t tasks, uint64_t count, uint64_t byte_grant, HirselCoreWorker, void *);
HirselCoreHostOutcome hirsel_core_worker_event(void *, uint64_t tag, uint64_t object, uint64_t argument, uint64_t expected, const void *frame, uint64_t length);
bool hirsel_core_trace_digest(HirselCoreContext *, uint8_t *);
HirselCorePair hirsel_core_reserve_enter(HirselCoreContext *, uint64_t);
void hirsel_core_reserve_leave(HirselCoreContext *, uint64_t);
void __hirsel_settings_install(uint64_t);
void hirsel_core_test_flow_run(bool, uint64_t, uint64_t, void (*)(uint64_t, uint64_t));
void hirsel_core_test_flow_run_pool(uint64_t, uint64_t, uint64_t, void (*)(uint64_t, uint64_t));
void hirsel_core_law_reach_sites(uint64_t, uint64_t, uint64_t);
void hirsel_core_law_reach(uint64_t, uint8_t);
void hirsel_core_law_reach_loop(uint64_t, uint64_t);
void hirsel_core_law_witness(uint64_t, uint8_t, void *);
void hirsel_core_law_observe(void *, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
HirselCorePair hirsel_core_byte_grant(HirselCoreContext *, uint64_t);
uint64_t hirsel_core_ingress_right(HirselCoreContext *, uint64_t, uint64_t);
uint8_t hirsel_core_run_with_foreign(const HirselCoreProcessConfig *, HirselCoreEntry, bool);
uint8_t hirsel_core_test_run_last(const HirselCoreProcessConfig *, HirselCoreEntry);
uint8_t hirsel_core_test_run_scripted(const HirselCoreProcessConfig *, HirselCoreEntry, uint64_t);
void hirsel_core_test_io_sweep(void);
uint64_t hirsel_core_entry_sim_random(HirselCoreContext *, uint64_t);
uint64_t hirsel_core_entry_sim_net(HirselCoreContext *);
uint64_t hirsel_core_entry_sim_fs(HirselCoreContext *);
void hirsel_core_init_isa(void);

#ifdef __linux__
uint64_t hirsel_core_reactor_now(void *);
typedef struct {
    uint64_t token, result, committed, flags, data;
} hirsel_event;

uint64_t hirsel_core_reactor_bytes(uint64_t);
uint64_t hirsel_core_reactor_init(void *, uint64_t, uint64_t, uint64_t);
uint64_t hirsel_core_reactor_socket(uint64_t, uint64_t);
uint64_t hirsel_core_reactor_submit(void *, uint64_t, uint64_t, uint64_t, void *, uint64_t, uint64_t);
uint64_t hirsel_core_reactor_turn(void *, hirsel_event *, uint64_t, uint64_t);
uint64_t hirsel_core_reactor_stop(void *);
uint64_t hirsel_core_reactor_pending(void *);
uint64_t hirsel_core_reactor_destroy(void *);

typedef struct ht_connection ht_connection;
typedef struct { const uint8_t *p; size_t n; } ht_input;
typedef struct { uint8_t *p; size_t n; } ht_output;
typedef enum { HT_NEED_INPUT, HT_NEED_OUTPUT, HT_READY, HT_CLOSED, HT_ALERT, HT_ERROR } ht_status;
typedef struct {
    ht_status status;
    size_t consumed, produced, wire_produced;
    unsigned alert;
} ht_result;

ht_result hirsel_core_tls_advance(ht_connection *, ht_input, ht_output,
                                 ht_result (*drain)(ht_connection *, ht_output),
                                 ht_result (*handshake)(ht_connection *, ht_input, ht_output));

typedef struct {
    ht_connection *connection;
    uint64_t fd, token;
    ht_output rx, tx;
    uint64_t start, end, pending, sent, status, transferred;
    ht_result (*drain)(ht_connection *, ht_output);
    ht_result (*handshake)(ht_connection *, ht_input, ht_output);
    ht_result (*seal)(ht_connection *, ht_input, ht_output);
    ht_result (*open)(ht_connection *, ht_input, ht_output, ht_output);
} hirsel_tls_stream;

enum hirsel_tls_operation { HIRSEL_HANDSHAKE, HIRSEL_WRITE, HIRSEL_READ };
uint64_t hirsel_core_tls_pump(void *, hirsel_tls_stream *, uint64_t, ht_output, const hirsel_event *);

uint64_t hirsel_core_contained_pin(uint64_t, uint64_t);
void hirsel_core_contained_run(const uint64_t *, uint64_t *, uint64_t, uint64_t,
                               uint64_t, uint64_t, uint64_t);
uint64_t hirsel_core_exec_clone(void *, int *);
uint64_t hirsel_core_exec_wait(uint64_t, void *, uint64_t);
uint64_t hirsel_core_prof_open(void *, uint64_t, uint64_t, uint64_t, uint64_t,
                               uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
uint64_t hirsel_core_prof_control(void *, uint64_t);
uint64_t hirsel_core_prof_header(uint64_t, void *);
uint64_t hirsel_core_prof_drain(void *, uint64_t);
uint64_t hirsel_core_prof_close(void *);
#endif
#endif
