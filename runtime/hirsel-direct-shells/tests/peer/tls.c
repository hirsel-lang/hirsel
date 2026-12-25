#include "hirsel_tls_provider.h"
#include <limits.h>
#include <openssl/err.h>
#include <openssl/ssl.h>
#include <openssl/provider.h>
#include <openssl/x509v3.h>
#include <string.h>
#include <strings.h>

#if OPENSSL_VERSION_NUMBER < 0x30500000L
extern OSSL_provider_init_fn ht_hybrid_init;
#endif

struct ht_context {
    SSL_CTX *ctx;
    OSSL_LIB_CTX *libctx;
#if OPENSSL_VERSION_NUMBER < 0x30500000L
    OSSL_PROVIDER *base, *provider;
#endif
    int hybrid;
    int server, frozen, identity;
    char name[254];
    unsigned char *alpn;
    unsigned alpn_len;
};

struct ht_connection {
    ht_context *owner;
    SSL *ssl;
    BIO *network;
    SSL_SESSION *ticket;
    unsigned alert;
    int started, ready, failed;
};

struct ht_session {
    ht_context *owner;
    SSL_SESSION *session;
};

static int dns_name(ht_input name) {
    if (!name.p || !name.n || name.n > 253) return 0;
    int label = 0, numeric = 1;
    for (size_t i = 0; i < name.n; ++i) {
        unsigned ch = name.p[i];
        if (ch == '.') {
            if (!label || name.p[i - 1] == '-') return 0;
            label = 0;
            numeric = 1;
            continue;
        }
        if (ch == '-') {
            if (!label) return 0;
        } else if ((ch >= 'A' && ch <= 'Z') || (ch >= 'a' && ch <= 'z')) {
            numeric = 0;
        } else if (ch < '0' || ch > '9') return 0;
        if (++label > 63) return 0;
    }
    return label && !numeric && name.p[name.n - 1] != '-';
}

static int protocols(ht_input v) {
    if (!v.n || !v.p || v.n > 65535) return 0;
    size_t count = 0;
    for (size_t i = 0; i < v.n; i += 1 + v.p[i]) {
        if (!v.p[i] || v.p[i] > v.n - i - 1 || ++count > 16) return 0;
        for (size_t j = 0; j < i; j += 1 + v.p[j])
            if (v.p[i] == v.p[j] && !memcmp(v.p + i, v.p + j, v.p[i] + 1)) return 0;
    }
    return 1;
}

static int choose(SSL *ssl, const unsigned char **out, unsigned char *n,
                  const unsigned char *in, unsigned len, void *arg) {
    (void)ssl;
    ht_context *c = arg;
    unsigned char *selected = NULL;
    if (!protocols((ht_input){in, len}) ||
        SSL_select_next_proto(&selected, n, c->alpn, c->alpn_len, in, len)
            != OPENSSL_NPN_NEGOTIATED) return SSL_TLSEXT_ERR_ALERT_FATAL;
    *out = selected;
    return SSL_TLSEXT_ERR_OK;
}

static int check_name(SSL *ssl, int *alert, void *arg) {
    ht_context *c = arg;
    const char *name = SSL_get_servername(ssl, TLSEXT_NAMETYPE_host_name);
    if (name && !strcasecmp(name, c->name)) return SSL_TLSEXT_ERR_OK;
    *alert = SSL_AD_UNRECOGNIZED_NAME;
    return SSL_TLSEXT_ERR_ALERT_FATAL;
}

static void info(const SSL *ssl, int where, int value) {
    ht_connection *s = SSL_get_app_data(ssl);
    if (s && (where & SSL_CB_ALERT) && (value & 255)) s->alert = value & 255;
}

static int remember(SSL *ssl, SSL_SESSION *session) {
    ht_connection *s = SSL_get_app_data(ssl);
    if (s && !s->owner->hybrid && SSL_version(ssl) == TLS1_3_VERSION && SSL_SESSION_has_ticket(session)) {
        SSL_SESSION_free(s->ticket);
        s->ticket = SSL_SESSION_dup(session);
    }
    return 0;
}

