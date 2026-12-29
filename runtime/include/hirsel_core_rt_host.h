#ifndef HIRSEL_CORE_PROCESS_H
#define HIRSEL_CORE_PROCESS_H
#include "hirsel_core_rt.h"
/* Provider operations: Open 0, Read 1, Write 2, Close 3, TryLock 4, Unlock 5,
   Mkdir 6, Mkdtemp 7, Remove 8, RemoveTree 9, WallMs 10, MonoNs 11,
   Stdout 12, Stderr 13, Rename 14, SleepUntil 15, Sync 16, SyncDir 17, Random 18,
   Connect 19, Listen 20, Accept 21, SendPair 26, RecvBounded 27,
   Stops 29, NextStop 30, EndBy 31.
   ReadAt 37, WriteAt 38, Resolve 40, OpenDir 43, Entries 44, NextEntries 45,
   Stat 46, StatFile 47, CloseEntries 48, SleepUntilWall 77, RecvReady 78, Mkstemp 119, ZeroExtension 124,
   RenameDir 214, DirWindowsBacked 215.
   DirWindowsBacked takes a granted Dir and returns its Boolean in value.
   BootNs 184 returns suspend-inclusive elapsed nanoseconds under Clock.
   ThreadCpuNs 190 returns calling-thread CPU nanoseconds under Clock.
   Entries takes an optional path (path_len 0 means the grant root).
   Positioned requests carry an eight-byte little-endian
   offset in path and the original open mode in mode.
   Open modes: Read 0, Write 1, Append 2, CreateNew 3, ReadWrite 4,
   Durable 5, Direct 6, ReadDevice 7, WriteExisting 8. */
typedef struct { uint8_t tag; uint32_t code; } HirselCoreIoError;
/* IoError: 0 success, 1 NotFound, 2 Denied, 3 Exists, 4 Closed, 5 Other(code).
   Network outcomes use 1 Denied, 2 Refused, 3 Unreachable, 4 InUse, 5 Reset,
   6 TimedOut, 7 Aborted, 8 Other(code). */
typedef struct { uint8_t *data; size_t len, capacity; } HirselCoreBuffer;
typedef struct { uint64_t value, status; } HirselCorePair;
typedef struct {
    uint8_t operation, mode;
    uint64_t handle;
    const uint8_t *path;
    size_t path_len;
    HirselCoreBuffer buffer;
    uint64_t site;
} HirselCoreHostRequest;
typedef struct {
    uint64_t value;
    HirselCoreIoError error;
    uint64_t written;
    uint8_t status, kind;
} HirselCoreHostOutcome;
/* Four-state provider ABI (C cancelled at entry, W waiting, I issued, D delivered).
   Wait kind: 0 Ready, 1 Until(deadline_ns), 2 Park. Step kind: 0 Done, 1 Pending
   (deadline_ns 0 is none). Deadlines are host CLOCK_MONOTONIC nanoseconds. abort why:
   1 Cancel, 2 Deadline. All five callbacks are required: hirsel_core_run refuses a
   provider with a NULL one ("run stop: Provider", status 102) before main. wait,
   resume and abort are called by the scheduler at the moment of a wake, outside any
   task, and must not block; issue and deliver run in the task; deliver runs exactly
   once per operation that reaches D. */
typedef struct { uint8_t kind; uint64_t deadline_ns; } HirselCoreWait;
typedef struct { uint8_t kind; HirselCoreHostOutcome outcome; uint64_t deadline_ns; } HirselCoreStep;
typedef struct {
    void *state;
    HirselCoreWait (*wait)(void *, HirselCoreHostRequest *, uint64_t);
    HirselCoreStep (*issue)(void *, HirselCoreHostRequest *, uint64_t);
    HirselCoreStep (*resume)(void *, HirselCoreHostRequest *, uint64_t);
    HirselCoreHostOutcome (*abort)(void *, HirselCoreHostRequest *, uint64_t, uint8_t);
    HirselCoreHostOutcome (*deliver)(void *, HirselCoreHostRequest *, HirselCoreHostOutcome);
} HirselCoreProvider;
/* Readies the Park or Pending operation `token` (unique per operation in the
   process). Any thread, task or callback may call it; the operation's scheduler
   re-runs wait or resume at its next turn, before any task is popped. Readies that
   arrive together are one wake; an unknown or finished token is ignored; a ready
   that arrives before the operation parks applies at its next park. */
void hirsel_core_ready(uint64_t token);
/* FORM #50: outcome layout value@0, error.tag@8, error.code@12, written@16,
   status@24 (failure convention 3c242a8a), kind@25. Stat returns size in value,
   signed modification nanoseconds in written, and the file kind in kind. The
   provider appends the inode to the request buffer as eight little-endian bytes.
   error 0 succeeds; 1..5 are IoError
   case + 1. Clock rows ignore status and use value; waiting rows can fail with
   Cancelled. Mkdtemp, Mkstemp, positioned I/O and NextEntries can also fail with Bounds.
   Read, ReadAt, Mkdtemp, Mkstemp and NextEntries can update operand.len; data and
   capacity never change. Capacity 0 borrows storage (even if len > 0).
   No row admits or grows/frees carrier storage. Null operand for no operand.
   94 RemoveEmptyDir returns value 1 when removed and 0 when not empty.
   Call hirsel_core_host_stat for Stat and StatFile. */
