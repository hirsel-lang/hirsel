#include "identity.h"

typedef struct {
    uint8_t b[65536];
    size_t n;
} queue;

static void collect(ht_connection *s, queue *q, ht_result r) {
    q->n += r.wire_produced;
    do {
        assert(q->n + 11 < sizeof q->b);
        r = ht_drain(s, (ht_output){q->b + q->n, 11});
        assert(r.status == HT_READY || r.status == HT_NEED_OUTPUT);
        q->n += r.wire_produced;
    } while (r.status == HT_NEED_OUTPUT);
}

static ht_status advance(ht_connection *s, queue *rx, queue *tx) {
    size_t n = rx->n > 7 ? 7 : rx->n;
    assert(tx->n + 5 < sizeof tx->b);
    ht_result r = hirsel_core_tls_advance(s, (ht_input){rx->b, n}, (ht_output){tx->b + tx->n, 5},
                                          ht_drain, ht_handshake);
    assert(r.consumed <= n && r.wire_produced <= 5 && !r.produced);
    rx->n -= r.consumed;
    memmove(rx->b, rx->b + r.consumed, rx->n);
    if (r.status == HT_NEED_OUTPUT) tx->n += r.wire_produced;
    else collect(s, tx, r);
    if (r.status == HT_ERROR) ERR_print_errors_fp(stderr);
    if (r.status == HT_ALERT) assert(r.alert != 0);
    return r.status;
}

static ht_status handshake(ht_connection *a, ht_connection *b) {
    queue ab = {0}, ba = {0};
    ht_status x = HT_NEED_INPUT, y = HT_NEED_INPUT;
    for (int i = 0; i < 2048; ++i) {
        if (x != HT_READY) x = advance(a, &ba, &ab);
        if (x >= HT_CLOSED) return x;
        if (y != HT_READY) y = advance(b, &ab, &ba);
        if (y >= HT_CLOSED) {
            if (x == HT_READY && y == HT_ALERT) {
                uint8_t plain[64], wire[256];
                ht_result r = ht_open(a, (ht_input){ba.b, ba.n}, OUT(plain), OUT(wire));
                assert(r.status == HT_ALERT && !r.produced);
            }
            return y;
        }
        if (x == HT_READY && y == HT_READY) {
            assert(!ab.n && !ba.n);
            return HT_READY;
        }
    }
    assert(0);
    return HT_ERROR;
}

static void record(ht_connection *a, ht_connection *b) {
    uint8_t buf[64], wire[256], reply[64];
    ht_result r = ht_seal(a, IN("hello"), OUT(wire));
    assert(r.status == HT_READY && r.consumed == 5 && r.wire_produced > 5);
    size_t n = r.wire_produced;
    r = ht_open(b, (ht_input){wire, n}, (ht_output){0}, OUT(reply));
    assert(r.status == HT_NEED_OUTPUT && !r.consumed);
    r = ht_open(b, (ht_input){wire, n}, (ht_output){buf, 2}, OUT(reply));
    assert(r.status == HT_READY && r.consumed == n && r.produced == 2);
    r = ht_open(b, EMPTY, (ht_output){buf + 2, 62}, OUT(reply));
    assert(r.status == HT_READY && r.produced == 3 && !memcmp(buf, "hello", 5));
}

static void shutdown_pair(ht_connection *a, ht_connection *b) {
    uint8_t alert[128], reply[128];
    ht_result r = ht_close_notify(a, EMPTY, OUT(alert));
    assert(r.status == HT_NEED_INPUT && r.wire_produced);
    r = ht_close_notify(b, (ht_input){alert, r.wire_produced}, OUT(reply));
    assert(r.wire_produced && (r.status == HT_NEED_INPUT || r.status == HT_CLOSED));
    if (r.status == HT_NEED_INPUT) assert(ht_close_notify(b, EMPTY, OUT(alert)).status == HT_CLOSED);
    r = ht_close_notify(a, (ht_input){reply, r.wire_produced}, OUT(alert));
    assert(r.status == HT_CLOSED);
    ht_free(a);
    ht_free(b);
}

static void rejected(ht_config cfg, ht_context *server) {
    ht_context *client = ht_create(&cfg);
    ht_connection *a = ht_connect(client), *b = ht_connect(server);
    assert(a && b && handshake(a, b) == HT_ALERT);
    ht_parameters params;
    assert(!ht_negotiated(a, &params));
    ht_free(a);
    ht_free(b);
    ht_destroy(client);
}