static int require_alpn(SSL *ssl, int *alert, void *arg) {
    (void)arg;
    const unsigned char *p;
    size_t n;
    if (SSL_client_hello_get0_ext(ssl, TLSEXT_TYPE_application_layer_protocol_negotiation,
                                  &p, &n)) return SSL_CLIENT_HELLO_SUCCESS;
    *alert = SSL_AD_NO_APPLICATION_PROTOCOL;
    return SSL_CLIENT_HELLO_ERROR;
}

static X509 *certificate(ht_input der) {
    if (!der.p || !der.n || der.n > LONG_MAX) return NULL;
    const unsigned char *p = der.p;
    X509 *cert = d2i_X509(NULL, &p, (long)der.n);
    if (p != der.p + der.n) {
        X509_free(cert);
        return NULL;
    }
    return cert;
}

void ht_destroy(ht_context *c) {
    if (!c) return;
    SSL_CTX_free(c->ctx);
#if OPENSSL_VERSION_NUMBER < 0x30500000L
    if (c->provider) OSSL_PROVIDER_unload(c->provider);
    if (c->base) OSSL_PROVIDER_unload(c->base);
    OSSL_LIB_CTX_free(c->libctx);
#endif
    OPENSSL_free(c->alpn);
    OPENSSL_free(c);
}

ht_context *ht_create(const ht_config *cfg) {
    if (!cfg || (cfg->role != HT_SERVER && cfg->role != HT_CLIENT) ||
        (cfg->profile != 0x0100 && cfg->profile != 0x0101) ||
        (cfg->profile == 0x0101 && cfg->min_version != TLS1_3_VERSION) ||
        cfg->min_version < TLS1_2_VERSION ||
        cfg->min_version > cfg->max_version || cfg->max_version > TLS1_3_VERSION ||
        (unsigned)cfg->auth > HT_REQUIRED || (cfg->role == HT_CLIENT && cfg->auth != HT_NO_CLIENT_CERT) ||
        !dns_name(cfg->dns_name) || !protocols(cfg->alpn) ||
        (cfg->root_count && !cfg->roots) ||
        (!cfg->root_count && (cfg->role == HT_CLIENT || cfg->auth != HT_NO_CLIENT_CERT))) return NULL;
    ht_context *c = OPENSSL_zalloc(sizeof *c);
    if (!c) return NULL;
    c->server = cfg->role == HT_SERVER;
    memcpy(c->name, cfg->dns_name.p, cfg->dns_name.n);
    c->alpn_len = (unsigned)cfg->alpn.n;
    c->alpn = OPENSSL_memdup(cfg->alpn.p, cfg->alpn.n);
    c->hybrid = cfg->profile == 0x0101;
#if OPENSSL_VERSION_NUMBER < 0x30500000L
    if (c->hybrid) {
        c->libctx = OSSL_LIB_CTX_new();
        if (!c->libctx || !OSSL_PROVIDER_add_builtin(c->libctx, "hirsel", ht_hybrid_init) ||
            !(c->base = OSSL_PROVIDER_load(c->libctx, "default")) ||
            !(c->provider = OSSL_PROVIDER_load(c->libctx, "hirsel"))) goto fail;
    }
#endif
    c->ctx = SSL_CTX_new_ex(c->libctx, NULL, TLS_method());
    if (!c->ctx || !c->alpn ||
        !SSL_CTX_set_min_proto_version(c->ctx, cfg->min_version) ||
        !SSL_CTX_set_max_proto_version(c->ctx, cfg->max_version) ||
        !SSL_CTX_set_max_early_data(c->ctx, 0) ||
        !SSL_CTX_set_num_tickets(c->ctx, 0) ||
        !SSL_CTX_set_ciphersuites(c->ctx, c->hybrid ? "TLS_AES_256_GCM_SHA384" :
            "TLS_AES_256_GCM_SHA384:TLS_AES_128_GCM_SHA256:TLS_CHACHA20_POLY1305_SHA256") ||
        !SSL_CTX_set_cipher_list(c->ctx, "ECDHE+AESGCM:ECDHE+CHACHA20")) goto fail;
    if (!SSL_CTX_set1_groups_list(c->ctx, c->hybrid ? "X25519MLKEM768" : "X25519")) goto fail;
    SSL_CTX_set_options(c->ctx, SSL_OP_NO_RENEGOTIATION | SSL_OP_NO_COMPRESSION);
    SSL_CTX_set_session_cache_mode(c->ctx, c->server || c->hybrid ? SSL_SESS_CACHE_OFF :
                                   SSL_SESS_CACHE_CLIENT | SSL_SESS_CACHE_NO_INTERNAL_STORE);
    SSL_CTX_set_info_callback(c->ctx, info);
    for (size_t i = 0; i < cfg->root_count; ++i) {
        X509 *cert = certificate(cfg->roots[i]);
        int ok = cert && X509_STORE_add_cert(SSL_CTX_get_cert_store(c->ctx), cert);
        X509_free(cert);
        if (!ok) goto fail;
    }
    int mode = SSL_VERIFY_PEER;
    if (c->server) {
        if (cfg->auth == HT_NO_CLIENT_CERT) mode = SSL_VERIFY_NONE;
        if (cfg->auth == HT_REQUIRED) mode |= SSL_VERIFY_FAIL_IF_NO_PEER_CERT;
        SSL_CTX_set_alpn_select_cb(c->ctx, choose, c);
        SSL_CTX_set_client_hello_cb(c->ctx, require_alpn, NULL);
        SSL_CTX_set_tlsext_servername_callback(c->ctx, check_name);
        SSL_CTX_set_tlsext_servername_arg(c->ctx, c);
        if (!SSL_CTX_set_session_id_context(c->ctx, (const unsigned char *)"hirsel", 6)) goto fail;
    } else {
        SSL_CTX_sess_set_new_cb(c->ctx, remember);
        if (SSL_CTX_set_alpn_protos(c->ctx, c->alpn, c->alpn_len)) goto fail;
    }
    SSL_CTX_set_verify(c->ctx, mode, NULL);
    return c;
fail:
    ht_destroy(c);
    return NULL;
}