HirselCoreHostOutcome hirsel_core_host_op(HirselCoreContext *, uint8_t op, uint64_t handle, HirselCoreBuffer *operand, uint8_t mode, uint64_t site);
/* Live only. 14 Rename, 95 RenameNew and 214 RenameDir take two paths of one or more
   components. 95 refuses an existing target in one syscall without replacing it.
   214 follows no link in them and refuses an existing target. 173 ZeroAt takes an open
   file, a byte offset in place of name and a length in place of data. 178 WriteBehind
   takes the same operands, starts writeback of that range, waits for the bytes before
   it, and makes nothing durable.
   81 OpenRegular, 82 ClassifyExecutable, 83 ReadLink,
   84 CreateExecutable, 85 CreateLink. Name is one component, NULL for 82. For 81 it is a
   path of one or more components, none of which may be a symlink.
   Data is an append destination for 83, a borrowed target for 85, NULL otherwise.
   83 returns NoSpace (tag 6) without appending a prefix. A mode failure after
   exclusive creation sets written to 1. Restrict creates a local designation.
   90 CreateMode and 91 SetMode take the mode, at most 0777, in place of data.
   92 SetTimes takes a name and [access tag, ns, modified tag, ns]. Tags 0 leave, 1 now, 2 exact.
   93 HardLink takes the source name and [destination Dir, destination name pointer].
   96 DirVolume takes a Dir, NULL name and a 3-word buffer [total_bytes, available_bytes, flags]
   where flags bit 0 is read_only and bit 1 is no_exec. Denied without ReadVolume (512).
   97 MkdirMode takes a relative path and the exact mode through 03777 in place of
   data. Requires SetMode. Existing names return Exists without a mode change.
   100 HostName takes an append buffer in name. 101 ProcessRuns takes a scalar process
   ID in name. Both require ReadHostProcesses (1024) and take NULL data.
   102 MapFile, 103 MappedRead and 104 AdviseMap take a file, its absolute offset in place
   of name, and [length, third]. Third is 0, the append buffer, or 0 normal, 1 random,
   2 sequential, 3 will need. Other(0x40000005) means no map is possible for this file and
   Other(0x40000006) that the file no longer reaches the end of the read. */
HirselCoreHostOutcome hirsel_core_host_dir_entry(HirselCoreContext *, uint8_t op, uint64_t handle, const HirselCoreBuffer *name, HirselCoreBuffer *data, uint64_t site);
HirselCoreHostOutcome hirsel_core_host_dir_restrict(HirselCoreContext *, uint64_t dir, uint64_t subset, uint64_t site);
/* Live only. The physical working directory relative to dir, as raw components
   separated by NUL. The value is the length needed, 0 for dir itself. Nothing is
   written when it exceeds cap. Denied without DiscoverCwd (16), or when the
   working directory is not verifiably dir or below it. */
HirselCoreHostOutcome hirsel_core_host_dir_cwd_relative(HirselCoreContext *, uint64_t dir, uint8_t *buf, uint64_t cap, uint64_t site);
/* 99 ProcessId takes a Process and no operand. */
HirselCoreHostOutcome hirsel_core_host_io(HirselCoreContext *, uint8_t op, uint64_t handle, HirselCoreBuffer *operand, uint8_t mode, uint64_t site);
HirselCoreHostOutcome hirsel_core_host_clock(HirselCoreContext *, uint8_t op, uint64_t handle, HirselCoreBuffer *operand, uint8_t mode, uint64_t site);
typedef struct { HirselCoreHostOutcome outcome; uint64_t inode; } HirselCoreStatOutcome;
HirselCoreStatOutcome hirsel_core_host_stat(HirselCoreContext *, uint8_t op, uint64_t handle, HirselCoreBuffer *operand, uint8_t mode, uint64_t site);
/* Live only. 37 ReadAt appends to operand, 38 WriteAt writes it. Neither moves the file cursor.
   A write reports its bytes in written, not value. */
HirselCoreHostOutcome hirsel_core_host_at(HirselCoreContext *, uint8_t op, uint64_t handle, uint64_t at, HirselCoreBuffer *operand, uint64_t site);
/* Shared sets: receive from a channel into a set. */
HirselCoreHostOutcome hirsel_core_host_shared_receive(HirselCoreContext *, HirselCoreChannel *, uint64_t note, uint64_t site);
HirselCoreHostOutcome hirsel_core_host_sleep_until(HirselCoreContext *, uint64_t handle, uint64_t deadline_ns, uint64_t site);
HirselCoreHostOutcome hirsel_core_host_wait_until(HirselCoreContext *, uint64_t handle, uint64_t deadline_ns, uint64_t site);
HirselCoreHostOutcome hirsel_core_host_sleep_until_wall(HirselCoreContext *, uint64_t handle, uint64_t wall_ms, uint64_t site);
/* HostFile (FORM #47): u64 provider handle; no cell, grant or charge.
   No public fields or inline offsets. OPEN returns it in
   Outcome.value; file operations use its retained issuing provider. CLOSE
   consumes it even on error/cancellation. A key cannot escape its run. */
typedef uint64_t HirselCoreHostFile;
/* Drop consumes a live file or listing key once, with no admission or cancellation;
   ignores close errors (MEM-24), never retries close. Remaining files close
   before grants at normal/failure exit; run stops skip cleanup (_exit closes
   descriptors). OS calls retain the guarded foreign-call stack rule. */
void hirsel_core_hostfile_drop(HirselCoreContext *, HirselCoreHostFile);
typedef struct { const uint8_t *data; size_t len; } HirselCoreView;
typedef struct {
    const HirselCoreView *names;
    size_t len;
    uint64_t (*resolve)(HirselCoreView);
} HirselCoreLoaderGrants;
/* One typed call through a reference bound to a namespace generation, birth and entry.
   `start` 0 needs a running Place and 1 may wake it. The input is borrowed, the reply goes
   to the empty output carrier and the value is the call status. */
HirselCoreHostOutcome hirsel_core_places_call(HirselCoreContext *, uint64_t ref,
    const HirselCoreView *input, uint32_t start, uint32_t timeout_ms,
    HirselCoreBuffer *output, uint64_t site);
/* One creation, inspection, removal or administration request on a namespace generation.
   The value is the answer's tag and the output its payload. */
HirselCoreHostOutcome hirsel_core_places_manage(HirselCoreContext *, uint64_t places,
    const HirselCoreView *input, HirselCoreBuffer *output, uint64_t site);
/* text/text_len: PROG-3's text of a non-Exit error, set by hirsel_core_main_error
   before the result is cleaned; the run prints and frees it. */
typedef struct { uint8_t kind, exit; uint8_t *text; size_t text_len; } HirselCoreMainResult;
typedef struct { uint8_t kind; uint64_t task, object, value; } HirselCoreEvent;
/* CONC-10 event kinds, one number each: hirsel_core_layout::event, which a runtime
   test compares with this table. */
