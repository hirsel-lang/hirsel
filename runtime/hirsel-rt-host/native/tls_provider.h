#ifndef HIRSEL_RT_HOST_TLS_PROVIDER_H
#define HIRSEL_RT_HOST_TLS_PROVIDER_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct hirsel_tls_context hirsel_tls_context;
typedef struct hirsel_tls_key hirsel_tls_key;
typedef struct hirsel_tls_connection hirsel_tls_connection;

typedef struct {
    const uint8_t *data;
    uint64_t len;
} hirsel_tls_input;

typedef struct {
    uint8_t *data;
    uint64_t capacity;
} hirsel_tls_output;

enum hirsel_tls_status {
    HIRSEL_TLS_READY = 0,
    HIRSEL_TLS_NEED_INPUT = 1,
    HIRSEL_TLS_NEED_OUTPUT = 2,
    HIRSEL_TLS_CLOSED = 3,
    HIRSEL_TLS_ALERT = 4,
    HIRSEL_TLS_ERROR = 5
};

typedef struct {
    uint64_t consumed;
    uint64_t produced;
    uint32_t status;
    uint32_t detail; /* TLS alert description or provider error, zero otherwise */
} hirsel_tls_result;

enum hirsel_tls_auth {
    HIRSEL_TLS_NO_CLIENT_AUTH = 0,
    HIRSEL_TLS_REQUEST_CLIENT_AUTH = 1,
    HIRSEL_TLS_REQUIRE_CLIENT_AUTH = 2
};

typedef struct {
    uint16_t minimum_version; /* TLS wire versions, inclusive */
    uint16_t maximum_version;
    uint32_t client_auth;
    hirsel_tls_input roots; /* repeated big-endian u24 length and DER certificate */
    hirsel_tls_input alpn;  /* repeated nonzero u8 length and protocol bytes */
    void *user;
    /* Return zero only after filling the entire span or supplying UTC seconds. */
    int32_t (*entropy)(void *user, hirsel_tls_output out);
    int32_t (*time_utc)(void *user, int64_t *seconds);
} hirsel_tls_config;

typedef struct {
    uint16_t version;
    uint16_t cipher_suite;
    uint16_t group;
    uint16_t peer_signature_scheme;
    uint32_t resumed;
    uint32_t peer_verified;
} hirsel_tls_parameters;

/*
 * One serialized owner per handle. Spans are borrowed for one call, disjoint,
 * and nullable only at zero length. No network, filesystem or ambient trust.
 * Constructors copy input, clear *out on failure and return READY or ERROR.
 * Keep callbacks, context and keys live through connection destruction.
 * Keys are PKCS#8 DER with a leaf-first chain in the roots framing. A server
 * requires a key. A client requires a verified peer matching the supplied
 * ASCII DNS name (without a NUL) and may omit its own key.
 *
 * Advance both spans by the returned counts on every status. NEED_OUTPUT
 * drains pending output before consuming more input. NEED_INPUT keeps the
 * unconsumed suffix. READY ends the current operation. CLOSED means orderly
 * shutdown. ALERT and ERROR are terminal. Handshake and close_notify consume
 * and emit TLS wire bytes. Seal consumes plaintext, open emits plaintext.
 * Queries and exports emit bytes without consuming input. Session and ticket
 * bytes are opaque, confidential and scoped to the same provider and profile.
 * Destruction wipes secrets and releases all provider allocation.
 */
