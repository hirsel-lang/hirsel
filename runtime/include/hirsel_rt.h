#ifndef HIRSEL_RT_H
#define HIRSEL_RT_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "../hirsel-rt-tls/native/pq.h"

// Pure ML-DSA-65. Fixed, disjoint spans. Use a fresh 32-byte seed for keygen.
// Pass a fresh 32-byte rnd for hedged signing or all zeros for deterministic
// signing. Use only a trusted expanded sk. Caller erases seed, rnd and sk.
// Sign and verify return 1 for success, 0 for refusal (including ctx_len > 255).
void hirsel_core_mldsa65_keygen(const uint8_t seed[32], uint8_t pk[1952], uint8_t sk[4032]);
uint64_t hirsel_core_mldsa65_sign_ctx(const uint8_t sk[4032], const uint8_t rnd[32],
                                      const uint8_t *msg, uint64_t n, const uint8_t *ctx,
                                      uint64_t ctx_len, uint8_t sig[3309]);
uint64_t hirsel_core_mldsa65_verify_ctx(const uint8_t pk[1952], const uint8_t *msg, uint64_t n,
                                        const uint8_t *ctx, uint64_t ctx_len,
                                        const uint8_t *sig, uint64_t sig_len);

uint64_t hirsel_core_xxh3_short(const uint8_t *, uint64_t);
void hirsel_core_xxh3_stripes(uint64_t *, const uint8_t *, const uint8_t *, uint64_t);
void hirsel_core_xxh3_blocks(uint64_t *, const uint8_t *, const uint8_t *, uint64_t);
void hirsel_core_sha256_blocks(uint32_t *, const uint8_t *, uint64_t);
void hirsel_core_zero_bytes(uint8_t *, uint8_t *, uint64_t);
int8_t hirsel_core_compare_bytes(const uint8_t *, uint64_t, const uint8_t *, uint64_t);
uint32_t hirsel_core_crc32(uint32_t, const uint8_t *, uint64_t);
uint8_t hirsel_core_crc32_work(void *, uint32_t *, const uint8_t *, uint64_t, uint64_t);
uint8_t hirsel_core_sha256_blocks_work(void *, uint32_t *, const uint8_t *, uint64_t, uint64_t);
uint32_t hirsel_core_crc32c(uint32_t, const uint8_t *, uint64_t);

uint64_t hirsel_core_host_bind(uint64_t, const void *, uint64_t);
uint64_t hirsel_core_host_sys_listen(uint64_t, uint64_t);
uint64_t hirsel_core_host_sys_connect(uint64_t, const void *, uint64_t);
uint64_t hirsel_core_host_getsockname(uint64_t, void *, uint32_t *);
uint64_t hirsel_core_host_close(uint64_t);