enum {
    HIRSEL_CORE_EVENT_SPAWN=0, HIRSEL_CORE_EVENT_END=1, HIRSEL_CORE_EVENT_CANCEL=2,
    HIRSEL_CORE_EVENT_CANCELLED=3, HIRSEL_CORE_EVENT_JOIN=4, HIRSEL_CORE_EVENT_PUBLISH=5,
    HIRSEL_CORE_EVENT_RECEIVE=6, HIRSEL_CORE_EVENT_TRY_SEND=7, HIRSEL_CORE_EVENT_SENDERS=8,
    HIRSEL_CORE_EVENT_CLOSE=9, HIRSEL_CORE_EVENT_ARC_NEW=10, HIRSEL_CORE_EVENT_ARC_SHARE=11,
    HIRSEL_CORE_EVENT_ARC_RELEASE=12, HIRSEL_CORE_EVENT_ARC_UNWRAP=13,
    HIRSEL_CORE_EVENT_REFUND=14,
    HIRSEL_CORE_EVENT_CHECK_CANCEL=16, HIRSEL_CORE_EVENT_CAPACITY=17,
    HIRSEL_CORE_EVENT_LATEST_PUBLISH=18, HIRSEL_CORE_EVENT_LATEST_READ=19,
    HIRSEL_CORE_EVENT_TRY_RECEIVE=20, HIRSEL_CORE_EVENT_STEP_SLICE=21
};
typedef struct {
    void *state;
    void (*event)(void *, HirselCoreEvent);
    size_t reserved;
} HirselCoreSchedulerProvider;
typedef struct { uint8_t kind; const HirselCoreProvider *provider; uint64_t handle; bool terminal; } HirselCoreEntryGrant;
typedef struct { uint8_t kind; size_t index; } HirselCoreEntryRequirement;
/* Grant kinds: Dir 0, Net 1, Clock 2, Random 3, Stdout 4, Stderr 5,
   Stdin 6, Env 7, Process 8, Tasks 9, Args 10. Capability/Args operands
   are plain u64 provider handles, eight physical/logical bytes in FORM.
   For Net, EntryGrant.handle designates a pinned HirselCoreNetRules list;
   OsConfig copies its explicit rules into that immutable run-owned grant. */
typedef struct HirselCoreProcessConfig {
    uint64_t root_limit;
    const HirselCoreBuffer *args;
    size_t args_len;
    const uint64_t *grants;
    size_t grants_len;
    const HirselCoreProvider *provider;
    void *state;
    void (*diagnostic)(void *, const uint8_t *, size_t);
    HirselCoreView (*describe)(void *, const HirselCoreCause *);
    HirselCoreSchedulerProvider scheduler;
    int32_t stop_fd; /* zero selects inherited stderr */
    const HirselCoreEntryGrant *capabilities;
    size_t capabilities_len;
    void (*close_grants)(void *); /* after main cleanup; admits nothing, cannot fail */
    const void *launch; /* immutable hirsel_core_ids::launch::Metadata, pinned for the run */
    bool (*describe_output)(void *, const uint8_t *, size_t);
} HirselCoreProcessConfig;
typedef uint8_t (*HirselCoreEntry)(HirselCoreContext *, const HirselCoreProcessConfig *, HirselCoreMainResult *);
uint8_t hirsel_core_run(const HirselCoreProcessConfig *, HirselCoreEntry);
void hirsel_core_main_error(HirselCoreContext *, const uint8_t *value, const uint8_t *program,
                            size_t len, HirselCoreMainResult *);
uint64_t hirsel_core_args_len(const HirselCoreContext *, uint64_t args);
void hirsel_core_launch_target(const HirselCoreContext *, HirselCoreBuffer *output);
/* Zero refuses. Each startup field is consumed independently. */
uint64_t hirsel_core_front_session(HirselCoreContext *, uint64_t entry);
uint64_t hirsel_core_lifecycle_session(HirselCoreContext *, uint64_t entry);
uint64_t hirsel_core_startup_scratch(HirselCoreContext *, uint64_t entry);
/* Native startup admits one hosted start on the root, before its entry runs. The rights are
   the lifecycle stream, scratch Dir and Front stream handles. The fields stay borrowed. */
bool hirsel_core_serving_admit(HirselCoreContext *, uint64_t entry, const uint64_t rights[3],
                               const uint8_t *fields, uint64_t len, uint64_t allowance);
/* The generated entry. The factory byte is 1 when an admitted start should call its factory. */
uint8_t hirsel_core_place_enter(HirselCoreContext *, uint8_t *factory, uintptr_t activate,
                                uint64_t size, uint64_t align, uint64_t fact, uint64_t release);
uint8_t hirsel_core_place_leave(HirselCoreContext *);
uint64_t hirsel_core_serving_entry(const HirselCoreContext *, uint64_t role);
void hirsel_core_serving_fields(const HirselCoreContext *, HirselCoreBuffer *, uint64_t entry);
uint8_t hirsel_core_installed_bindings(HirselCoreContext *, void *, uint64_t entry, uintptr_t transfer,
                                       uint64_t, uint64_t, uint64_t, uint64_t);
/* PACK-17. A shape is the table type's four words, then size, alignment and release entry.
   The runtime takes the table's bytes either way, and releases them itself if it fails. */
HirselCorePair hirsel_core_adopt_bindings(HirselCoreContext *, uintptr_t table, const uint64_t shape[7]);
void hirsel_core_release_bindings(HirselCoreContext *, uint64_t handle);
uint64_t hirsel_core_seat_right(HirselCoreContext *, uint64_t index, uint64_t role, uint64_t entry);
bool hirsel_core_describe_emit(const HirselCoreContext *, const HirselCoreBuffer *);
/* Null means None; otherwise one pinned capacity-0 String carrier per argument,
   borrowed until the run ends. The caller never frees it or its bytes. */
const HirselCoreBuffer *hirsel_core_args_get(const HirselCoreContext *, uint64_t args, uint64_t index);
uint8_t hirsel_core_check_cancel(HirselCoreContext *, uint64_t site);
/* Constructor fills cfg.grants[i] in main parameter order from requirements.
   Main takes one uint64_t per parameter. entry_grant returns zero when missing.
   Args uses the same u64 operand convention; args_len/get also take context. */
uint64_t hirsel_core_entry_grant(const HirselCoreProcessConfig *, uint8_t kind, size_t index);
/* NET-6/12/15/18 configuration. Tagged union (88 bytes, kind@0):
   - HirselCoreNetIpRule: CONNECT(0), LISTEN(1), UDP_BIND(6), UDP_SEND(7).
   - HirselCoreNetUnixRule: UNIX(4), UNIX_ROOT(5) (launch input only); text holds
     concatenated label (label_len bytes) and path.
   - HirselCoreNetTlsRule: TLS(2), TLS_CLIENT(8, trust always ROOTS).
   - HirselCoreNetResolveRule: RESOLVE(3). */