int ht_import_key(ht_context *c, const ht_input *chain, size_t count, ht_input der) {
    if (!c || c->frozen || c->identity || !chain || !count || !der.p || !der.n ||
        der.n > LONG_MAX) return 0;
    const unsigned char *p = der.p;
    PKCS8_PRIV_KEY_INFO *info = d2i_PKCS8_PRIV_KEY_INFO(NULL, &p, (long)der.n);
    EVP_PKEY *key = info && p == der.p + der.n ? EVP_PKCS82PKEY(info) : NULL;
    PKCS8_PRIV_KEY_INFO_free(info);
    X509 *leaf = certificate(chain[0]);
    STACK_OF(X509) *intermediates = sk_X509_new_null();
    int ok = key && leaf && intermediates && X509_check_private_key(leaf, key);
    for (size_t i = 1; ok && i < count; ++i) {
        X509 *x = certificate(chain[i]);
        if (!x || !sk_X509_push(intermediates, x)) {
            X509_free(x);
            ok = 0;
        }
    }
    if (ok) ok = SSL_CTX_use_cert_and_key(c->ctx, leaf, key, intermediates, 0) == 1;
    sk_X509_pop_free(intermediates, X509_free);
    X509_free(leaf);
    EVP_PKEY_free(key);
    c->identity = ok;
    return ok;
}

void ht_free(ht_connection *s) {
    if (!s) return;
    SSL_free(s->ssl);
    SSL_SESSION_free(s->ticket);
    BIO_free(s->network);
    OPENSSL_free(s);
}

ht_connection *ht_connect(ht_context *c) {
    if (!c || (c->server && !c->identity)) return NULL;
    ht_connection *s = OPENSSL_zalloc(sizeof *s);
    if (!s) return NULL;
    s->owner = c;
    s->ssl = SSL_new(c->ctx);
    BIO *internal = NULL;
    if (!s->ssl || !SSL_set_app_data(s->ssl, s) ||
        !BIO_new_bio_pair(&internal, 32768, &s->network, 32768)) goto fail;
    SSL_set_bio(s->ssl, internal, internal);
    SSL_set_mode(s->ssl, SSL_MODE_ENABLE_PARTIAL_WRITE | SSL_MODE_ACCEPT_MOVING_WRITE_BUFFER);
    if (c->server) SSL_set_accept_state(s->ssl);
    else {
        SSL_set_connect_state(s->ssl);
        SSL_set_hostflags(s->ssl, X509_CHECK_FLAG_NEVER_CHECK_SUBJECT | X509_CHECK_FLAG_NO_PARTIAL_WILDCARDS);
        if (!SSL_set_tlsext_host_name(s->ssl, c->name) || !SSL_set1_host(s->ssl, c->name)) goto fail;
    }
    c->frozen = 1;
    return s;
fail:
    ht_free(s);
    return NULL;
}

