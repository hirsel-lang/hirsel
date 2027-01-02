#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { void *data; Word len, cap; } Buffer;
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_causes_drop(Word);
extern Outcome hirsel_core_provide_clock(Word, Word, Word, Word);
extern Outcome hirsel_core_clock_advance_to(Word, Word, Word, Word);
extern Outcome hirsel_core_provide_net(Word, Word, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, void *, uint8_t, Word);
extern Address hirsel_core_host_udp_bind(Word, Word, uint8_t, Word, Word, uint16_t, Word *, Word);
extern Address hirsel_core_host_udp_bind_group(Word, Word, uint8_t, Word, Word, uint16_t, Word *, uint16_t, uint32_t, Buffer *, Word);
extern Word hirsel_core_socket_waits(Word, Word);
extern Word hirsel_core_shared_poll(Word, Word);
extern Address hirsel_core_host_udp_local_addr(Word, Word, Word);
extern Outcome hirsel_core_host_udp_open(Word, Word, bool, Word *, Word);
extern Outcome hirsel_core_host_udp_send(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_udp_recv(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_udp_try_recv(Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_host_connect_unix(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_accept_unix(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_split(Word, Word, Word);
extern Outcome hirsel_core_net_join(Word, Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern void hirsel_core_socket_drop(Word, Word);
extern void hirsel_core_drop_call(Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
extern Outcome hirsel_core_call_word(Word, Word, Word, Word);
extern Outcome hirsel_core_call_payload(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_call_payload_prefix(Word, Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_fill(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_udp_fill_packets(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static Word request(Word ctx, Word port, Word op, Word a, Word b, Word d) {
    Outcome next = hirsel_core_port_next(ctx, port, 0);
    Word call = ok(next);
    assert(next.written == 1 && call);
    Word expected[] = {op, a, b, d};
    for (Word i = 0; i < 4; ++i) assert(ok(hirsel_core_call_word(ctx, call, i, 0)) == expected[i]);
    return call;
}

static void reply(Word ctx, Word port, Word call, Word tag, Word a, Word b) {
    assert(!ok(hirsel_core_port_reply(ctx, port, call, tag, a, b, 0, 0, 0, 0, 0)));
}

static Word clock_hand;
static Word opts[] = {4UL | (1536UL << 32), 2048UL | (4096UL << 32), 25UL | (257UL << 32), 0};
static void binding(Word ctx, Word port) {
    Word call = request(ctx, port, 22, 0, 0, 0x0a000001);
    Word tail[] = {4000, opts[0], opts[1], opts[2], 0, 1, 0, 0};
    for (Word i = 4; i < 12; ++i) assert(ok(hirsel_core_call_word(ctx, call, i, 0)) == tail[i-4]);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 17, 81, 0, 0, 0x0a000001, 4000, 1, 0)));
}

static uint8_t server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    binding(ctx, port);
    Word call = request(ctx, port, 25, 81, 0, 0);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 16, 0, 0, 0, 0x0a000001, 4000, 0, 0)));
    call = request(ctx, port, 21, 0, 4, 1536);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 17, 82, 0, 0, 0, 0, 1, 0)));
    for (Word peer = 81; peer <= 82; ++peer) {
        call = request(ctx, port, 24, peer, 5, 1);
        uint8_t bytes[36] = {0};
        Buffer data = {bytes, 0, sizeof bytes};
        assert(!ok(hirsel_core_call_payload(ctx, call, 1, &data, 0)));
        assert(data.len == 5 && !memcmp(data.data, "!ping", 5));
        data.len = 0;
        assert(!ok(hirsel_core_call_payload(ctx, call, 2, &data, 0)));
        uint8_t expected[36] = {[9]=2, [12]=10, [17]=0xa0, [18]=15, [19]=1, [27]=4, [35]=2};
        assert(data.len == 36 && !memcmp(bytes, expected, sizeof bytes));
        reply(ctx, port, call, 3, 1, 0);
    }
    call = request(ctx, port, 29, 82, 3, 2);
    reply(ctx, port, call, 18, 0, 0);
    call = request(ctx, port, 29, 82, 3, 2);
    Word blocked[8] = {0, 0, 2, 1, 1, 0x0300000a0000UL, 0, 4000UL << 16};
    Buffer record = {blocked, 1, 1}, byte = {"x", 1, 1};
    assert(ok(hirsel_core_port_fill(ctx, port, call, &byte, 0)) == 1);
    assert(ok(hirsel_core_udp_fill_packets(ctx, port, call, &record, 0)) == 1);
    reply(ctx, port, call, 18, 1, 0);

    call = request(ctx, port, 23, 81, 3, 2);
    assert(ok(hirsel_core_port_fill(ctx, port, call, &byte, 0)) == 1);
    assert(ok(hirsel_core_udp_fill_packets(ctx, port, call, &record, 0)) == 1);
    hirsel_core_drop_call(ctx, call);
    Word late = request(ctx, port, 23, 81, 3, 2);
    assert(ok(hirsel_core_port_fill(ctx, port, late, &byte, 0)) == 1);
    assert(ok(hirsel_core_udp_fill_packets(ctx, port, late, &record, 0)) == 1);
    assert(!ok(hirsel_core_clock_advance_to(ctx, clock_hand, 20, 0)));
    Word other = ok(hirsel_core_provide_net(ctx, 128, 0));
    for (int fail = 1; fail >= 0; --fail) {
        call = request(ctx, port, 23, 81, 3, 2);
        if (fail) {
            assert(!ok(hirsel_core_udp_fill_packets(ctx, port, late, &record, 0)));
            assert(ok(hirsel_core_port_reply(ctx, port, late, 18, 1, 0, 0, 0, 0, 0, 0)) == 1);
        }
        Buffer bytes = {"ping", 4, 4};
        assert(ok(hirsel_core_port_fill(ctx, port, call, &bytes, 0)) == 3);
        Word staged[16] = {0, 123456789, 0, 4, 3, 0x0200000a0000UL, 0, 4000UL << 16 | 2UL << 32};
        Buffer packets = {staged, 2, 2};
        assert(!ok(hirsel_core_udp_fill_packets(ctx, other, call, &packets, 0)));
        Outcome over = hirsel_core_udp_fill_packets(ctx, port, call, &packets, 0);
        assert(over.error == 1 && over.value == 128 && over.written == 93);
        packets.len = 1;
        assert(ok(hirsel_core_udp_fill_packets(ctx, port, call, &packets, 0)) == 1);
        memset(staged, 0, sizeof staged);
        if (fail) reply(ctx, port, call, 1, 8, 42);
        else reply(ctx, port, call, 18, 1, 0);
    }
    for (Word peer = 81; peer <= 82; ++peer)
        reply(ctx, port, request(ctx, port, 8, peer, 0, 0), 0, 0, 0);
    *result = 1;
    return 0;
}

static uint8_t invalid(Word ctx, Word *result, Word *input) {
    (void)result;
    Word port = *input;
    binding(ctx, port);
    Word call = request(ctx, port, 23, 81, 3, 2);
    Word record[8] = {0, 0, 2, 3, 3};
    Buffer packets = {record, 1, 1};
    assert(ok(hirsel_core_udp_fill_packets(ctx, port, call, &packets, 0)) == 1);
    Outcome rejected = hirsel_core_port_reply(ctx, port, call, 18, 1, 0, 0, 0, 0, 0, 0);
    assert(rejected.status == 1);
    return rejected.status;
}

static void gone(Outcome r) {
    assert(!r.status && !r.value && r.error == 5 && !r.written);
}

static void exercise(Word ctx, Body body) {
    Word net = ok(hirsel_core_provide_net(ctx, 160, 0));
    clock_hand = ok(hirsel_core_provide_clock(ctx, 10, 0, 0));
    Value word = {8, 8, 8, 0};
    Spawn task = hirsel_core_spawn(ctx, 0, 65536, &net, body, (Layout){word, word}, 0);
    assert(!task.status && task.task);
    Word rows[2][15] = {{0, 2, 0, 10, 0, 0, 1, [11]=32, 4000, 4000},
                        {0, 3, 0, 10, 0, 0, 2, [11]=32, 4000, 4000}};
    Buffer empty_exclusions = {0};
    rows[0][14] = rows[1][14] = (Word)&empty_exclusions;
    Buffer rules = {rows, 2, 2};
    Word child = ok(hirsel_core_host_io(ctx, 24, net, &rules, 0, 0));
    assert(hirsel_core_host_udp_bind(ctx, child, 0, 0, 0x0a000002, 4000, opts, 0).error == 1);
    Word denials[7];
    assert(!ok(hirsel_core_host_io(ctx, 241, net, denials, 0, 0)));
    assert(!memcmp(denials, (Word[7]){1,1,2,0,0,0x0a000002,4000}, sizeof denials));
    Address a = hirsel_core_host_udp_bind(ctx, child, 0, 0, 0x0a000001, 4000, opts, 0);
    assert(!a.status && !a.error && a.value && a.value != 81 && a.lo == 0x0a000001 && a.port == 4000);
    char bytes[4] = "!";
    Word records[24] = {99};
    Buffer buf = {bytes, 1, 4}, packets = {records, 1, 3};
    Word result = 0;
    if (body == invalid) {
        Outcome r = hirsel_core_host_udp_recv(ctx, a.value, &buf, &packets, 0, 0, 0, 0);
        assert(r.error == 5 && !r.status && buf.len == 1 && packets.len == 1 && !bytes[1] && !records[8]);
        Join j = hirsel_core_join(ctx, task.task, &result, 0);
        assert(!j.status && j.kind == 1 && j.causes);
        hirsel_core_causes_drop(j.causes);
        hirsel_core_socket_drop(ctx, a.value);
        return;
    }
    Address local = hirsel_core_host_udp_local_addr(ctx, a.value, 0);
    assert(!local.error && local.lo == a.lo && local.port == a.port);
    Word small[4] = {4UL | (256UL << 32)};
    assert(hirsel_core_host_udp_open(ctx, child, false, small, 0).error == 0x1600000008);
    Word mobile = ok(hirsel_core_host_udp_open(ctx, child, false, opts, 0));
    assert(hirsel_core_host_udp_try_recv(ctx, mobile, &buf, &packets, 0).error == 1);
    Word tx[6] = {0, 1, 4, 0x0300000a0000UL, 0, 4000UL << 16 | 2UL << 32};
    Buffer send = {"!ping", 5, 5}, entries = {tx, 1, 1};
    assert(hirsel_core_host_udp_send(ctx, a.value, &send, &entries, 0, 0, 0, 0).error == 1);
    tx[3] = 0x0200000a0000UL;
    assert(ok(hirsel_core_host_udp_send(ctx, a.value, &send, &entries, 0, 0, 0, 0)) == 1);
    assert(ok(hirsel_core_host_udp_send(ctx, mobile, &send, &entries, 0, 0, 0, 0)) == 1);
    assert(!ok(hirsel_core_host_udp_try_recv(ctx, mobile, &buf, &packets, 0)));
    assert(!ok(hirsel_core_host_udp_try_recv(ctx, mobile, &buf, &packets, 0)));
    assert(buf.len == 1 && packets.len == 1 && !bytes[1] && !records[8]);
    // The filtered inbound packet is not a second refused send.
    assert(!ok(hirsel_core_host_io(ctx, 241, child, denials, 0, 0)));
    assert(!memcmp(denials, (Word[7]){2,1,3,0,0,0x0a000003,4000}, sizeof denials));
    Outcome dropped = hirsel_core_host_udp_recv(ctx, a.value, &buf, &packets, 0, 0, 0, 0);
    assert(!dropped.status && dropped.error == 5 && buf.len == 1 && packets.len == 1 && !bytes[1] && !records[8]);
    Outcome expired = hirsel_core_host_udp_recv(ctx, a.value, &buf, &packets, 1, clock_hand, 20, 0);
    assert(expired.error == 6 && buf.len == 1 && packets.len == 1 && !bytes[1] && !records[8]);
    Outcome failed = hirsel_core_host_udp_recv(ctx, a.value, &buf, &packets, 0, 0, 0, 0);
    assert(failed.error == (8 | 42UL << 32) && buf.len == 1 && packets.len == 1 && !bytes[1] && !records[8]);
    Outcome got = hirsel_core_host_udp_recv(ctx, a.value, &buf, &packets, 1, clock_hand, 100, 0);
    assert(ok(got) == 1 && got.written == 3 && buf.len == 4 && !memcmp(bytes, "!pin", 4));
    assert(packets.len == 2 && records[0] == 99 && records[9] == 123456789 && !records[10]);
    assert(records[11] == 1 && records[12] == 4 && records[13] == 0x0200000a0000UL);
    assert(records[15] == (4000UL << 16 | 1UL << 32 | 2UL << 40));
    hirsel_core_socket_drop(ctx, a.value);
    hirsel_core_socket_drop(ctx, a.value);
    local = hirsel_core_host_udp_local_addr(ctx, a.value, 0);
    gone((Outcome){.value = local.value, .error = local.error, .written = local.written, .status = local.status});
    hirsel_core_socket_drop(ctx, mobile);
    Join j = hirsel_core_join(ctx, task.task, &result, 0);
    assert(!j.status && !j.kind && result == 1);
}

// sim.udp wakes its server with ConnectUnix(timestamp, "sim-udp-alarm").
static void payload(Word ctx, Word call, Word field, const char *expected) {
    char bytes[32] = "!";
    Buffer out = {bytes, 1, sizeof bytes};
    assert(!ok(hirsel_core_call_payload(ctx, call, field, &out, 0)));
    assert(out.len == 1 + strlen(expected) && bytes[0] == '!');
    assert(!memcmp(bytes + 1, expected, out.len - 1));
}

static uint8_t unix_server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    Word call = request(ctx, port, 9, 3, 13, 0);
    payload(ctx, call, 0, "123");
    payload(ctx, call, 1, "sim-udp-alarm");
    payload(ctx, call, 2, "");
    reply(ctx, port, call, 1, 2, 0); // Failed(Refused)

    Word late = request(ctx, port, 9, 5, 11, 0);
    assert(!ok(hirsel_core_clock_advance_to(ctx, clock_hand, 20, 0)));
    call = request(ctx, port, 9, 5, 11, 0);
    assert(ok(hirsel_core_port_reply(ctx, port, late, 12, 72, 0, 0, 0, 0, 0, 0)) == 1);
    payload(ctx, call, 0, "10 20");
    char bytes[4] = {0};
    Buffer prefix = {bytes, 0, sizeof bytes};
    assert(ok(hirsel_core_call_payload_prefix(ctx, call, 1, 4, &prefix, 0)) == 7);
    assert(prefix.len == 4 && !memcmp(bytes, "sim/", 4));
    payload(ctx, call, 1, "sim/control");
    reply(ctx, port, call, 12, 72, 0); // UnixSocket(72)

    call = request(ctx, port, 5, 72, 2, 2);
    payload(ctx, call, 1, "pi");
    payload(ctx, call, 2, "ng");
    reply(ctx, port, call, 3, 4, 0);
    // A send withdrawn by its deadline reads as an empty, settled call, so a
    // server that retries it (sim.net after restore) still serves the next send.
    Word stalled = request(ctx, port, 5, 72, 1, 0);
    assert(!ok(hirsel_core_clock_advance_to(ctx, clock_hand, 40, 0)));
    call = request(ctx, port, 5, 72, 1, 0);
    char none[2] = "!";
    Buffer empty = {none, 1, sizeof none};
    assert(!ok(hirsel_core_call_payload_prefix(ctx, stalled, 1, 1, &empty, 0)) && empty.len == 1);
    assert(ok(hirsel_core_port_reply(ctx, port, stalled, 3, 1, 0, 0, 0, 0, 0, 0)) == 1);
    payload(ctx, call, 1, "b");
    reply(ctx, port, call, 3, 1, 0);
    call = request(ctx, port, 4, 72, 4, 4);
    Buffer pong = {"pong", 4, 4};
    assert(ok(hirsel_core_port_fill(ctx, port, call, &pong, 0)) == 4);
    reply(ctx, port, call, 3, 4, 0);
    call = request(ctx, port, 8, 72, 1, 0);
    reply(ctx, port, call, 0, 0, 0);
    call = request(ctx, port, 8, 72, 2, 0);
    reply(ctx, port, call, 0, 0, 0);
    *result = 1;
    return 0;
}

