#include <netdb.h>
#include <netinet/in.h>
#include <string.h>
#include <unistd.h>

#include <errno.h>
#include <nss.h>
#include <stdint.h>

/* A hosts provider, selected only in the fixture launcher. libc still sorts
 * the results as it does for an operator-configured NSS service. */
enum nss_status _nss_hirsellaw_gethostbyname4_r(
    const char *name, struct gaih_addrtuple **result, char *buffer,
    size_t length, int *error, int *host_error, int32_t *ttl) {
    if (strcmp(name, "DUP.TEST.") && strcmp(name, "relative") && strcmp(name, "sts.test")) {
        *host_error = HOST_NOT_FOUND;
        return NSS_STATUS_NOTFOUND;
    }
    size_t padding = -(uintptr_t)buffer % _Alignof(struct gaih_addrtuple);
    if (length < padding + 3 * sizeof(struct gaih_addrtuple)) {
        *error = ERANGE;
        *host_error = NETDB_INTERNAL;
        return NSS_STATUS_TRYAGAIN;
    }
    struct gaih_addrtuple *rows = (void *)(buffer + padding);
    memset(rows, 0, 3 * sizeof(*rows));
    rows[0].family = AF_INET6;
    rows[0].addr[3] = htonl(1);
    rows[0].next = &rows[1];
    rows[1] = rows[0];
    rows[1].next = &rows[2];
    rows[2].family = AF_INET;
    rows[2].addr[0] = htonl(0xc0000211);
    if (ttl) *ttl = 0;
    *result = rows;
    (void)write(2, "resolver called\n", 16);
    return NSS_STATUS_SUCCESS;
}