typedef struct {
    uint32_t abi_version;
    uint32_t struct_size;
    hirsel_tls_result (*context_new)(const hirsel_tls_config *, hirsel_tls_context **out);
    hirsel_tls_result (*key_import)(hirsel_tls_context *, hirsel_tls_input pkcs8,
                                   hirsel_tls_input chain, hirsel_tls_key **out);
    hirsel_tls_result (*client_new)(hirsel_tls_context *, hirsel_tls_key *,
                                   hirsel_tls_input dns_name, hirsel_tls_connection **out);
    hirsel_tls_result (*server_new)(hirsel_tls_context *, hirsel_tls_key *,
                                   hirsel_tls_connection **out);
    hirsel_tls_result (*handshake)(hirsel_tls_connection *, hirsel_tls_input, hirsel_tls_output);
    hirsel_tls_result (*seal)(hirsel_tls_connection *, hirsel_tls_input, hirsel_tls_output);
    hirsel_tls_result (*open)(hirsel_tls_connection *, hirsel_tls_input, hirsel_tls_output);
    hirsel_tls_result (*peer_chain)(hirsel_tls_connection *, hirsel_tls_output);
    hirsel_tls_result (*negotiated)(hirsel_tls_connection *, hirsel_tls_parameters *,
                                   hirsel_tls_output selected_alpn);
    hirsel_tls_result (*session_import)(hirsel_tls_connection *, hirsel_tls_input);
    hirsel_tls_result (*session_export)(hirsel_tls_connection *, hirsel_tls_output);
    hirsel_tls_result (*ticket_issue)(hirsel_tls_connection *, hirsel_tls_output);
    hirsel_tls_result (*ticket_accept)(hirsel_tls_connection *, hirsel_tls_input);
    hirsel_tls_result (*close_notify)(hirsel_tls_connection *, hirsel_tls_input, hirsel_tls_output);
    void (*connection_free)(hirsel_tls_connection *);
    void (*key_free)(hirsel_tls_key *);
    void (*context_free)(hirsel_tls_context *);
    void (*wipe)(hirsel_tls_output);
} hirsel_tls_provider;

/* Static immutable table. Require version 1, exact size and every slot populated. */
const hirsel_tls_provider *hirsel_core_tls_provider_v1(void);

typedef struct hirsel_crypto_key hirsel_crypto_key;

/*
 * Algorithm identifiers use TLS SignatureScheme, NamedGroup, HashAlgorithm
 * and TLS 1.3 CipherSuite registries respectively. Reject unsupported IDs.
 * Keys use PKCS#8 private DER and SubjectPublicKeyInfo public DER. Signing
 * takes the full message. Verification returns READY only for a valid
 * signature. Agreement validates the peer key for the requested group.
 * HKDF is RFC 5869 extract then expand to exactly the output capacity.
 * Packet AEAD uses the suite's key and nonce lengths, with the tag appended
 * to ciphertext. Never release plaintext on authentication failure.
 * These operations are atomic. On failure report zero counts, leave output
 * untouched and return ERROR or NEED_OUTPUT. Input counts refer to message
 * or packet data. All generated or imported handles require key_free.
 */
typedef struct {
    uint32_t abi_version;
    uint32_t struct_size;
    hirsel_tls_result (*key_generate)(hirsel_tls_context *, uint16_t group,
                                      hirsel_crypto_key **out);
    hirsel_tls_result (*key_import)(hirsel_tls_context *, hirsel_tls_input pkcs8,
                                    hirsel_crypto_key **out);
    hirsel_tls_result (*public_key)(hirsel_crypto_key *, hirsel_tls_output spki);
    hirsel_tls_result (*sign)(hirsel_crypto_key *, uint16_t scheme, hirsel_tls_input message,
                              hirsel_tls_output signature);
    hirsel_tls_result (*verify)(uint16_t scheme, hirsel_tls_input spki, hirsel_tls_input message,
                                hirsel_tls_input signature);
    hirsel_tls_result (*agree)(hirsel_crypto_key *, uint16_t group, hirsel_tls_input peer_spki,
                               hirsel_tls_output shared_secret);
    hirsel_tls_result (*hash)(uint16_t hash, hirsel_tls_input message, hirsel_tls_output digest);
    hirsel_tls_result (*hkdf)(uint16_t hash, hirsel_tls_input salt, hirsel_tls_input ikm,
                              hirsel_tls_input info, hirsel_tls_output key_material);
    hirsel_tls_result (*seal)(uint16_t suite, hirsel_tls_input key, hirsel_tls_input nonce,
                              hirsel_tls_input aad, hirsel_tls_input packet, hirsel_tls_output out);
    hirsel_tls_result (*open)(uint16_t suite, hirsel_tls_input key, hirsel_tls_input nonce,
                              hirsel_tls_input aad, hirsel_tls_input packet, hirsel_tls_output out);
    void (*key_free)(hirsel_crypto_key *);
} hirsel_crypto_provider;

const hirsel_crypto_provider *hirsel_core_crypto_provider_v1(void);

#ifdef __cplusplus
}
#endif
#endif