static uint8_t wrong_socket(Word ctx, Word *result, Word *input) {
    (void)result;
    Word call = request(ctx, *input, 9, 5, 11, 0);
    Outcome r = hirsel_core_port_reply(ctx, *input, call, 9, 72, 0, 0, 0, 0, 0, 0);
    assert(r.status == 1);
    return r.status;
}

static void unix_control(Word ctx) {
    Word net = ok(hirsel_core_provide_net(ctx, 128, 0));
    clock_hand = ok(hirsel_core_provide_clock(ctx, 10, 0, 0));
    Value word = {8, 8, 8, 0};
    Spawn task = hirsel_core_spawn(ctx, 0, 65536, &net, unix_server, (Layout){word, word}, 0);
    assert(!task.status && task.task);
    Buffer time = {"123", 3, 0}, alarm = {"sim-udp-alarm", 13, 0};
    Buffer root = {"10 20", 5, 0}, path = {"sim/control", 11, 0}, bad = {"../out", 6, 0};
    Word row[15] = {3, 0, (Word)&root, (Word)&path};
    Buffer rules = {row, 1, 1};
    Word child = ok(hirsel_core_host_io(ctx, 24, net, &rules, 0, 0));
    assert(hirsel_core_host_connect_unix(ctx, net, &root, &bad, 0, 0, 0, 0).error == 1);
    assert(hirsel_core_host_connect_unix(ctx, child, &root, &alarm, 0, 0, 0, 0).error == 1);
    assert(hirsel_core_host_connect_unix(ctx, child, &time, &path, 0, 0, 0, 0).error == 1);
    Outcome r = hirsel_core_host_connect_unix(ctx, net, &time, &alarm, 0, 0, 0, 0);
    assert(!r.status && r.error == 2 && !r.value);
    r = hirsel_core_host_connect_unix(ctx, child, &root, &path, 1, clock_hand, 20, 0);
    assert(!r.status && r.error == 6 && !r.value);
    Word socket = ok(hirsel_core_host_connect_unix(ctx, child, &root, &path, 0, 0, 0, 0));
    assert(socket && socket != 72);
    Outcome halves = hirsel_core_net_split(ctx, socket, 0);
    Word reader = ok(halves), writer = halves.written;
    Buffer pi = {"pi", 2, 0}, ng = {"ng", 2, 0};
    assert(ok(hirsel_core_host_send_pair(ctx, writer, &pi, &ng, 0, 0, 0, 0)) == 4);
    Buffer b = {"b", 1, 0}, nothing = {0};
    Outcome stalled = hirsel_core_host_send_pair(ctx, writer, &b, &nothing, 1, clock_hand, 40, 0);
    assert(!stalled.status && stalled.error == 6 && !stalled.written);
    assert(ok(hirsel_core_host_send_pair(ctx, writer, &b, &nothing, 0, 0, 0, 0)) == 1);
    char bytes[5] = "!";
    Buffer data = {bytes, 1, 5};
    assert(ok(hirsel_core_host_recv_bounded(ctx, reader, &data, 4, 0, 0, 0, 0)) == 4);
    assert(data.len == 5 && !memcmp(bytes, "!pong", 5));
    Outcome unjoined = hirsel_core_net_join(ctx, reader, writer, 0);
    assert(unjoined.error == 1 && unjoined.value == reader && unjoined.written == writer);
    hirsel_core_socket_drop(ctx, reader);
    hirsel_core_socket_drop(ctx, writer);
    gone(hirsel_core_host_recv_bounded(ctx, reader, &data, 4, 0, 0, 0, 0));
    Word result = 0;
    Join j = hirsel_core_join(ctx, task.task, &result, 0);
    assert(!j.status && !j.kind && result == 1);

    task = hirsel_core_spawn(ctx, 0, 65536, &net, wrong_socket, (Layout){word, word}, 0);
    assert(!task.status && task.task);
    r = hirsel_core_host_connect_unix(ctx, net, &root, &path, 0, 0, 0, 0);
    assert(!r.status && r.error == 5 && !r.value);
    j = hirsel_core_join(ctx, task.task, &result, 0);
    assert(!j.status && j.kind == 1 && j.causes);
    hirsel_core_causes_drop(j.causes);
}