int main(void) {
    identity id, wrong;
    EVP_PKEY *key = EVP_PKEY_Q_keygen(NULL, NULL, "ED25519");
    generate(&id, key, 1);
    EVP_PKEY_free(key);
    key = EVP_PKEY_Q_keygen(NULL, NULL, "ED25519");
    generate(&wrong, key, 2);
    EVP_PKEY_free(key);
    ht_config cfg = {HT_CLIENT, 0x100, 0x304, 0x304, HT_NO_CLIENT_CERT,
                     IN("localhost"), IN("\x08http/1.1\x02h2"), &id.der, 1};
    ht_config srv = cfg;
    srv.role = HT_SERVER;
    srv.alpn = IN("\x02h2\x08http/1.1");
    srv.root_count = 0;
    ht_context *server = ht_create(&srv), *client = ht_create(&cfg);
    assert(server && client && !ht_connect(server));
    assert(!ht_import_key(server, &id.der, 1, wrong.pkcs8));
    assert(ht_import_key(server, &id.der, 1, id.pkcs8));
    ht_connection *a = ht_connect(client), *b = ht_connect(server);
    assert(a && b && handshake(a, b) == HT_READY);
    ht_parameters p;
    assert(ht_negotiated(a, &p) && p.version == 0x304 && p.cipher == 0x1302 && !p.resumed);
    assert(p.alpn.n == 2 && !memcmp(p.alpn.p, "h2", 2) && p.group == 29);
    assert(ht_negotiated(b, &p) && p.sni.n == 9 && !memcmp(p.sni.p, "localhost", 9));
    uint8_t der[2048], wire[4096], plain[1024], reply[256];
    assert(ht_peer_der(a, 0, (ht_output){0}) == id.der.n);
    assert(ht_peer_der(a, 0, OUT(der)) == id.der.n && !memcmp(der, id.der.p, id.der.n));
    assert(!ht_peer_der(a, 1, OUT(der)));
    record(a, b);
    record(b, a);
    assert(!ht_session_export(a));
    ht_result r = ht_ticket_issue(b, OUT(wire));
    assert(r.status == HT_READY && r.wire_produced);
    r = ht_open(a, (ht_input){wire, r.wire_produced}, OUT(plain), OUT(reply));
    assert(r.status == HT_NEED_INPUT && !r.produced);
    ht_session *ticket = ht_session_export(a);
    assert(ticket && !ht_session_export(a));
    ht_context *other = ht_create(&cfg);
    ht_connection *wrong_scope = ht_connect(other);
    assert(wrong_scope && !ht_session_import(wrong_scope, ticket));
    ht_free(wrong_scope);
    ht_destroy(other);
    shutdown_pair(a, b);
    a = ht_connect(client);
    b = ht_connect(server);
    assert(!ht_session_import(b, ticket));
    assert(ht_session_import(a, ticket) && !ht_session_import(a, ticket));
    ht_session_free(ticket);
    assert(handshake(a, b) == HT_READY && ht_ticket_accepted(a) && ht_ticket_accepted(b));
    record(b, a);
    shutdown_pair(a, b);
    a = ht_connect(client);
    b = ht_connect(server);
    assert(handshake(a, b) == HT_READY);
    r = ht_seal(a, IN("tampered"), OUT(wire));
    assert(r.status == HT_READY && r.wire_produced > 16);
    wire[r.wire_produced - 1] ^= 1;
    r = ht_open(b, (ht_input){wire, r.wire_produced}, OUT(plain), OUT(reply));
    assert(r.status == HT_ALERT && r.alert == SSL_AD_BAD_RECORD_MAC && !r.produced);
    assert(ht_open(b, EMPTY, OUT(plain), OUT(reply)).status == HT_ERROR);
    ht_free(a);
    ht_free(b);

    ht_config bad = cfg;
    bad.roots = &wrong.der;
    rejected(bad, server);
    bad = cfg;
    bad.dns_name = IN("wrong.example");
    rejected(bad, server);
    ht_config mismatched = srv;
    mismatched.dns_name = bad.dns_name;
    ht_context *wrong_name = ht_create(&mismatched);
    assert(wrong_name && ht_import_key(wrong_name, &id.der, 1, id.pkcs8));
    rejected(bad, wrong_name);
    ht_destroy(wrong_name);
    bad = cfg;
    bad.alpn = IN("\x02h3");
    rejected(bad, server);
    bad.alpn = IN("\x03h3");
    assert(!ht_create(&bad));
    bad = cfg;
    bad.profile = 0x101;
    assert(!ht_create(&bad));
    bad.profile = 0x102;
    assert(!ht_create(&bad));
    ht_destroy(server);
    ht_destroy(client);

    srv.root_count = 1;
    srv.auth = HT_REQUIRED;
    server = ht_create(&srv);
    client = ht_create(&cfg);
    assert(server && client && ht_import_key(server, &id.der, 1, id.pkcs8));
    rejected(cfg, server);
    assert(ht_import_key(client, &id.der, 1, id.pkcs8));
    a = ht_connect(client);
    b = ht_connect(server);
    assert(handshake(a, b) == HT_READY);
    assert(ht_peer_der(b, 0, OUT(der)) == id.der.n && !memcmp(der, id.der.p, id.der.n));
    shutdown_pair(a, b);
    ht_destroy(server);
    ht_destroy(client);
    puts("TLS 1.3 fragmented memory handshake, ALPN, SNI, DER, records, tickets, resumption, close, mTLS and refusals passed");
}
