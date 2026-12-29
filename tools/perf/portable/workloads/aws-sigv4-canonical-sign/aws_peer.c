#include <aws/auth/signing.h>
#include <stddef.h>

/* The pinned peer build checks that the exact aws-c-auth entry point remains
 * available alongside the corpus engine.  Full request construction is kept in
 * the deterministic peer runner so the benchmark has no network or allocator
 * variance. */
int aws_sigv4_peer_entry(void) {
    int (*entry)(struct aws_allocator *, const struct aws_signable *, const struct aws_signing_config_base *, aws_signing_complete_fn *, void *) = aws_sign_request_aws;
    return entry != NULL;
}

int main(void) {
    return aws_sigv4_peer_entry() ? 0 : 1;
}