static uint8_t listener_server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    Word call = request(ctx, port, 10, 5, 13, 16);
    payload(ctx, call, 0, "state");
    payload(ctx, call, 1, "operator.sock");
    payload(ctx, call, 2, "");
    reply(ctx, port, call, 1, 12, 0); // Failed(Exhausted)
    call = request(ctx, port, 10, 5, 13, 16);
    reply(ctx, port, call, 13, 81, 0); // UnixListening(81)
    call = request(ctx, port, 11, 81, 0, 0);
    reply(ctx, port, call, 1, 12, 0);
    call = request(ctx, port, 11, 81, 0, 0);
    reply(ctx, port, call, 12, 82, 0);
    call = request(ctx, port, 8, 81, 0, 0);
    reply(ctx, port, call, 0, 0, 0);
    call = request(ctx, port, 4, 82, 2, 2);
    Buffer hi = {"hi", 2, 2};
    assert(ok(hirsel_core_port_fill(ctx, port, call, &hi, 0)) == 2);
    reply(ctx, port, call, 3, 2, 0);
    call = request(ctx, port, 8, 82, 1, 0);
    reply(ctx, port, call, 0, 0, 0);
    call = request(ctx, port, 8, 82, 2, 0);
    reply(ctx, port, call, 0, 0, 0);
    *result = 1;
    return 0;
}