enum {
    HIRSEL_CORE_NET_CONNECT = 0,
    HIRSEL_CORE_NET_LISTEN = 1,
    HIRSEL_CORE_NET_TLS = 2,
    HIRSEL_CORE_NET_RESOLVE = 3,
    HIRSEL_CORE_NET_UNIX = 4,
    HIRSEL_CORE_NET_UNIX_ROOT = 5,
    HIRSEL_CORE_NET_UDP_BIND = 6,
    HIRSEL_CORE_NET_UDP_SEND = 7,
    HIRSEL_CORE_NET_TLS_CLIENT = 8
};
enum { HIRSEL_CORE_NET_V4 = 0, HIRSEL_CORE_NET_V6 = 1 };
typedef struct {
    uint8_t family, bits, _reserved[6];
    uint64_t hi, lo;
} HirselCoreCidr;
enum {
    HIRSEL_CORE_NET_UNIX_CONNECT = 0,
    HIRSEL_CORE_NET_UNIX_LISTEN = 1,
    HIRSEL_CORE_NET_UNIX_BIND = 2,
    HIRSEL_CORE_NET_UNIX_SEND = 3
};
enum { HIRSEL_CORE_NET_TLS_SYSTEM = 0, HIRSEL_CORE_NET_TLS_ROOTS = 1 };
typedef struct {
    uint8_t kind, family, _reserved0[6];
    uint64_t hi, lo;
    uint8_t bits, _reserved;
    uint16_t first, last;
    uint16_t _reserved1;
    const HirselCoreCidr *exclusions;
    size_t count;
    uint8_t _reserved2[40];
} HirselCoreNetIpRule;
typedef struct {
    uint8_t kind, direction, _reserved0[6];
    size_t label_len;
    uint8_t _reserved1[16];
    const uint8_t *text;
    size_t text_len;
    uint8_t _reserved2[40];
} HirselCoreNetUnixRule;
typedef struct {
    uint8_t kind, _reserved0[25];
    uint16_t first, last;
    uint8_t _reserved1[2];
    const uint8_t *patterns;
    size_t patterns_len;
    uint8_t trust, roots[32], _reserved2[7];
} HirselCoreNetTlsRule;
typedef struct {
    uint8_t kind, _reserved0[31];
    const uint8_t *patterns;
    size_t patterns_len;
    uint8_t _reserved1[40];
} HirselCoreNetResolveRule;
typedef union {
    uint8_t kind;
    HirselCoreNetIpRule ip;
    HirselCoreNetUnixRule unix_rule;
    HirselCoreNetTlsRule tls;
    HirselCoreNetResolveRule resolve;
} HirselCoreNetRule;
#if UINTPTR_MAX == UINT64_MAX
_Static_assert(sizeof(HirselCoreNetRule) == 88, "HirselCoreNetRule size");
_Static_assert(sizeof(HirselCoreNetIpRule) == 88, "HirselCoreNetIpRule size");
_Static_assert(sizeof(HirselCoreNetUnixRule) == 88, "HirselCoreNetUnixRule size");
_Static_assert(sizeof(HirselCoreNetTlsRule) == 88, "HirselCoreNetTlsRule size");
_Static_assert(sizeof(HirselCoreNetResolveRule) == 88, "HirselCoreNetResolveRule size");
_Static_assert(offsetof(HirselCoreNetIpRule, hi) == 8, "HirselCoreNetIpRule.hi");
_Static_assert(offsetof(HirselCoreNetIpRule, lo) == 16, "HirselCoreNetIpRule.lo");
_Static_assert(offsetof(HirselCoreNetIpRule, bits) == 24, "HirselCoreNetIpRule.bits");
_Static_assert(offsetof(HirselCoreNetIpRule, exclusions) == 32 && sizeof(HirselCoreCidr) == 24, "Net exclusions");
_Static_assert(offsetof(HirselCoreNetIpRule, first) == 26, "HirselCoreNetIpRule.first");
_Static_assert(offsetof(HirselCoreNetIpRule, last) == 28, "HirselCoreNetIpRule.last");
_Static_assert(offsetof(HirselCoreNetUnixRule, direction) == 1, "HirselCoreNetUnixRule.direction");
_Static_assert(offsetof(HirselCoreNetUnixRule, label_len) == 8, "HirselCoreNetUnixRule.label_len");
_Static_assert(offsetof(HirselCoreNetUnixRule, text) == 32, "HirselCoreNetUnixRule.text");
_Static_assert(offsetof(HirselCoreNetUnixRule, text_len) == 40, "HirselCoreNetUnixRule.text_len");
_Static_assert(offsetof(HirselCoreNetTlsRule, first) == 26, "HirselCoreNetTlsRule.first");
_Static_assert(offsetof(HirselCoreNetTlsRule, last) == 28, "HirselCoreNetTlsRule.last");
_Static_assert(offsetof(HirselCoreNetTlsRule, patterns) == 32, "HirselCoreNetTlsRule.patterns");
_Static_assert(offsetof(HirselCoreNetTlsRule, patterns_len) == 40, "HirselCoreNetTlsRule.patterns_len");
_Static_assert(offsetof(HirselCoreNetTlsRule, trust) == 48, "HirselCoreNetTlsRule.trust");
_Static_assert(offsetof(HirselCoreNetTlsRule, roots) == 49, "HirselCoreNetTlsRule.roots");
_Static_assert(offsetof(HirselCoreNetResolveRule, patterns) == 32, "HirselCoreNetResolveRule.patterns");
_Static_assert(offsetof(HirselCoreNetResolveRule, patterns_len) == 40, "HirselCoreNetResolveRule.patterns_len");
#endif
typedef struct { const HirselCoreNetRule *data; size_t len; } HirselCoreNetRules;
typedef struct HirselCoreDirectoryOperations HirselCoreDirectoryOperations;
extern const HirselCoreDirectoryOperations hirsel_core_os_directory_ops;
typedef struct HirselCoreProcessOperations HirselCoreProcessOperations;
extern const HirselCoreProcessOperations hirsel_core_os_process_ops;
typedef struct HirselCoreSocketActivation HirselCoreSocketActivation;
extern const HirselCoreSocketActivation hirsel_core_os_socket_activation;
typedef struct HirselCoreCredOperations HirselCoreCredOperations;
extern const HirselCoreCredOperations hirsel_core_os_cred_ops;
typedef struct HirselCoreEnvOperations HirselCoreEnvOperations;
extern const HirselCoreEnvOperations hirsel_core_os_env_ops;
typedef struct HirselCoreCompilerOperations {
    const void *table;
    uint8_t source_pin[32], guest_pin[32];
} HirselCoreCompilerOperations;
extern const HirselCoreCompilerOperations hirsel_core_os_compiler_ops;
typedef struct HirselCoreStdinSecretOperations HirselCoreStdinSecretOperations;
extern const HirselCoreStdinSecretOperations hirsel_core_os_stdin_secret_ops;
typedef struct HirselCorePlacesOperations HirselCorePlacesOperations;
extern const HirselCorePlacesOperations hirsel_core_os_places_ops;
typedef struct HirselCorePlaceOperations HirselCorePlaceOperations;
extern const HirselCorePlaceOperations hirsel_core_os_place_ops;
typedef struct {
    uint64_t root_limit;
    const HirselCoreView *args;
    size_t args_len;
    const HirselCoreView *directories;
    size_t directories_len;
    uint64_t grant_mask; /* bit k grants kind k, 1..9; Dirs use explicit paths */
    int32_t stdout_fd, stderr_fd;
    const HirselCoreEntryRequirement *parameters;
    size_t parameters_len;
    const HirselCoreNetRule *net_rules;
    size_t net_rules_len;
    HirselCoreView target;
    /* Set to &hirsel_core_os_directory_ops for a sourced launch with directories. */
    const HirselCoreDirectoryOperations *directory_ops;
    /* Set to &hirsel_core_os_process_ops for a sourced launch with Process. */
    const HirselCoreProcessOperations *process_ops;
    /* Set to &hirsel_core_os_socket_activation for a sourced launch with Net. */
    const HirselCoreSocketActivation *socket_activation;
    const HirselCoreView (*secret_grants)[3]; /* parameter, source label, patterns */
    size_t secret_grants_len;
    /* Null, or a row count followed by the source rows that locate faults. */
    const uint64_t *sources;
    HirselCoreView env_patterns;
    /* Set to &hirsel_core_os_env_ops for a sourced launch with Env. */
    const HirselCoreEnvOperations *env_ops;
    const void *exec_bindings;
    size_t exec_bindings_len;
    const void *exec_ops;
    const HirselCoreView (*cred_grants)[3];
    size_t cred_grants_len;
    const uint8_t (*revision)[32];
    /* Nonzero when the program reaches the runner package (place-only launch words). */
    uint64_t place;
    /* Set to &hirsel_core_os_compiler_ops for a sourced launch with Compiler. */
    const HirselCoreCompilerOperations *compiler_ops;
    /* Set to &hirsel_core_os_stdin_secret_ops for a live secret-input launch. */
    const HirselCoreStdinSecretOperations *stdin_secret_ops;
    /* Set to &hirsel_core_os_cred_ops for a launch with Cred grants. */
    const HirselCoreCredOperations *cred_ops;
    const HirselCoreLoaderGrants *loaders;
    /* Set to &hirsel_core_os_places_ops for a launch with Places or Seed. */
    const HirselCorePlacesOperations *places_ops;
    /* Set to &hirsel_core_os_place_ops exactly when place is nonzero. */
    const HirselCorePlaceOperations *place_ops;
    /* Configured build.workers count, or 0 when omitted to derive max(1, C - P). */
    uint64_t workers;
    /* Reached native foreign interfaces' thread declarations (0 Any, 1 Own, 2 Initial). */
    const uint8_t *foreign_pins;
    size_t foreign_pins_len;
    uint64_t cores; /* zero if ungranted, otherwise the Cores count plus one */
} HirselCoreOsConfig;
/* Named OS entry. parameter_names has one borrowed UTF-8 view per requirement.
   First Dir requires one successful confined openat2 probe before main; no Dir
   never probes. Setup refusal: status 103 and exactly one "not started: " stderr
   line naming the parameter.
   No syscall probe or extra work is added to an open operation. */
