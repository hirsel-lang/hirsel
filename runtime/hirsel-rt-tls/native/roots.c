#include "hirsel_tls_provider.h"
#include <openssl/x509.h>

/* The host calls this before creating contexts. No implicit root discovery
   during handshake, or mixing system roots into a private trust scope. */
int ht_linux_roots(int (*visit)(void *, ht_input), void *arg) {
    if (!visit) return 0;
    X509_STORE *store = X509_STORE_new();
    STACK_OF(X509) *certs = NULL;
    if (store && X509_STORE_load_file(store, X509_get_default_cert_file()) == 1)
        certs = X509_STORE_get1_all_certs(store);
    int count = sk_X509_num(certs);
    int ok = count > 0;
    for (int i = 0; ok && i < count; ++i) {
        unsigned char *der = NULL;
        int n = i2d_X509(sk_X509_value(certs, i), &der);
        ok = n > 0 && visit(arg, (ht_input){der, (size_t)n});
        OPENSSL_free(der);
    }
    sk_X509_pop_free(certs, X509_free);
    X509_STORE_free(store);
    return ok;
}
