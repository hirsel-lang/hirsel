#ifndef HIRSEL_TLS_PROVIDER_H
#define HIRSEL_TLS_PROVIDER_H
#include <stddef.h>
#include <stdint.h>

typedef struct ht_context ht_context;
typedef struct ht_connection ht_connection;
typedef struct ht_session ht_session;
typedef struct { const uint8_t *p; size_t n; } ht_input;
typedef struct { uint8_t *p; size_t n; } ht_output;
typedef enum { HT_NEED_INPUT, HT_NEED_OUTPUT, HT_READY, HT_CLOSED, HT_ALERT, HT_ERROR } ht_status;
typedef struct {
    ht_status status;
    size_t consumed, produced, wire_produced;
    unsigned alert;
} ht_result;
typedef enum { HT_CLIENT, HT_SERVER } ht_role;
typedef enum { HT_NO_CLIENT_CERT, HT_OPTIONAL, HT_REQUIRED } ht_client_auth;
typedef struct {
    ht_role role;
    uint16_t profile, min_version, max_version;
    ht_client_auth auth;
    ht_input dns_name, alpn; /* length-prefixed ALPN names in preference order */
    const ht_input *roots; /* DER certificates */
    size_t root_count;
} ht_config;
typedef struct {
    uint16_t version, cipher, group; /* IANA IDs, zero if group unobserved */
    int resumed;
    ht_input alpn, sni; /* borrowed until connection destruction */
} ht_parameters;

/* Separate host operation. DER spans expire on callback return. */
int ht_linux_roots(int (*visit)(void *, ht_input), void *arg);

/* Single owner. Freeze configuration on first connection. The context must
   outlive its connections and sessions. No file descriptors or trust lookups
   in the record path. All spans must be live, disjoint and correctly sized. */
ht_context *ht_create(const ht_config *);
int ht_import_key(ht_context *, const ht_input *chain, size_t count, ht_input pkcs8);
void ht_destroy(ht_context *);
ht_connection *ht_connect(ht_context *);
void ht_free(ht_connection *);
int ht_negotiated(ht_connection *, ht_parameters *);
size_t ht_peer_der(ht_connection *, size_t index, ht_output); /* required size, 0 at end */

/* Each step consumes at most one fragment. Advance by the returned counts.
   Drain all wire output before the next operation, including after alerts.
   Retry the same remaining plaintext after a blocked write. HT_READY means
   the current operation completed, even when further wire bytes await drain. */
ht_result ht_drain(ht_connection *, ht_output wire);
ht_result ht_handshake(ht_connection *, ht_input wire, ht_output flight);
ht_result hirsel_core_tls_advance(ht_connection *, ht_input, ht_output,
                                 ht_result (*drain)(ht_connection *, ht_output),
                                 ht_result (*handshake)(ht_connection *, ht_input, ht_output));
ht_result ht_open(ht_connection *, ht_input wire, ht_output plaintext, ht_output flight);
ht_result ht_seal(ht_connection *, ht_input plaintext, ht_output wire);
ht_result ht_close_notify(ht_connection *, ht_input wire, ht_output flight);
ht_result ht_ticket_issue(ht_connection *, ht_output flight);
/* Opaque single-use client tickets remain bound to their original context. */
ht_session *ht_session_export(ht_connection *);
int ht_session_import(ht_connection *, ht_session *);
void ht_session_free(ht_session *);
int ht_ticket_accepted(ht_connection *);

typedef enum { HT_ED25519, HT_X25519 } ht_algorithm;
typedef enum { HT_AES_GCM, HT_CHACHA20_POLY1305 } ht_cipher;
int ht_generate(ht_algorithm, ht_output secret, ht_output public_key);
int ht_public(ht_algorithm, ht_input secret, ht_output public_key);
int ht_sign(ht_input seed, ht_input message, ht_output signature);
int ht_verify(ht_input public_key, ht_input message, ht_input signature);
int ht_agree(ht_input secret, ht_input peer, ht_output shared);
/* Exact output length. Ciphertext is followed by a 16-byte tag. Authentication
   failure leaves the caller's plaintext buffer untouched. */
int ht_aead_seal(ht_cipher, ht_input key, ht_input nonce, ht_input aad, ht_input body, ht_output);
int ht_aead_open(ht_cipher, ht_input key, ht_input nonce, ht_input aad, ht_input frame, ht_output);
#endif