static uint8_t wrong_listener(Word ctx, Word *result, Word *input) {
    (void)result;
    Word call = request(ctx, *input, 10, 5, 13, 16);
    Outcome r = hirsel_core_port_reply(ctx, *input, call, 12, 81, 0, 0, 0, 0, 0, 0);
    assert(r.status == 1);
    return r.status;
}

static Outcome listen_unix(Word ctx, Word net, Buffer *root, Buffer *path, Word backlog) {
    Word words[] = {(Word)root, (Word)path, backlog};
    return hirsel_core_host_io(ctx, 107, net, words, 0, 0);
}

static void unix_listener(Word ctx) {
    Word net = ok(hirsel_core_provide_net(ctx, 128, 0));
    Value word = {8, 8, 8, 0};
    Spawn task = hirsel_core_spawn(ctx, 0, 65536, &net, listener_server, (Layout){word, word}, 0);
    assert(!task.status && task.task);
    Buffer root = {"state", 5, 0}, path = {"operator.sock", 13, 0}, bad = {"../out", 6, 0};
    Word rows[2][15] = {{3, 1, (Word)&root, (Word)&path}, {3, 0, (Word)&root, (Word)&path}};
    Buffer bind = {rows[0], 1, 1}, dial = {rows[1], 1, 1};
    Word child = ok(hirsel_core_host_io(ctx, 24, net, &bind, 0, 0));
    Word client = ok(hirsel_core_host_io(ctx, 24, net, &dial, 0, 0));
    // The server takes no request for any of these refusals.
    assert(listen_unix(ctx, client, &root, &path, 16).error == 1);
    assert(listen_unix(ctx, child, &path, &path, 16).error == 1);
    assert(listen_unix(ctx, net, &root, &bad, 16).error == 1);
    assert(listen_unix(ctx, net, &root, &path, 0).error == 1);
    Outcome r = listen_unix(ctx, child, &root, &path, 16);
    assert(!r.status && r.error == 12 && !r.value);
    Word listener = ok(listen_unix(ctx, child, &root, &path, 16));
    assert(listener && listener != 81);
    r = hirsel_core_host_accept_unix(ctx, listener, 0, 0, 0, 0);
    assert(!r.status && r.error == 12 && !r.value);
    Word peer = ok(hirsel_core_host_accept_unix(ctx, listener, 0, 0, 0, 0));
    assert(peer && peer != listener && peer != 82);
    hirsel_core_socket_drop(ctx, listener);
    gone(hirsel_core_host_accept_unix(ctx, listener, 0, 0, 0, 0));
    Word reader = ok(hirsel_core_net_split(ctx, peer, 0));
    char bytes[2];
    Buffer data = {bytes, 0, 2};
    assert(ok(hirsel_core_host_recv_bounded(ctx, reader, &data, 2, 0, 0, 0, 0)) == 2);
    assert(data.len == 2 && !memcmp(bytes, "hi", 2));
    assert(hirsel_core_net_join(ctx, reader, reader + 1, 0).error == 1);
    hirsel_core_socket_drop(ctx, reader);
    hirsel_core_socket_drop(ctx, reader + 1);
    Word result = 0;
    Join j = hirsel_core_join(ctx, task.task, &result, 0);
    assert(!j.status && !j.kind && result == 1);

    task = hirsel_core_spawn(ctx, 0, 65536, &net, wrong_listener, (Layout){word, word}, 0);
    assert(!task.status && task.task);
    r = listen_unix(ctx, net, &root, &path, 16);
    assert(!r.status && r.error == 5 && !r.value);
    j = hirsel_core_join(ctx, task.task, &result, 0);
    assert(!j.status && j.kind == 1 && j.causes);
    hirsel_core_causes_drop(j.causes);
}

