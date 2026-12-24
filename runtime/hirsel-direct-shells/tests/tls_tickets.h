static const char *const public_suites[] = {
    "TLS_AES_256_GCM_SHA384", "TLS_AES_128_GCM_SHA256", "TLS_CHACHA20_POLY1305_SHA256"
};
enum { TICKET_GROUPS = 6, PUBLIC_SUITES = sizeof public_suites / sizeof *public_suites };

enum TicketCase {
    EMPTY, FUTURE, LONG_CHAIN, FIRST, ROTATE, NEW_KEY, READ_ONLY, EXPIRED, CHANGED_TIME, OTHER_SNI,
    OTHER_LEAF, BAD_BINDER, WRONG_USE, INVALID_HANDLE, NULL_KEYS, NULL_ROWS, BAD_HANDLE, TICKET_CASES
};

// A Direct client against two OpenSSL fronts. `issue` and `older` are the
// ticket keys the front holds. `offers` counts the ClientHellos with a PSK.
// `late` lets every earlier ticket expire first.
enum Variant { SAME, OTHER_NAME, OTHER_ALPN, OTHER_PROFILE, OTHER_ROOTS, PRESENTING };
static const struct ClientCase { int front, issue, older, offers, reused, variant, retry, other_hash, late, tls12; } client_cases[] = {
    {.issue=1, .late=1},
    {.front=1, .issue=1, .offers=1, .reused=1},
    {.front=1, .issue=1, .variant=OTHER_NAME},
    {.front=1, .issue=1, .variant=OTHER_ALPN},
    {.front=1, .issue=1, .variant=OTHER_PROFILE},
    {.front=1, .issue=1, .variant=OTHER_ROOTS},
    {.front=1, .issue=1, .variant=PRESENTING},
    {.issue=2, .older=1, .offers=1, .reused=1},
    {.front=1, .issue=2, .offers=1, .reused=1},
    {.issue=2, .offers=2, .reused=1, .retry=1},
    {.front=1, .issue=3, .offers=1},
    {.issue=3, .offers=1, .reused=1},
    {.front=1, .issue=3, .offers=1, .other_hash=1},
    {.issue=3, .offers=1, .retry=1, .other_hash=1},
    {.front=1, .issue=3, .offers=1, .tls12=1}
};
enum { CLIENT_CASES = sizeof client_cases / sizeof *client_cases, NO_CACHE_CASES = 2 };

// RFC 5929 binding to SHA-256(server/alpha.der), password "pencil".
#define BOUND_FINAL "c=cD10bHMtc2VydmVyLWVuZC1wb2ludCwsizERz8gcYzxR5CAADP5l+VZaXoSZazlL/BQOyhmbxlI=" \
                    ",r=AB,p=7m3oXsHyiqKXoHGMqX8nw4IyB6LjJutvXw2ogPvwIZk="
