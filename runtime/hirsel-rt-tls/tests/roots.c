#include "hirsel_tls_provider.h"
#include <assert.h>
#include <stdio.h>
#include <openssl/x509.h>

static int root(void *arg, ht_input der) {
    int *count = arg;
    const unsigned char *p = der.p;
    X509 *x = d2i_X509(NULL, &p, (long)der.n);
    assert(x && p == der.p + der.n);
    X509_free(x);
    ++*count;
    return 1;
}

int main(void) {
    int count = 0;
    assert(ht_linux_roots(root, &count) && count > 0);
    printf("%d Linux trust anchors parsed\n", count);
}