static uint8_t run(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    unix_listener(ctx);
    exercise(ctx, server);
    exercise(ctx, invalid);
    unix_control(ctx);
    return 0;
}

static Address dynamic_bind(Word ctx, Word net) {
    Word options[] = {1UL | (1536UL << 32), 0, 0, 0};
    return hirsel_core_host_udp_bind(ctx, net, 0, 0, 0x7f000001, 0, options, 0);
}

static uint8_t dscp(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Address rx = dynamic_bind(ctx, 2);
    assert(!rx.status && !rx.error && rx.port);
    Word options[] = {1UL | (1536UL << 32), 0, 0, 0};
    Word tx = ok(hirsel_core_host_udp_open(ctx, 2, false, options, 0));
    uint8_t rows[2][48] = {{[16]=1, [26]=127, [29]=1, [44]=2}};
    memcpy(rows[0] + 42, &rx.port, sizeof rx.port);
    memcpy(rows[1], rows[0], sizeof rows[0]);
    rows[1][8] = 1;
    Buffer data = {"ab", 2, 2}, packets = {rows, 2, 2};
    uint8_t bytes[2], records[2][64];
    Buffer payload = {bytes, 0, 2}, received = {records, 0, 2};
    const uint8_t marks[] = {46, 64};
    for (size_t i = 0; i < sizeof marks; ++i) {
        rows[1][45] = marks[i];
        Outcome denied = hirsel_core_host_udp_send(ctx, tx, &data, &packets, 0, 0, 0, 0);
        assert(!denied.status && denied.error == 1 && !denied.value && !denied.written);
        assert(!ok(hirsel_core_host_udp_try_recv(ctx, rx.value, &payload, &received, 0)));
        assert(!payload.len && !received.len);
    }
    packets.len = 1;
    assert(ok(hirsel_core_host_udp_send(ctx, tx, &data, &packets, 0, 0, 0, 0)) == 1);
    assert(ok(hirsel_core_host_udp_try_recv(ctx, rx.value, &payload, &received, 0)) == 1);
    assert(payload.len == 1 && bytes[0] == 'a' && received.len == 1 && records[0][61] == 2);
    hirsel_core_socket_drop(ctx, tx);
    hirsel_core_socket_drop(ctx, rx.value);
    return 0;
}

