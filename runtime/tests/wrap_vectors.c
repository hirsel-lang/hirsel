#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uint8_t byte;
extern void wrap_hmac(const byte *, uint64_t, const void *, uint64_t, byte *);
extern void wrap_block(const byte *, uint64_t, byte *);
extern void wrap_tag(const byte *, const byte *, uint64_t, const byte *, uint64_t, byte *);

typedef struct {
    uint64_t kind, handle, fd, readonly;
    byte *secret;
    uint64_t length, inode, device, policy, holders;
} Binding;
extern void wrap_payload(Binding *, Binding *, const byte *, uint64_t, byte *);
extern void erase_secret(Binding *);

static void decode(byte *p, const char *s) {
    for (; *s; s += 2) assert(sscanf(s,"%2hhx",p++) == 1);
}

int main(void) {
    byte key[32], out[64], expected[64], aad[12], data[114];
    memset(key,11,20);
    wrap_hmac(key,20,"Hi There",8,out);
    decode(expected,"87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cde"
                    "daa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854");
    assert(!memcmp(out,expected,64));
    memset(key,0,32);
    wrap_block(key,0,out);
    decode(expected,"76b8e0ada0f13d90405d6ae55386bd28bdd219b8a08ded1aa836efcc8b770dc7"
                    "da41597c5157488d7724e03fb8d84a376a43b8f41518a11cc387b669b2ee6586");
    assert(!memcmp(out,expected,64));
    static const byte rfc8439_poly1305[32] = {
        0x7b, 0xac, 0x2b, 0x25, 0x2d, 0xb4, 0x47, 0xaf,
        0x09, 0xb6, 0x7a, 0x55, 0xa4, 0xe9, 0x55, 0x84,
        0x0a, 0xe1, 0xd6, 0x73, 0x10, 0x75, 0xd9, 0xeb,
        0x2a, 0x93, 0x75, 0x78, 0x3e, 0xd5, 0x53, 0xff,
    };
    decode(aad,"50515253c0c1c2c3c4c5c6c7");
    decode(data,"d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d6"
                "3dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b36"
                "92ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc"
                "3ff4def08e4b7a9de576d26586cec64b6116");
    wrap_tag(rfc8439_poly1305,aad,sizeof aad,data,sizeof data,out);
    decode(expected,"1ae10b594f09e26a7e902ecbd0600691");
    assert(!memcmp(out,expected,16));
    byte material[33], plain[]="refresh-token-1", blob[98], header[67]="\3\036\0\0\0tls_send(api.example.test) mac";
    memset(header+35,0xa5,32);
    for (int i=0;i<33;i++) material[i]=i;
    Binding kek={.handle=1,.secret=material,.length=32}, payload={.secret=plain,.length=15};
    wrap_payload(&kek,&payload,header,sizeof header,blob);
    decode(expected,"286e04b5b073eb0322cc2b85cf95e65f0fd92b968ff008ffe9853ed4199753");
    assert(!memcmp(blob,header,67) && !memcmp(blob+67,expected,31));
    erase_secret(&kek);
    assert(!kek.handle && !memcmp(material,(byte[33]){0},33));
    puts("RFC 4231 HMAC-SHA512, ChaCha20, RFC 8439 AEAD, opaque wrap envelope and erasure passed");
}