typedef struct { uint64_t a, b; } hirsel_pair;
typedef struct { uint8_t *data; uint64_t len; } hirsel_view;
typedef struct { uint8_t *data; uint64_t len, cap; } hirsel_buffer;
typedef struct { uint8_t *data; uint64_t cap, len; } hirsel_output;
typedef struct { uint64_t value, error, written; uint8_t status, kind; } hirsel_outcome;
typedef uint8_t (*hirsel_entry)(void *, uint64_t *, uint8_t *);
uint8_t hirsel_core_run(uint64_t *, hirsel_entry);
uint64_t hirsel_core_dest_id(void);
uint64_t hirsel_core_args_len(void *, uint64_t);
hirsel_buffer *hirsel_core_args_get(void *, uint64_t, uint64_t);
hirsel_outcome hirsel_core_provide_process(void *, uint64_t);
hirsel_outcome hirsel_core_process_trigger(void *, uint64_t, uint64_t);
hirsel_outcome hirsel_core_provide_dir(void *, uint64_t, uint64_t);
hirsel_outcome hirsel_core_port_next(void *, uint64_t, uint64_t);
hirsel_outcome hirsel_core_provide_clock(void *, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_clock_advance_to(void *, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_clock_set_wall(void *, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_host_clock(void *, uint8_t, uint64_t, uint64_t, uint8_t, uint64_t);
hirsel_pair hirsel_core_contain_enter(void *, void *, uint64_t, uint64_t, uint64_t, uint64_t);
void hirsel_core_contain_leave(void *, uint64_t);
uint8_t hirsel_core_flow(void *, void *, uint8_t, uint64_t *, uint64_t *, uint64_t);
void hirsel_core_free(void *, uint64_t);

void hirsel_core_coverage_open(void *, uint64_t, void *);
void hirsel_core_coverage_outcome(uint32_t);
extern uint8_t hirsel_core_isa_level, hirsel_core_prof_runtime, hirsel_core_sim_world_runtime;
extern void *hirsel_embed_net_ops[], *hirsel_embed_secret_ops[], *hirsel_embed_exec_ops[];

typedef struct { void *state; hirsel_view plan, ops, input; uint64_t limits[9], key[4]; uint8_t execute; } hirsel_call;
typedef struct { hirsel_view data; uint64_t align, charge, graph, parent, offset; } hirsel_block;
uint8_t hirsel_data_decode_admit(void *, uint64_t, hirsel_pair *);
uint8_t hirsel_data_decode_alloc(void *, uint64_t, uint64_t, void **);
void hirsel_data_decode_free(void *, void *, uint64_t, uint64_t);
uint8_t hirsel_data_decode_block(void *, hirsel_block *);
uint8_t __hirsel_decode_bound(void *, hirsel_buffer *, hirsel_buffer *, uint64_t *, void *, uint64_t, void (*)(hirsel_call *, uint64_t *));

typedef struct {
    uint32_t size, abi;
    hirsel_view fp, digest;
    uint64_t limit, credit;
    uint32_t timeout;
    hirsel_view grants, bases, store, helper;
    void *inputs;
} hirsel_config;
typedef struct {
    uint64_t maximum;
    void *state;
    int (*dial)(void *, uint64_t, uint8_t *, uint64_t);
    int (*send)(void *, uint64_t, uint8_t *, uint64_t, hirsel_output *, uint64_t);
    void (*close)(void *, uint64_t);
    void (*stop)(void *);
} hirsel_transport;
int __hirsel_default_embed(void *, uint64_t *, void *, void *, hirsel_entry, uint8_t *, uint64_t, uint8_t);
hirsel_view hirsel_embed_v4_manifest(void);
int hirsel_embed_harness_manifest_fp(uint8_t *, uint64_t, uint8_t *);
int hirsel_embed_v4_start(hirsel_config *, uint64_t *, hirsel_output *);
int hirsel_embed_v4_dial(uint64_t, hirsel_view, uint64_t *, hirsel_pair *);
int hirsel_embed_v4_send(hirsel_pair, hirsel_view);
int hirsel_embed_v4_wait(hirsel_pair, uint32_t, uint64_t, uint32_t, uint64_t *, uint32_t *);
int hirsel_embed_v4_recv(hirsel_pair, hirsel_output *);
int hirsel_embed_v4_hangup(hirsel_pair);
int hirsel_embed_v4_stop(uint64_t, hirsel_output *);

typedef struct {
    const void *table;
    uint8_t source_pin[32], guest_pin[32];
} hirsel_compiler_ops;
typedef struct {
    uint64_t compiler, input;
    uint8_t kind, digest[32];
    uint64_t recipe_bytes, closure_objects, object_bytes, decoded_bytes, members, edges, nesting;
} hirsel_publication_request;
typedef struct {
    hirsel_compiler_ops grant;
    uint8_t compiler_id[32], checker_id[32];
    uint8_t (*verify)(void *, const void *, void *);
} hirsel_publication_grant;
extern const uint64_t hirsel_core_os_compiler_table[2];
extern const hirsel_publication_grant __hirsel_publication_grant_v1;
bool __hirsel_compiler_bound_to_v1(void *, uint64_t, uint64_t, const hirsel_compiler_ops *);
typedef struct { hirsel_outcome outcome; uint64_t inode; } hirsel_stat_outcome;

/* OsConfig and Requirement follow the native linker layout. Zero unused
 * fields. The launcher owns these rows for the duration of a run. */
typedef struct { uint8_t kind; uint64_t index; } hirsel_requirement;
typedef struct {
    uint8_t dir, family;
    uint64_t hi, lo;
    uint8_t bits, reach;
    uint16_t first, last;
    const uint8_t *patterns;
    uint64_t patterns_len;
    uint8_t trust, roots[32];
} hirsel_net_rule;
typedef struct {
    uint64_t root_limit;
    const hirsel_view *args;
    uint64_t args_len;
    const hirsel_view *directories;
    uint64_t directories_len, grant_mask;
    int32_t stdout_fd, stderr_fd;
    const hirsel_requirement *parameters;
    uint64_t parameters_len;
    const hirsel_net_rule *net_rules;
    uint64_t net_rules_len;
    hirsel_view target;
    const void *directory_ops, *process_ops, *socket_activation;
    const hirsel_view (*secret_grants)[3];
    uint64_t secret_grants_len;
    const uint64_t *sources;
    hirsel_view env_patterns;
    const void *env_ops, *exec_bindings;
    uint64_t exec_bindings_len;
    const void *exec_ops;
    const hirsel_view (*cred_grants)[3];
    uint64_t cred_grants_len;
    const uint8_t *revision;
    uint64_t place;
    const hirsel_compiler_ops *compiler_ops;
    const void *stdin_secret_ops, *cred_ops, *loaders, *places_ops, *place_ops;
    uint64_t workers;
    const uint8_t *foreign_pins;
    uint64_t foreign_pins_len, cores;
} hirsel_os_config;

uint8_t hirsel_core_os_run_recording(const hirsel_os_config *, void *, void *, hirsel_entry, char *, uint8_t *, uint8_t *);
uint8_t hirsel_core_os_replay(const hirsel_os_config *, void *, void *, hirsel_entry, const char *, uint64_t, char *, uint8_t *, uint8_t *, void *, void *);
/* The trusted SHA-256 pin covers the complete sealed tape, including provider replies. */
uint8_t hirsel_core_os_replay_pinned(const hirsel_os_config *, void *, void *, hirsel_entry, const char *, const uint8_t *, char *, uint8_t *, uint8_t *, void *, void *);
uint64_t hirsel_core_test_replay_provider_calls(void);
typedef struct { uint64_t kind; hirsel_outcome outcome; uint64_t deadline; } hirsel_step;
typedef struct {
    void *state;
    hirsel_pair (*wait)(void *,void *,uint64_t);
    hirsel_step (*issue)(void *,void *,uint64_t);
    hirsel_step (*resume)(void *,void *,uint64_t);
    hirsel_outcome (*abort)(void *,void *,uint64_t,uint8_t);
    hirsel_outcome (*deliver)(void *,void *,hirsel_outcome);
} hirsel_provider;

typedef struct { uint64_t value, error, written; uint8_t status, family; uint64_t hi, lo; uint16_t port; } hirsel_address_outcome;
typedef struct { uint64_t pointer, requested, available; } hirsel_admission;
typedef struct {
    uint8_t op, mode;
    uint64_t handle;
    const void *data;
    uint64_t size;
    void *buf;
    uint64_t len, cap, site;
} hirsel_request;
typedef struct {
    const void *descriptor;
    uint64_t limit, steps;
    const void *value;
    uint64_t length;
} hirsel_helper_call;

uint8_t hirsel_core_os_run(const hirsel_os_config *, void *, hirsel_entry);
extern const uintptr_t hirsel_core_os_directory_ops[];
uint8_t hirsel_core_os_run_foreign_with_sources(const hirsel_os_config *, void *, void *, hirsel_entry, bool);
uint8_t hirsel_core_os_run_recording_with_units(const hirsel_os_config *, void *, void *, hirsel_entry, char *, uint8_t *, uint8_t *, void *, void *, bool);
hirsel_outcome hirsel_core_host_io(void *, uint8_t, uint64_t, hirsel_buffer *, uint8_t, uint64_t);
hirsel_address_outcome hirsel_core_host_listen(void *, uint64_t, uint8_t, uint64_t, uint64_t, uint16_t, uint16_t, uint64_t);
hirsel_outcome hirsel_core_secret_wrap(void *, uint64_t, uint64_t, hirsel_buffer *, uint64_t);
hirsel_outcome hirsel_core_env_get(void *, uint64_t, const hirsel_buffer *, uint64_t);
hirsel_outcome hirsel_core_env_name(void *, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_env_len(void *, uint64_t, uint64_t);
uint64_t hirsel_core_secret_share(void *, uint64_t);
void hirsel_core_secret_drop(void *, uint64_t);
hirsel_outcome hirsel_core_secret_hmac_sha256(void *, uint64_t, const hirsel_buffer *, uint8_t *, uint64_t);
hirsel_outcome hirsel_core_secret_verify_hmac_sha256(void *, uint64_t, const hirsel_buffer *, const hirsel_buffer *, uint64_t);
hirsel_outcome hirsel_core_secret_derive_hmac_sha256(void *, uint64_t, const hirsel_buffer *, const hirsel_buffer *, const hirsel_buffer *, uint64_t);
hirsel_outcome hirsel_core_secret_derive_digest(void *, uint64_t, uint32_t, const hirsel_buffer *, uint32_t, const hirsel_buffer *, const hirsel_buffer *, uint64_t);
hirsel_outcome hirsel_core_compiler_verify_image(void *, uint64_t, bool, const hirsel_buffer *);
/* Authenticates the installed grant and root recipe digest. Closure admission is separate. */
hirsel_outcome hirsel_core_publication_receive(void *, const hirsel_publication_grant *, const uint8_t *, const uint8_t *, const hirsel_publication_request *, const hirsel_buffer *, uint64_t);
hirsel_outcome hirsel_core_net_permits_connect(void *, uint64_t, uint8_t, uint64_t, uint64_t, uint16_t, uint64_t);
hirsel_outcome hirsel_core_host_connect(void *, uint64_t, uint8_t, uint64_t, uint64_t, uint16_t, uint8_t, uint64_t, uint64_t, uint64_t);
void hirsel_core_socket_drop(void *, uint64_t);
hirsel_outcome hirsel_core_host_udp_open(void *, uint64_t, bool, const uint64_t *, uint64_t);
hirsel_address_outcome hirsel_core_host_udp_bind(void *, uint64_t, uint8_t, uint64_t, uint64_t, uint16_t, const uint64_t *, uint64_t);
hirsel_outcome hirsel_core_host_udp_send(void *, uint64_t, const hirsel_buffer *, const hirsel_buffer *, uint8_t, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_host_listen_unix(void *, uint64_t, const hirsel_buffer *, const hirsel_buffer *, uint16_t, uint64_t);
hirsel_outcome hirsel_core_host_connect_unix(void *, uint64_t, const hirsel_buffer *, const hirsel_buffer *, uint8_t, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_host_bind_datagram(void *, uint64_t, const hirsel_buffer *, const hirsel_buffer *, uint64_t);
hirsel_outcome hirsel_core_host_open_datagram(void *, uint64_t, uint64_t);
hirsel_outcome hirsel_core_host_send_to(void *, uint64_t, const hirsel_buffer *, const hirsel_buffer *, const hirsel_buffer *, uint8_t, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_host_send_datagram(void *, uint64_t, const hirsel_buffer *, uint8_t, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_host_recv_datagram(void *, uint64_t, hirsel_buffer *, uint8_t, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_host_connect_datagram(void *, uint64_t, const hirsel_buffer *, const hirsel_buffer *, uint64_t);
hirsel_outcome hirsel_core_host_op(void *, uint8_t, uint64_t, hirsel_buffer *, uint8_t, uint64_t);
hirsel_outcome hirsel_core_host_dir_entry(void *, uint8_t, uint64_t, const hirsel_buffer *, hirsel_buffer *, uint64_t);
hirsel_outcome hirsel_core_host_rename(void *, uint64_t, hirsel_buffer *, hirsel_buffer *, uint64_t);
hirsel_outcome hirsel_core_host_rename_dir(void *, uint64_t, hirsel_buffer *, hirsel_buffer *, uint64_t);
hirsel_stat_outcome hirsel_core_host_stat(void *, uint8_t, uint64_t, hirsel_buffer *, uint8_t, uint64_t);
enum hirsel_crossing {
    HIRSEL_SEND=6, HIRSEL_RECEIVE=8, HIRSEL_CELL_WRITE=13, HIRSEL_CELL_READ=14,
    HIRSEL_CAS=36, HIRSEL_TIMER=37, HIRSEL_HANDOVER=34
};
/* A worker slot is exclusive to its callback. Events return the observed
 * word (old word for CAS) and the linearization sequence in written. */
typedef uint8_t (*hirsel_worker)(void *slot, uint64_t id, void *ctx, void *data);
bool hirsel_core_workers(void *, uint64_t tasks, uint64_t count, uint64_t byte_grant, hirsel_worker, void *);
hirsel_outcome hirsel_core_worker_event(void *, uint64_t tag, uint64_t object, uint64_t argument, uint64_t expected, const void *frame, uint64_t length);
bool hirsel_core_trace_digest(void *, uint8_t *);
hirsel_admission hirsel_core_limit_enter(void *, uint64_t);
void hirsel_core_limit_exit(void *);
bool hirsel_core_step_enter_at(void *, void *, uint64_t, uint64_t);
void hirsel_core_step_leave(void *);
hirsel_pair hirsel_core_reserve_enter(void *, uint64_t);
void hirsel_core_reserve_leave(void *, uint64_t);
void hirsel_core_isolate_leave(void *);
void __hirsel_settings_install(uint64_t);
void hirsel_embed_harness_measure_fibers(uint32_t);
uint64_t hirsel_embed_harness_live_fibers(void);
int32_t hirsel_embed_archive_start(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, hirsel_entry, uint64_t);
int32_t hirsel_embed_gate_reads(uint64_t, uint64_t, uint32_t);
int32_t hirsel_embed_gate_pause_empty_recv(uint64_t, uint64_t);
int32_t hirsel_embed_gate_bytes(uint64_t, uint64_t, uint32_t, uint64_t);
int32_t hirsel_embed_gate_inject(uint64_t, uint64_t, uint64_t, uint64_t);
void hirsel_core_flow_drop(uint64_t);
void hirsel_core_test_flow_run(bool, uint64_t, uint64_t, void (*)(uint64_t, uint64_t));
void hirsel_core_test_flow_run_pool(uint64_t, uint64_t, uint64_t, void (*)(uint64_t, uint64_t));
void hirsel_core_law_reach_sites(uint64_t, uint64_t, uint64_t);
void hirsel_core_law_reach(uint64_t, uint8_t);
void hirsel_core_law_reach_loop(uint64_t, uint64_t);
void hirsel_core_law_witness(uint64_t, uint8_t, void *);
void hirsel_core_law_observe(void *, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
void hirsel_core_test_db_teardown_register(uint64_t);
uint8_t hirsel_core_test_db_teardown(void *, uint64_t, uint64_t);
hirsel_pair hirsel_core_byte_grant(void *, uint64_t);
void hirsel_core_main_error(void *, uint64_t, uint64_t, uint64_t, uint64_t);
uint64_t hirsel_core_ingress_right(void *, uint64_t, uint64_t);
uint64_t hirsel_core_seat_right(void *, uint64_t, uint64_t, uint64_t);
uint64_t hirsel_core_front_session(void *, uint64_t);
uint64_t hirsel_core_lifecycle_session(void *, uint64_t);
uint64_t hirsel_core_startup_scratch(void *, uint64_t);
bool hirsel_core_serving_admit(void *, uint64_t, const uint64_t *, const void *, uint64_t, uint64_t);
uint8_t hirsel_core_place_enter(void *, uint8_t *, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
uint8_t hirsel_core_place_leave(void *);
uint64_t hirsel_core_serving_entry(void *, uint64_t);
void hirsel_core_serving_fields(void *, uint64_t, uint64_t);
uint8_t hirsel_core_installed_bindings(void *, void *, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
void hirsel_core_launch_target(void *, uint64_t);
bool hirsel_core_describe_emit(void *, uint64_t);
uint8_t hirsel_core_run_with_foreign(uint64_t, hirsel_entry, bool);
uint8_t hirsel_core_test_run_last(uint64_t, hirsel_entry);
uint8_t hirsel_core_test_run_scripted(uint64_t, hirsel_entry, uint64_t);
void hirsel_core_test_io_sweep(void);
hirsel_outcome hirsel_core_provide_random(void *, uint64_t, uint64_t);
hirsel_outcome hirsel_core_provide_random_tape(void *, uint64_t, uint64_t);
uint64_t hirsel_core_entry_sim_clock(void *, uint64_t, uint64_t);
uint64_t hirsel_core_entry_sim_random(void *, uint64_t);
uint64_t hirsel_core_entry_sim_telemetry(void *, uint64_t);
uint64_t hirsel_core_entry_sim_net(void *);
uint64_t hirsel_core_entry_sim_fs(void *);
hirsel_outcome hirsel_core_clock_idle(void *, uint64_t, uint64_t);
hirsel_outcome hirsel_core_clock_idle_armed(void *, uint64_t, uint64_t);
hirsel_outcome hirsel_core_clock_advance_to_with_boot(void *, uint64_t, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_provide_net(void *, uint64_t, uint64_t);
hirsel_outcome hirsel_core_provide_exec(void *, uint64_t, uint64_t);
hirsel_outcome hirsel_core_provide_stdout(void *, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_provide_stderr(void *, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_call_word(void *, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_call_secret(void *, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_call_payload_prefix(void *, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_call_payload(void *, uint64_t, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_port_fill(void *, uint64_t, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_port_reply(void *, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
hirsel_outcome hirsel_core_udp_fill_packets(void *, uint64_t, uint64_t, uint64_t, uint64_t);
uint8_t hirsel_core_os_run_sim_world(const hirsel_os_config *, void *, void *, hirsel_entry, uint8_t, uint8_t, uint8_t);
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
/* Zero the counters at creation. Supply distinct, pinned rx/tx storage.
   Start with NULL, then pass the matching event with the same operation and
   plaintext span while the return is 1. Zero completes with transferred bytes.
   Treat any negative errno as fatal. Writes borrow the plaintext read-only. */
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