static uint8_t restricted(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Address a = dynamic_bind(ctx, 2), b = dynamic_bind(ctx, 2);
    assert(!a.status && !a.error && a.port && !b.status && !b.error && b.port && a.port != b.port);
    Word rows[2][15] = {{0, 2, 0, 127, 0, 0, 1, [11]=32, a.port, a.port},
                        {0, 2, 0, 127, 0, 0, 1, [11]=32, b.port, b.port}};
    Buffer empty_exclusions = {0};
    rows[0][14] = rows[1][14] = (Word)&empty_exclusions;
    Buffer rules = {rows, 2, 2};
    Word child = ok(hirsel_core_host_io(ctx, 24, 2, &rules, 0, 0));
    Address exhausted = dynamic_bind(ctx, child);
    assert(!exhausted.status && exhausted.error == 4);
    hirsel_core_socket_drop(ctx, b.value);
    Address got = dynamic_bind(ctx, child);
    assert(!got.status && !got.error && got.port == b.port);
    hirsel_core_socket_drop(ctx, got.value);
    hirsel_core_socket_drop(ctx, a.value);
    return 0;
}

// Any provider other than Direct's own handle list stands for a tape.
static uint8_t recorded(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    static Word tape[6];
    Word *slot = (Word *)(*(Word *)(ctx + 112) + 40), own = *slot;
    *slot = (Word)tape;
    static const struct { Word options[4], error; } cases[] = {
        {{1UL | (1536UL << 32), 0, 50}, 0x4000000300000008},
        {{1UL | (1536UL << 32), 0, 0x101UL << 32, 3}, 0x4000000300000008},
        {{1UL | (1536UL << 32), 1UL << 31, 50}, 0x1600000008},
        {{3UL | (1536UL << 32), 0, 50}, 0x1600000008},
        {{1UL | (1536UL << 32), 4096}, 0},
        {{1UL | (1536UL << 32)}, 0},
    };
    for (size_t i = 0; i < sizeof cases / sizeof *cases; ++i) {
        Word options[4];
        memcpy(options, cases[i].options, sizeof options);
        Outcome open = hirsel_core_host_udp_open(ctx, 2, false, options, 0);
        Address bind = hirsel_core_host_udp_bind(ctx, 2, 0, 0, 0x7f000001, 0, options, 0);
        assert(!open.status && open.error == cases[i].error && !open.value == !!open.error);
        assert(!bind.status && bind.error == cases[i].error && !bind.value == !!bind.error);
        if (!open.error) {
            hirsel_core_socket_drop(ctx, open.value);
            hirsel_core_socket_drop(ctx, bind.value);
        }
    }
    *slot = own;
    return 0;
}