static uint16_t named_group(SSL *ssl) {
#if OPENSSL_VERSION_NUMBER >= 0x30500000L
    const char *group = SSL_get0_group_name(ssl);
    if (group && !strcmp(group, "X25519MLKEM768")) return 0x11ec;
#endif
    switch (SSL_get_negotiated_group(ssl)) {
#if OPENSSL_VERSION_NUMBER < 0x30500000L
    case TLSEXT_nid_unknown | 0x11ec: return 0x11ec;
#endif
    case NID_X25519: return 29;
    case NID_X448: return 30;
    case NID_X9_62_prime256v1: return 23;
    case NID_secp384r1: return 24;
    case NID_secp521r1: return 25;
    default: return 0;
    }
}

int ht_negotiated(ht_connection *s, ht_parameters *params) {
    if (!s || !params || !s->ready || s->failed) return 0;
    const unsigned char *alpn;
    unsigned n;
    SSL_get0_alpn_selected(s->ssl, &alpn, &n);
    const char *name = SSL_get_servername(s->ssl, TLSEXT_NAMETYPE_host_name);
    *params = (ht_parameters){
        .version = SSL_version(s->ssl),
        .cipher = SSL_CIPHER_get_protocol_id(SSL_get_current_cipher(s->ssl)),
        .group = named_group(s->ssl),
        .resumed = SSL_session_reused(s->ssl),
        .alpn = {alpn, n}, .sni = {(const uint8_t *)name, name ? strlen(name) : 0}
    };
    return 1;
}

size_t ht_peer_der(ht_connection *s, size_t i, ht_output out) {
    if (!s || !s->ready || s->failed || i > INT_MAX) return 0;
    STACK_OF(X509) *chain = SSL_get0_verified_chain(s->ssl);
    X509 *cert = chain ? sk_X509_value(chain, (int)i) : NULL;
    if (!cert && !i) cert = SSL_get0_peer_certificate(s->ssl);
    if (!cert) return 0;
    int n = i2d_X509(cert, NULL);
    if (n <= 0) return 0;
    if ((size_t)n <= out.n && out.p && i2d_X509(cert, &out.p) != n) return 0;
    return (size_t)n;
}

ht_result ht_drain(ht_connection *s, ht_output wire) {
    ht_result r = {.status = HT_ERROR};
    if (!s || (wire.n && !wire.p)) return r;
    if (wire.n && BIO_ctrl_pending(s->network) &&
        !BIO_read_ex(s->network, wire.p, wire.n, &r.wire_produced)) return r;
    r.status = BIO_ctrl_pending(s->network) ? HT_NEED_OUTPUT : HT_READY;
    return r;
}

enum operation { HANDSHAKE, OPEN, SEAL, CLOSE, ISSUE };

