#include <arpa/inet.h>
#include <assert.h>
#include <openssl/ssl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int select_http(SSL *ssl, const unsigned char **out, unsigned char *len,
                       const unsigned char *in, unsigned int n, void *arg) {
    (void)ssl; (void)arg;
    assert(n == 12 && !memcmp(in, "\002h2\010http/1.1", n));
    *out = in + 4;
    *len = 8;
    return SSL_TLSEXT_ERR_OK;
}

int main(int argc, char **argv) {
    assert(argc == 2);
    SSL_CTX *ctx = SSL_CTX_new(TLS_server_method());
    assert(ctx && SSL_CTX_set_min_proto_version(ctx, TLS1_3_VERSION));
    assert(SSL_CTX_set_ciphersuites(ctx, argv[1]));
    assert(SSL_CTX_use_certificate_file(ctx,"server/alpha.der",SSL_FILETYPE_ASN1));
    assert(SSL_CTX_use_PrivateKey_file(ctx,"server/alpha.p8",SSL_FILETYPE_ASN1));
    assert(SSL_CTX_load_verify_locations(ctx,"server/ca.pem",NULL));
    SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER | SSL_VERIFY_FAIL_IF_NO_PEER_CERT, NULL);
    SSL_CTX_set_alpn_select_cb(ctx, select_http, NULL);
    int listener = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in addr = {.sin_family=AF_INET,.sin_addr.s_addr=htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof addr;
    assert(listener >= 0 && !bind(listener,(void *)&addr,len) && !listen(listener,1));
    assert(!getsockname(listener,(void *)&addr,&len));
    assert(write(1,&addr.sin_port,2) == 2);
    int fd = accept(listener,NULL,NULL);
    SSL *s = SSL_new(ctx);
    assert(fd >= 0 && s && SSL_set_fd(s,fd) && SSL_accept(s) == 1);
    assert(!strcmp(SSL_get_cipher_name(s), argv[1]));
    assert(SSL_get_verify_result(s) == X509_V_OK && SSL_get0_peer_certificate(s));
    assert(!strcmp(SSL_get_servername(s,TLSEXT_NAMETYPE_host_name),"alpha.test"));
    char buf[64];
    assert(SSL_read(s,buf,sizeof buf) == 4 && !memcmp(buf,"ping",4));
    assert(SSL_key_update(s, SSL_KEY_UPDATE_REQUESTED) == 1);
    assert(SSL_write(s,"reply",5) == 5);
    assert(SSL_read(s,buf,sizeof buf) == 4 && !memcmp(buf,"done",4));
    for (int i = 0; i < 17000;) {
        int n = SSL_read(s,buf,sizeof buf);
        assert(n > 0 && i + n <= 17000);
        for (int j = 0; j < n; ++j) assert((unsigned char)buf[j] == i++ % 251);
    }
    int end = SSL_read(s,buf,sizeof buf);
    assert(!end && SSL_get_error(s,end) == SSL_ERROR_ZERO_RETURN);
    SSL_shutdown(s);
    SSL_free(s);
    SSL_CTX_free(ctx);
    close(fd);
    close(listener);
    return 0;
}