static uint8_t named_packets(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Buffer root = {"test", 4, 4}, path = {"packet.sock", 11, 11};
    Word endpoint[] = {(Word)&root, (Word)&path};
    Word sender = ok(hirsel_core_host_io(ctx, 247, 2, NULL, 0, 0));
    Word old = 0;
    for (unsigned generation = 0; generation < 2; generation++) {
        Word receiver = ok(hirsel_core_host_io(ctx, 247, 2, endpoint, 1, 0));
        for (unsigned i = 0; i < 3; i++) {
            uint8_t bytes[] = {generation, i, 42}, got[2];
            Buffer data = {bytes, sizeof bytes, sizeof bytes}, dst = {got, 0, sizeof got};
            Word send[] = {(Word)&root, (Word)&path, (Word)&data, 0, 0, 0};
            Word receive[] = {(Word)&dst, 0, 0, 0};
            ok(hirsel_core_host_io(ctx, 247, sender, send, 4, 0));
            Outcome r = hirsel_core_host_io(ctx, 247, receiver, receive, 5, 0);
            assert(ok(r) == sizeof bytes && r.written == sizeof got && dst.len == sizeof got);
            assert(!memcmp(got, bytes, sizeof got));
        }
        assert(!unlink("packet.sock"));
        if (old) hirsel_core_socket_drop(ctx, old);
        old = receiver;
    }
    hirsel_core_socket_drop(ctx, old);
    hirsel_core_socket_drop(ctx, sender);
    return 0;
}