static ht_result step(ht_connection *s, enum operation op, ht_input in, ht_output out,
                      ht_output wire) {
    ht_result r = {.status = HT_ERROR};
    if (!s || s->failed || (in.n && !in.p) || (wire.n && !wire.p) || (out.n && !out.p) ||
        (op != HANDSHAKE && !s->ready)) return r;
    if (BIO_ctrl_pending(s->network)) {
        r.status = HT_NEED_OUTPUT;
        return r;
    }
    if (op == OPEN && !out.n) {
        r.status = HT_NEED_OUTPUT;
        return r;
    }
    if (op != SEAL && in.n && BIO_ctrl_get_write_guarantee(s->network) &&
        !BIO_write_ex(s->network, in.p, in.n, &r.consumed)) return r;
    ERR_clear_error();
    int rc;
    s->started = 1;
    switch (op) {
    case HANDSHAKE:
        rc = SSL_do_handshake(s->ssl);
        if (rc == 1) {
            const unsigned char *protocol;
            unsigned n;
            SSL_get0_alpn_selected(s->ssl, &protocol, &n);
            if (!n || SSL_get_verify_result(s->ssl) != X509_V_OK ||
                (s->owner->hybrid && (SSL_version(s->ssl) != TLS1_3_VERSION ||
                 named_group(s->ssl) != 0x11ec || SSL_session_reused(s->ssl) ||
                 SSL_CIPHER_get_protocol_id(SSL_get_current_cipher(s->ssl)) != 0x1302))) {
                s->failed = 1;
                return r;
            }
            s->ready = 1;
        }
        break;
    case OPEN:
        rc = SSL_read_ex(s->ssl, out.p, out.n, &r.produced);
        break;
    case SEAL:
        rc = SSL_write_ex(s->ssl, in.p, in.n, &r.consumed);
        break;
    case CLOSE:
        rc = SSL_shutdown(s->ssl);
        break;
    case ISSUE:
        if (s->owner->hybrid || !s->owner->server || SSL_version(s->ssl) != TLS1_3_VERSION ||
            !SSL_new_session_ticket(s->ssl)) return r;
        rc = SSL_do_handshake(s->ssl);
        break;
    default:
        return r;
    }
    if (rc == 1) r.status = op == CLOSE ? HT_CLOSED : HT_READY;
    else if (op == CLOSE && !rc) r.status = HT_NEED_INPUT;
    else {
        switch (SSL_get_error(s->ssl, rc)) {
        case SSL_ERROR_WANT_READ: r.status = HT_NEED_INPUT; break;
        case SSL_ERROR_WANT_WRITE: r.status = HT_NEED_OUTPUT; break;
        case SSL_ERROR_ZERO_RETURN: r.status = HT_CLOSED; break;
        default:
            s->failed = 1;
            r.alert = s->alert;
            r.status = r.alert ? HT_ALERT : HT_ERROR;
        }
    }
    ht_result pending = ht_drain(s, wire);
    r.wire_produced = pending.wire_produced;
    if (pending.status == HT_ERROR) r.status = HT_ERROR;
    if (pending.status == HT_NEED_OUTPUT && r.status == HT_NEED_INPUT) r.status = HT_NEED_OUTPUT;
    return r;
}

ht_result ht_handshake(ht_connection *s, ht_input in, ht_output wire) {
    return step(s, HANDSHAKE, in, (ht_output){0}, wire);
}

ht_result ht_open(ht_connection *s, ht_input in, ht_output out, ht_output wire) {
    return step(s, OPEN, in, out, wire);
}

ht_result ht_seal(ht_connection *s, ht_input in, ht_output wire) {
    return step(s, SEAL, in, (ht_output){0}, wire);
}

ht_result ht_close_notify(ht_connection *s, ht_input in, ht_output wire) {
    return step(s, CLOSE, in, (ht_output){0}, wire);
}

ht_result ht_ticket_issue(ht_connection *s, ht_output wire) {
    return step(s, ISSUE, (ht_input){0}, (ht_output){0}, wire);
}

ht_session *ht_session_export(ht_connection *s) {
    if (!s || s->owner->server || !s->ready || s->failed ||
        SSL_version(s->ssl) != TLS1_3_VERSION) return NULL;
    if (!s->ticket || !SSL_SESSION_is_resumable(s->ticket)) return NULL;
    ht_session *out = OPENSSL_zalloc(sizeof *out);
    if (!out) return NULL;
    out->owner = s->owner;
    out->session = s->ticket;
    s->ticket = NULL;
    return out;
}

int ht_session_import(ht_connection *s, ht_session *ticket) {
    if (!s || s->owner->hybrid || s->started || !ticket || ticket->owner != s->owner || !ticket->session ||
        !SSL_set_session(s->ssl, ticket->session)) return 0;
    SSL_SESSION_free(ticket->session);
    ticket->session = NULL;
    return 1;
}

void ht_session_free(ht_session *ticket) {
    if (!ticket) return;
    SSL_SESSION_free(ticket->session);
    OPENSSL_free(ticket);
}

int ht_ticket_accepted(ht_connection *s) {
    return s && s->ready && !s->failed && SSL_session_reused(s->ssl);
}