#define HIRSEL_CORE_NOT_STARTED 103
uint8_t hirsel_core_os_run(const HirselCoreOsConfig *, const HirselCoreView *parameter_names, HirselCoreEntry);
#include "hirsel_core_rt_sites.h"

/* Resolve appends Ip elements (tag@0, payload@2, stride 18). The result
   counts appended elements; the request buffer counts elements rather than bytes. */
HirselCoreHostOutcome hirsel_core_host_resolve(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, HirselCoreBuffer *, uint8_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_net_narrow_resolve(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint64_t);
#define HIRSEL_CORE_CRED_FETCH 80
HirselCoreHostOutcome hirsel_core_cred_fetch(HirselCoreContext *, uint64_t, HirselCoreBuffer *, HirselCoreBuffer *, uint8_t, uint64_t, uint64_t, uint64_t);
/* Until is lowered to kind (0 Never, 1 At), Clock capability, absolute ns.
   Listen/accept append normalized address scalars. Split has no replay point. */
typedef struct {
    uint64_t value;
    HirselCoreIoError error;
    uint64_t written;
    uint8_t status, family;
    uint64_t hi, lo;
    uint16_t port;
} HirselCoreAddressOutcome;
HirselCoreHostOutcome hirsel_core_host_connect(HirselCoreContext *, uint64_t, uint8_t, uint64_t, uint64_t, uint16_t, uint8_t, uint64_t, uint64_t, uint64_t);
HirselCoreAddressOutcome hirsel_core_net_local_addr(HirselCoreContext *, uint64_t, uint64_t);
HirselCoreAddressOutcome hirsel_core_net_peer_addr(HirselCoreContext *, uint64_t, uint64_t);
HirselCoreAddressOutcome hirsel_core_host_listen(HirselCoreContext *, uint64_t, uint8_t, uint64_t, uint64_t, uint16_t, uint16_t, uint64_t);
HirselCoreAddressOutcome hirsel_core_host_accept(HirselCoreContext *, uint64_t, uint8_t, uint64_t, uint64_t, uint64_t);
/* Unix-socket and datagram adapters: context, handle, operands, site. */
HirselCoreHostOutcome hirsel_core_host_connect_unix(HirselCoreContext *, uint64_t, const HirselCoreBuffer *root, const HirselCoreBuffer *path, uint8_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_host_listen_unix(HirselCoreContext *, uint64_t, const HirselCoreBuffer *root, const HirselCoreBuffer *path, uint16_t backlog, uint64_t);
HirselCoreHostOutcome hirsel_core_host_accept_unix(HirselCoreContext *, uint64_t, uint8_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_host_open_datagram(HirselCoreContext *, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_host_bind_datagram(HirselCoreContext *, uint64_t, const HirselCoreBuffer *root, const HirselCoreBuffer *path, uint64_t);
HirselCoreHostOutcome hirsel_core_host_connect_datagram(HirselCoreContext *, uint64_t, const HirselCoreBuffer *root, const HirselCoreBuffer *path, uint64_t);
HirselCoreHostOutcome hirsel_core_host_send_datagram(HirselCoreContext *, uint64_t, const HirselCoreBuffer *bytes, uint8_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_host_send_to(HirselCoreContext *, uint64_t, const HirselCoreBuffer *root, const HirselCoreBuffer *path, const HirselCoreBuffer *bytes, uint8_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_host_recv_datagram(HirselCoreContext *, uint64_t, HirselCoreBuffer *bytes, uint8_t, uint64_t, uint64_t, uint64_t);
/* UDP: open/bind/bind_group pass packed 32-byte UdpOptionsAbi (`const uint64_t *opts`). */
HirselCoreHostOutcome hirsel_core_host_udp_open(HirselCoreContext *, uint64_t net, bool v6, const uint64_t *opts, uint64_t);
HirselCoreAddressOutcome hirsel_core_host_udp_bind(HirselCoreContext *, uint64_t net, uint8_t, uint64_t, uint64_t, uint16_t, const uint64_t *opts, uint64_t);
HirselCoreAddressOutcome hirsel_core_host_udp_bind_group(HirselCoreContext *, uint64_t net, uint8_t, uint64_t, uint64_t, uint16_t, const uint64_t *opts, uint16_t members, uint32_t steer, HirselCoreBuffer *out, uint64_t);
HirselCoreAddressOutcome hirsel_core_host_udp_local_addr(HirselCoreContext *, uint64_t key, uint64_t);
HirselCoreHostOutcome hirsel_core_host_udp_recv(HirselCoreContext *, uint64_t key, HirselCoreBuffer *bytes, HirselCoreBuffer *packets, uint8_t, uint64_t, uint64_t, uint64_t);
/* UDP try-receive: drains queued datagrams without waiting (Ok(0) when none). */
HirselCoreHostOutcome hirsel_core_host_udp_try_recv(HirselCoreContext *, uint64_t key, HirselCoreBuffer *bytes, HirselCoreBuffer *packets, uint64_t);
HirselCoreHostOutcome hirsel_core_host_udp_send(HirselCoreContext *, uint64_t key, const HirselCoreBuffer *bytes, const HirselCoreBuffer *packets, uint8_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_udp_fill_packets(HirselCoreContext *, uint64_t served_key, uint64_t call_key, const HirselCoreBuffer *packets, uint64_t);
/* RECV_BOUNDED (27): max_receive clips the request buffer's writable spare
   capacity. The caller's carrier publishes only the delivered length. */
HirselCoreHostOutcome hirsel_core_host_recv_bounded(HirselCoreContext *, uint64_t, HirselCoreBuffer *, uint64_t max_receive, uint8_t, uint64_t, uint64_t, uint64_t);
/* RECV_READY (78): no buffer. Completes with status 0 once the read half's
   next receive has bytes, end of stream or an error to report, and consumes
   none of them; TimedOut (6) at the deadline. A provider may complete it
   early (the following receive then waits). Issue and delivery pass the
   replay point as RECV_BOUNDED's do. */
HirselCoreHostOutcome hirsel_core_host_recv_ready(HirselCoreContext *, uint64_t, uint8_t, uint64_t, uint64_t, uint64_t);
/* STDIN_KEY (217) takes Stdin and an empty buffer of at least 32 bytes.
   Mode 0 passes the buffer, mode 1 passes [buffer, clock, deadline].
   Success writes 32 bytes padded with zeros and returns the key length in
   value. Errors 1..6 are NotTerminal, Busy, Eof, Aborted, TimedOut and
   Other, with the host code in the high word. */
/* CODE (218) reaches the module pool of a task shell, and the mode selects the call. */
/* STDIN_SECRET (182): one echo-off terminal line, sealed by the host under
   the policy in the String carrier. Outcome.value is the Secret's
   designation. Errors: 1 NotTerminal, 2 Busy, 3 Empty, 4 TooLong, 5 Eof,
   6 TimedOut, 7 Aborted, 8 Other(errno), 9 the policy (code 1 Invalid, code 2
   Capacity with value requested and written available). */
HirselCoreHostOutcome hirsel_core_stdin_read_secret(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint8_t, uint64_t, uint64_t, uint64_t);
/* Env get and name return a borrowed carrier address in Outcome.value (zero for None).
   env_get rejects a non-UTF-8 value with error tag 2. env_get_bytes returns the
   same borrowed bytes without that check. */
HirselCoreHostOutcome hirsel_core_env_get(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_env_get_bytes(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_env_len(HirselCoreContext *, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_env_name(HirselCoreContext *, uint64_t, uint64_t, uint64_t);
/* provide cells (core.md, Provide). Constructors admit one cell from the
   current limit; a refusal returns value 0 with written = available. Clock
   answers (value = Clock grant, written = ClockHand key), random answers its
   Random grant, process answers (value = Process grant, written = StopTrigger
   key). The last argument of each call is the site. */
HirselCoreHostOutcome hirsel_core_provide_clock(HirselCoreContext *, uint64_t mono, uint64_t wall, uint64_t);
HirselCoreHostOutcome hirsel_core_provide_random(HirselCoreContext *, uint64_t seed, uint64_t);
HirselCoreHostOutcome hirsel_core_provide_random_tape(HirselCoreContext *, const HirselCoreBuffer *, uint64_t);
/* Deterministic test-entry providers (CA-verification V4). */
uint64_t hirsel_core_entry_sim_clock(HirselCoreContext *, uint64_t start_mono_ns, uint64_t start_wall_ms);
uint64_t hirsel_core_entry_sim_telemetry(HirselCoreContext *, uint64_t granted);
HirselCoreHostOutcome hirsel_core_provide_process(HirselCoreContext *, uint64_t);
HirselCoreHostOutcome hirsel_core_clock_advance_to(HirselCoreContext *, uint64_t hand, uint64_t mono, uint64_t);
HirselCoreHostOutcome hirsel_core_clock_advance_to_with_boot(HirselCoreContext *, uint64_t hand, uint64_t mono, uint64_t boot, uint64_t);
HirselCoreHostOutcome hirsel_core_clock_set_wall(HirselCoreContext *, uint64_t hand, uint64_t wall, uint64_t);
/* Suspends until every other task waits, then Outcome.value is the earliest
   waited deadline and written is 1 when there is one. */
HirselCoreHostOutcome hirsel_core_clock_idle(HirselCoreContext *, uint64_t hand, uint64_t);
HirselCoreHostOutcome hirsel_core_clock_idle_armed(HirselCoreContext *, uint64_t hand, uint64_t);
HirselCoreHostOutcome hirsel_core_process_trigger(HirselCoreContext *, uint64_t trigger, uint64_t);
/* served ports (core.md, Provide). The constructors answer value = the
 * capability's grant and written = the Served key; next answers written 1 with
 * value = the Call key, or written 0 at quiescence; reply answers value 1 for
 * Withdrawn. */
HirselCoreHostOutcome hirsel_core_provide_stdout(HirselCoreContext *, uint64_t n, uint64_t size, uint64_t);
HirselCoreHostOutcome hirsel_core_provide_stderr(HirselCoreContext *, uint64_t n, uint64_t size, uint64_t);
HirselCoreHostOutcome hirsel_core_port_next(HirselCoreContext *, uint64_t served, uint64_t);
HirselCoreHostOutcome hirsel_core_call_word(HirselCoreContext *, uint64_t call, uint64_t i, uint64_t);
HirselCoreHostOutcome hirsel_core_call_secret(HirselCoreContext *, uint64_t call, uint64_t index, uint64_t);
HirselCoreHostOutcome hirsel_core_call_payload(HirselCoreContext *, uint64_t call, uint64_t field, HirselCoreBuffer *out, uint64_t);
HirselCoreHostOutcome hirsel_core_call_payload_prefix(HirselCoreContext *, uint64_t call, uint64_t field, uint64_t max, HirselCoreBuffer *out, uint64_t);
HirselCoreHostOutcome hirsel_core_port_reply(HirselCoreContext *, uint64_t served, uint64_t call, uint64_t tag, uint64_t w0, uint64_t w1, uint64_t w2, uint64_t w3, uint64_t w4, uint64_t w5, uint64_t);
HirselCoreHostOutcome hirsel_core_port_fill(HirselCoreContext *, uint64_t served, uint64_t call, const HirselCoreBuffer *bytes, uint64_t);
HirselCoreHostOutcome hirsel_core_provide_dir(HirselCoreContext *, uint64_t n, uint64_t);
HirselCoreHostOutcome hirsel_core_provide_net(HirselCoreContext *, uint64_t n, uint64_t);
HirselCoreHostOutcome hirsel_core_provide_exec(HirselCoreContext *, uint64_t n, uint64_t);
/* SEND_PAIR (26): buffer borrows the first prefix. The first word at path
   is a const HirselCoreBuffer * borrowing the second prefix. Both remain
   pinned through deliver. Outcome.value counts their concatenated prefix. */
HirselCoreHostOutcome hirsel_core_host_send_pair(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint8_t, uint64_t, uint64_t, uint64_t);
/* TLS_CONNECT (22). Only the TLS fields in this extension are public.
   ALPN is a sequence of one-byte lengths followed by the protocol bytes.
   protocol_out points to a 255-byte buffer with length initially zero.
   peer_out points to 32 writable bytes. binding_out receives the stream's
   RFC 5929 tls-server-end-point value; len is 0 (absent), 32, 48 or 64.
   Success returns the stream key.
   chain and key are tls.connect_presenting's: entries, each a u32
   little-endian length and that many DER bytes, and the client key's
   designation, whose bytes stay run-owned. Both are empty for tls.connect.
   NetError tag 9 carries the TLS case in the low byte and detail in the second
   (Unrequested 10). The input Socket is consumed on all returns. */
#define HIRSEL_CORE_TLS_CONNECT 22
#define HIRSEL_CORE_TLS_CONNECT_PROFILED 220
#define HIRSEL_CORE_TLS_ACCEPT_PROFILED 221
typedef struct {
    uint16_t profile, version, group, cipher;
    uint8_t authentication, flags;
} HirselCoreTlsNegotiation;
_Static_assert(sizeof(HirselCoreTlsNegotiation) == 10, "TLS receipt revision 1");
typedef struct { uint8_t bytes[64]; size_t len; } HirselCoreTlsBinding;
typedef struct {
    uint64_t network[22];
    HirselCoreView name;
    uint8_t trust;
    HirselCoreBuffer roots;
    HirselCoreView alpn;
    HirselCoreView chain;
    uint64_t key;
    HirselCoreBuffer *protocol_out;
    uint8_t *peer_out;
    HirselCoreTlsBinding *binding_out;
    void *runtime_state;
    uint16_t profile;
    HirselCoreTlsNegotiation receipt;
} HirselCoreTlsRequest;
#if UINTPTR_MAX == UINT64_MAX
_Static_assert(offsetof(HirselCoreTlsRequest, profile) == 296, "HirselCoreTlsRequest.profile");
_Static_assert(offsetof(HirselCoreTlsRequest, receipt) == 298, "HirselCoreTlsRequest.receipt");
#endif
/* The network prefix is the provider's 176-byte NetworkRequest. */
_Static_assert(sizeof(((HirselCoreTlsRequest *)0)->network) == 176, "TLS request network prefix");
#if UINTPTR_MAX == UINT64_MAX
_Static_assert(sizeof(HirselCoreTlsBinding) == 72, "HirselCoreTlsBinding layout");
_Static_assert(offsetof(HirselCoreTlsRequest, peer_out) == 272, "HirselCoreTlsRequest.peer_out");
_Static_assert(offsetof(HirselCoreTlsRequest, binding_out) == 280, "HirselCoreTlsRequest.binding_out");
#endif
HirselCoreHostOutcome hirsel_core_host_tls_connect(HirselCoreContext *, uint64_t, uint64_t, const HirselCoreView *, uint8_t, const HirselCoreBuffer *, const HirselCoreView *, const HirselCoreView *chain, uint64_t key, HirselCoreBuffer *, uint8_t *, uint8_t, uint64_t, uint64_t, uint64_t);
/* SEND_SECRET (23): buffer is before, the network prefix's first word points
   to after, and secret borrows the run-owned bytes. The operation returns zero
   on success and reports the committed prefix in written on failure. */
#define HIRSEL_CORE_SEND_SECRET 23
#define HIRSEL_CORE_GRANT_SECRET 11
typedef struct {
    uint64_t network[22];
    HirselCoreBuffer secret;
} HirselCoreSendSecretRequest;
HirselCoreHostOutcome hirsel_core_host_send_secret(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, const HirselCoreBuffer *, uint8_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_seal(HirselCoreContext *, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_narrow(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint64_t);
#define HIRSEL_CORE_SECRET_MAC 39
#define HIRSEL_CORE_SECRET_KDF 79
HirselCoreHostOutcome hirsel_core_secret_derive_hkdf_sha256(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_derive_hmac_sha256(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_derive_digest(HirselCoreContext *, uint64_t, uint32_t, const HirselCoreBuffer *, uint32_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_tls_handshake_psk(HirselCoreContext *, uint64_t, uint64_t, uint64_t, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_tls_resumption_master(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_tls_derive(HirselCoreContext *, uint64_t, uint64_t, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_hmac_sha256(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint8_t *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_hmac_sha384(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint8_t *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_verify_hmac_sha256(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_verify_hmac_sha384(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_jws_hmac_sign(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint8_t *, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_jws_hmac_verify(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t, uint64_t);
/* Key operations: SECRET_MAC modes 2 wrap, 3 unwrap, 4 sign, 22 public_key, 23 tls_server_verify; error
   tag is the KeyError case plus one (Denied 1, Invalid 2, Tampered 3, Capacity 4). */
HirselCoreHostOutcome hirsel_core_secret_offer_client(HirselCoreContext *, uint64_t, uint64_t, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_answer_server(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint64_t, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_finish_client(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_tls13_pq(HirselCoreContext *, uint64_t, uint64_t, uint64_t, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_ticket_key(HirselCoreContext *, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_ticket_seal(HirselCoreContext *, uint64_t, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_ticket_open(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_tls_verified_name(HirselCoreContext *, uint64_t, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_wrap(HirselCoreContext *, uint64_t, uint64_t, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_unwrap(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_sign(HirselCoreContext *, uint64_t, uint64_t, uint64_t, const HirselCoreBuffer *, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_sign_tls_server_verify(HirselCoreContext *, uint64_t, uint64_t, uint64_t, const HirselCoreBuffer *, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_public_key(HirselCoreContext *, uint64_t, uint64_t, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_sign_key(HirselCoreContext *, uint64_t, uint64_t, const HirselCoreBuffer *, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_sign_key_from_seed(HirselCoreContext *, uint64_t, uint64_t, const HirselCoreBuffer *, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_key_share(HirselCoreContext *, uint64_t, uint64_t, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_agree(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
void hirsel_core_media_drop(HirselCoreContext *, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_quic_initial(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_import_traffic(HirselCoreContext *, uint64_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_import_srtp(HirselCoreContext *, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_import_sframe(HirselCoreContext *, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_srtp(HirselCoreContext *, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_sframe_sealer(HirselCoreContext *, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_sframe_opener(HirselCoreContext *, uint64_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_sframe_ratchet(HirselCoreContext *, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_sframe_send_overlaps(HirselCoreContext *, uint64_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_tls13(HirselCoreContext *, uint64_t, uint64_t, uint64_t, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_dtls12(HirselCoreContext *, uint64_t, uint64_t, uint16_t, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_application(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_key_update(HirselCoreContext *, uint64_t, bool, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_retire(HirselCoreContext *, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_finished(HirselCoreContext *, uint64_t, uint64_t, const HirselCoreBuffer *, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_verify_finished(HirselCoreContext *, uint64_t, uint64_t, const HirselCoreBuffer *, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_sealer(HirselCoreContext *, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_sealer_pair(HirselCoreContext *, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_space_info(HirselCoreContext *, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_opener(HirselCoreContext *, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_next_opener(HirselCoreContext *, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_schedule_header_mask(HirselCoreContext *, uint64_t, uint64_t, bool, uint64_t);
HirselCoreHostOutcome hirsel_core_packet_seal(HirselCoreContext *, uint64_t, uint64_t, HirselCoreBuffer *, uint64_t, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_packet_seal_into(HirselCoreContext *, uint64_t, uint64_t, const HirselCoreBuffer *, uint64_t, HirselCoreBuffer *, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_packet_open(HirselCoreContext *, uint64_t, uint64_t, uint64_t, HirselCoreBuffer *, uint64_t, uint64_t, const HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_packet_open_into(HirselCoreContext *, uint64_t, uint64_t, uint64_t, const HirselCoreBuffer *, uint64_t, uint64_t, const HirselCoreBuffer *, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_packet_mask(HirselCoreContext *, uint64_t, const HirselCoreBuffer *, uint64_t, uint8_t *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_aead_seal(HirselCoreContext *, uint64_t, uint64_t, uint8_t nonce_kind, const HirselCoreBuffer *nonce, uint64_t nonce_secret, uint64_t seq, const HirselCoreBuffer *, const HirselCoreBuffer *, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_secret_aead_open(HirselCoreContext *, uint64_t, uint64_t, uint8_t nonce_kind, const HirselCoreBuffer *nonce, uint64_t nonce_secret, uint64_t seq, const HirselCoreBuffer *, const HirselCoreBuffer *, HirselCoreBuffer *, uint64_t);
HirselCoreHostOutcome hirsel_core_net_permits_connect(HirselCoreContext *, uint64_t, uint8_t, uint64_t, uint64_t, uint16_t, uint64_t);
/* NET-6: net.narrow's list. begin(net) gives a builder; each narrow_* call above adds one rule to it in place of a Net; end(builder) gives the narrowed Net or Invalid. */
HirselCoreHostOutcome hirsel_core_net_narrow_begin(HirselCoreContext *, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_net_narrow_end(HirselCoreContext *, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_net_join(HirselCoreContext *, uint64_t, uint64_t, uint64_t);
HirselCoreHostOutcome hirsel_core_net_split(HirselCoreContext *, uint64_t, uint64_t);
void hirsel_core_socket_drop(HirselCoreContext *, uint64_t);

#endif