static uint8_t group_waits_clean(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Word opts[4] = {4UL | (1536UL << 32), 0, 0, 0};
    Word members[2] = {0, 0};
    Buffer keys = {members, 0, 2};
    Address a = hirsel_core_host_udp_bind_group(ctx, 2, 0, 0, 0x7f000001, 0, opts, 2, 0, &keys, 0);
    assert(!a.status && !a.error && a.port && keys.len == 2);
    Word r0 = hirsel_core_socket_waits(ctx, members[0]);
    Word r1 = hirsel_core_socket_waits(ctx, members[1]);
    assert(r0 && r1 && *(Word *)r0 == 0 && *(Word *)r1 == 0);
    hirsel_core_socket_drop(ctx, members[0]);
    assert(*(Word *)r0 == 0);
    hirsel_core_socket_drop(ctx, members[1]);
    assert(*(Word *)r1 == 0);
    hirsel_core_shared_poll(ctx, 0);
    return 0;
}

int main(void) {
    Word input[40] = {1048576};
    assert(!hirsel_core_os_run(input, 0, run));
    Word grants[] = {9,0,1,0}, rule[2][11] = {{6,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
                                             {7,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)}};
    Word live[40] = {1048576, [5]=514, [7]=(Word)grants, [8]=2, [9]=(Word)rule, [10]=1};
    assert(!hirsel_core_os_run(live, 0, restricted));
    live[10] = 2;
    assert(!hirsel_core_os_run(live, 0, dscp));
    assert(!hirsel_core_os_run(live, 0, group_waits_clean));
    Word timed[] = {9, 0, 1, 0, 2, 0};
    live[5] |= 4;
    live[7] = (Word)timed;
    live[8] = 3;
    assert(!hirsel_core_os_run(live, 0, recorded));
    Word unix_rules[][11] = {
        {5, 4, 0, 0, (Word)"test/proc/self/cwd", 18},
        {4 | (2 << 8), 4, 0, 0, (Word)"testpacket.sock", 15},
        {4 | (3 << 8), 4, 0, 0, (Word)"testpacket.sock", 15}
    };
    live[9] = (Word)unix_rules;
    live[10] = 3;
    assert(!hirsel_core_os_run(live, 0, named_packets));
    puts("Named datagrams follow rebinds and preserve truncated lengths");
    puts("Direct UDP rejects unauthorized DSCP batches before issue and preserves ECN");
    puts("Served ConnectUnix alarm, grants, deadline, stream I/O, release and reply validation passed");
    puts("Served ListenUnix and AcceptUnix grants, refusal, exhaustion, stream and release passed");
    puts("Direct served UDP bind, open, grants, packet staging, invalid replies and release passed");
}
