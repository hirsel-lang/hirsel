// A vector is this header, then the PKCS#8 document, the DER RSAPublicKey, the
// message and the RS256 signature.
enum { SIGNS, MALFORMED, FAULTY };
typedef struct { uint32_t kind, key, public, msg, sig; } Vector;

// Keys that rsa_peer.c issues, by modulus size. COMPOSITE passes every component
// check, but one of its factors is not prime, so its private operation goes wrong.
#define COMPOSITE 2304
static const int issued[] = {2048, 2049, 3072, 4096, 4097, COMPOSITE};

#define PSS "rsa_pss_rsae_sha256:rsa_pss_rsae_sha384:rsa_pss_rsae_sha512"
#define KEY_ERROR (9 | (8UL << 32))
#define PROTOCOL_ERROR (9 | (4UL << 32))

// The hash is the one that signs, or zero when the server refuses with `error`.
static const struct { const char *leaf, *key, *uses, *offer; int hash; uint64_t error; } accepts[] = {
    {"rsa2048", "rsa2048", "tls_serve", "rsa_pss_rsae_sha256", 256, 0},
    {"rsa2048", "rsa2048", "tls_serve", "rsa_pss_rsae_sha384", 384, 0},
    {"rsa2048", "rsa2048", "tls_serve sign(rs256)", "rsa_pss_rsae_sha512", 512, 0},
    {"rsa2049", "rsa2049", "sign(rs256) tls_serve", PSS, 512, 0},
    {"rsa3072", "rsa3072", "tls_serve", "rsa_pss_rsae_sha256", 256, 0},
    {"rsa3072", "rsa3072", "tls_serve", "rsa_pss_rsae_sha384", 384, 0},
    {"rsa3072", "rsa3072", "tls_serve", "rsa_pss_rsae_sha512", 512, 0},
    {"rsa4096", "rsa4096", "tls_serve", "rsa_pss_rsae_sha256", 256, 0},
    {"rsa4096", "rsa4096", "tls_serve", "rsa_pss_rsae_sha384", 384, 0},
    {"rsa4096", "rsa4096", "tls_serve", PSS, 512, 0},
    {"server/alpha-rsa2048", "server/alpha-rsa2048", "tls_serve", PSS, 512, 0},
    {"server/alpha-rsa1024", "server/alpha-rsa1024", "tls_serve", PSS, 0, KEY_ERROR},
    {"rsa4097", "rsa4097", "tls_serve", PSS, 0, KEY_ERROR},
    {"rsa2304", "rsa2304", "tls_serve", PSS, 0, KEY_ERROR},
    {"rsa2048", "server/alpha-rsa2048", "tls_serve", PSS, 0, KEY_ERROR},
    {"rsa2048", "rsa2048", "sign(rs256)", PSS, 0, 1},
    {"rsa2048", "rsa2048", "tls_serve", "RSA+SHA256:ecdsa_secp256r1_sha256", 0, PROTOCOL_ERROR}
};
enum { ACCEPTS = sizeof accepts / sizeof *accepts };

// Client certificates.
static const struct { const char *leaf, *offer; int hash; } presents[] = {
    {"rsa2048", "rsa_pss_rsae_sha256", 256}, {"rsa3072", "rsa_pss_rsae_sha384", 384},
    {"rsa4096", PSS, 512}, {"rsa2304", PSS, 0}
};
enum { PRESENTS = sizeof presents / sizeof *presents };
