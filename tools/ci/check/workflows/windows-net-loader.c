// Linux x86-64 consumer of the Windows Net, Exec, Tasks, Cores, Process and Dir laws. Map the just-built PE away
// from its preferred base and bind its named imports to Microsoft ABI thunks.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <dirent.h>
#include <endian.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <malloc.h>
#include <pthread.h>
#include <stdatomic.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <sys/ioctl.h>
#include <sys/resource.h>
#include <sys/select.h>
#include <sys/stat.h>
#include <unistd.h>
#include <iconv.h>
#include <uchar.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <ucontext.h>
#include <openssl/bn.h>
#include <openssl/ec.h>
#include <openssl/evp.h>
#include <openssl/obj_mac.h>
#include <openssl/pem.h>
#include <openssl/x509.h>

#define WIN __attribute__((ms_abi))
#define CHECK(test) do { \
    if (!(test)) { fprintf(stderr, "line %d: %s\n", __LINE__, #test); exit(1); } \
    ++checks; \
} while (0)

static _Atomic unsigned checks;
static unsigned queries, releases, created, closed, sends, waits, cleanups;
static int last_error, loopback, narrow_guest, task_guest, exec_guest, smoke, pipe_child;
static _Atomic unsigned live_blocks;
static unsigned startup_blocks;
static int cores_guest, process_guest, console_guest, dirs_guest, scoped_guest, provided_guest;
static int served_clock_cores_guest, ambient_guest, ambient_host_guest, connections_guest;
static int served_net_guest;
static int test_guest, test_failure_guest;
static int memory_guest, refuse_growth, refuse_owner, registered, refused;
static unsigned allocation, refuse_at, stop_bytes;
static int key_ops_guest, ml_dsa_guest, pq_guest, scalars_guest, verifiers_guest, tls_crypto_guest, tls_live_guest, udp_group_guest, served_tls_guest;
static int streams_guest;
static unsigned test_report_bytes, test_report_writes;
static void check_parallel(void);
static _Atomic uint64_t ticks = 1;

static WIN uint64_t heap(void) { return 1; }
static WIN char *command_line(void) {
    if (ambient_host_guest) return "windows-ambient-host.exe one two";
    return test_guest
        ? (test_failure_guest
            ? "windows-test-suite-fail.exe suite local/main@0/main/second"
            : "windows-test-suite.exe suite local/main@0/main/main")
        : "windows-probe.exe";
}
static WIN int frequency(uint64_t *v) { *v = 1000000000; return 1; }
static WIN int counter(uint64_t *v) { *v = ticks; return 1; }
// What the key-ops guest must clear. The credential is its own. The two ticket
// PSKs reach it only encrypted, under the key that the first random draw makes.
// Then come the start of the first Argon2id block, from RFC 9106 sections 3.2
// and 3.3 in Python, which a pass of one leaves in place, the shared secret of
// RFC 7748 section 6.1, a password as SASLprep leaves it, and the SaltedPassword,
// ClientKey and ServerKey of RFC 7677 section 3 in Python. No block may still
// hold any of these when the guest gives the block back, nor any private key or
// raw secret of `private`.
static unsigned char ticket_key[32];
static struct { const void *bytes; size_t size; unsigned seen; } held[] = {
    {"alpha host only credential", 26},
    {"the first ticket PSK is 32 bytes", 32},
    {"the second ticket PSK is 48 bytes, for SHA-384..", 48},
    {ticket_key, 0},
    {"\x1e\xab\x84\x0b\x61\xef\xf8\x71\x87\x83\x69\x05\x25\xdc\xfb\x04\x01\x21\x7d\x20\xac\xfe\x86\xa5\x54\x74\x31\x84\xc9\xc9\x17\xfe", 32},
    {"\x4a\x5d\x9d\x5b\xa4\xce\x2d\xe1\x72\x8e\x3b\xf4\x80\x35\x0f\x25\xe0\x7e\x21\xc9\x47\xd1\x9e\x33\x76\xf0\x9b\x3c\x1e\x16\x17\x42", 32},
    {"IX only in the scratch", 22},
    {"\xc4\xa4\x95\x10\x32\x3a\xb4\xf9\x52\xca\xc1\xfa\x99\x44\x19\x39\xe7\x8e\xa7\x4d\x6b\xe8\x1d\xdf\x70\x96\xe8\x75\x13\xdc\x61\x5d", 32},
    {"\xa6\x0f\xc9\x23\xd6\x7e\x86\x44\xa9\x2d\x16\xb9\x6e\xda\x5e\xf4\x65\x6b\x0c\x72\x5c\x48\x43\x74\xbe\x25\x53\x55\x76\x99\x6e\x8b", 32},
    {"\xc1\xf3\xcb\xc1\xc1\x3a\x9d\x35\xa1\x4c\x09\x90\xee\xd9\x76\x29\xea\x22\x58\x63\xe5\x66\xa4\x31\x4a\xb9\x9f\x3f\x00\xe5\xd9\xd5", 32},
};
#define HELD (sizeof held / sizeof *held)
// Every key that the system drew once the guest had a NIST key, as a ticket has
// a public draw of the same size. Also every raw NIST secret in both byte orders,
// what SHA-512 makes of an Ed25519 key, whose first part is clamped at its ends,
// and the primes of an RSA key with the low byte first, as only the runtime
// holds them.
static struct private { unsigned char bytes[48]; size_t size; int raw; } private[4096];
static size_t privates;
// By their first two bytes, which secrets there are, so that a block is read once.
static unsigned char starts[65536];
// The same of each word of a secret in either byte order, for a look at the stack.
static unsigned char words[65536];
// Whether a drawn key and a raw secret of each size was in a block at some time.
static int in_block[2][2];
static unsigned points_made;
static void make_private(const unsigned char *bytes, size_t size, int raw) {
    for (size_t n = 0; n < privates; ++n)
        if (private[n].size == size && private[n].raw == raw && !memcmp(private[n].bytes, bytes, size)) return;
    CHECK(privates < sizeof private / sizeof *private && size <= sizeof private->bytes);
    struct private *it = private + privates++;
    memcpy(it->bytes, bytes, it->size = size);
    it->raw = raw;
    starts[bytes[0] | bytes[1] << 8] = 1;
    for (size_t part = size == 30; part < size / 8; ++part) {
        uint64_t word;
        memcpy(&word, bytes + 8 * part - (size == 30), 8);
        words[word & 65535] = words[__builtin_bswap64(word) & 65535] = 1;
    }
}
static int private_in(const unsigned char *p, size_t size) {
    for (size_t at = 0; at + 1 < size; ++at)
        for (size_t n = 0; starts[p[at] | p[at + 1] << 8] && n < privates; ++n)
            if (size - at >= private[n].size && !memcmp(p + at, private[n].bytes, private[n].size)) return 1;
    return 0;
}
// The PQ guest's draws are the bytes 0, 1, 2 and so on. A FIPS 203 and RFC 7748
// written in Python from their texts makes from them the key material of the
// hybrid and of ML-KEM-1024, each followed by what a client gets when bit 0 of
// byte 0 or of byte 1080 of the server's answer is changed.
static struct { const char *bytes; size_t size; unsigned seen; } material[] = {
    {"\x42\xf5\x58\xb0\xbc\x5d\x70\x0a\x91\x1b\x0f\xc6\x7f\x62\x37\x6f\x7a\xee\x46\x67\xf1\x96\x9e\x03\xf1\x8b\xdf\xdf\x3c\x59\xfb\xdc"
     "\x04\xc3\x04\xfb\x1c\xa8\x3c\xee\x75\xe2\x06\x34\x42\x31\xf3\x37\x97\xe0\x7d\x99\x29\xdb\x67\x09\x94\xb7\xc6\xfb\xeb\x1d\xc2\x55", 64},
    {"\x9e\x51\x56\x2e\x9a\x58\x1c\x5c\x19\x71\x0d\xd3\x15\x7c\x05\x82\xed\xe6\x8f\xfb\xf0\x76\x9e\xc5\x3a\xd7\xe4\x39\xd1\xa9\xbe\xec"
     "\x04\xc3\x04\xfb\x1c\xa8\x3c\xee\x75\xe2\x06\x34\x42\x31\xf3\x37\x97\xe0\x7d\x99\x29\xdb\x67\x09\x94\xb7\xc6\xfb\xeb\x1d\xc2\x55", 64},
    {"\x73\x81\x78\x20\xf4\xc6\x21\x0d\xf5\x1c\xb7\x8d\x24\xc7\x55\x4b\x4d\x15\xa4\x08\x3f\x05\xb0\xad\x42\xe8\x08\x20\x95\x68\x67\x2c"
     "\x04\xc3\x04\xfb\x1c\xa8\x3c\xee\x75\xe2\x06\x34\x42\x31\xf3\x37\x97\xe0\x7d\x99\x29\xdb\x67\x09\x94\xb7\xc6\xfb\xeb\x1d\xc2\x55", 64},
    {"\x73\x8a\x88\xcd\x9a\x25\x86\x1e\x9a\x37\xc6\x5a\x67\xec\x1b\x39\xf0\x69\xae\xd9\x64\x6e\xde\x89\x41\x0a\xce\x47\xa9\x6a\x9b\x57", 32},
    {"\x43\x30\x19\x4f\x74\x2a\x4b\xa7\x5a\x49\x6a\x26\xfa\x17\x69\x70\xe7\x99\x07\xa3\x6d\xf3\xf6\x98\x84\xc6\x3a\x16\x64\x03\x62\x99", 32},
    {"\x86\x07\x40\xb4\xc9\x46\x8e\xe0\xba\xff\xa5\x75\x09\x33\xff\x9e\xb8\xe3\xa4\x13\x90\x58\x23\x09\x00\xb8\xe1\x30\x5a\x18\x8e\x31", 32},
};
#define MATERIAL (sizeof material / sizeof *material)
// What the guest must also clear: the seeds, then for each group the seed of its
// key's noise, the coins and the start of the encoded secret.
static const char *const pq_secrets[] = {
    "\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1a\x1b\x1c\x1d\x1e\x1f",
    "\x20\x21\x22\x23\x24\x25\x26\x27\x28\x29\x2a\x2b\x2c\x2d\x2e\x2f\x30\x31\x32\x33\x34\x35\x36\x37\x38\x39\x3a\x3b\x3c\x3d\x3e\x3f",
    "\x40\x41\x42\x43\x44\x45\x46\x47\x48\x49\x4a\x4b\x4c\x4d\x4e\x4f\x50\x51\x52\x53\x54\x55\x56\x57\x58\x59\x5a\x5b\x5c\x5d\x5e\x5f",
    "\x3b\xe6\x52\xe1\xc6\x2c\x09\xcc\xd0\x84\x94\xaa\x24\xd1\x18\xe2\x21\xce\x1d\xcd\xea\xaa\x72\x8c\x10\x13\xd9\xee\x1a\xb3\x7d\x5b",
    "\x41\x47\xa6\x9a\xed\x98\x1c\x0b\xb9\xf0\x1c\x5f\x4a\xc6\x1b\x24\x2a\x7c\x7e\x07\x10\xc2\xfd\x87\x15\x37\x9b\x92\x25\xdc\x90\x85",
    "\x27\xd2\xa7\x7f\x33\x75\x6f\x61\x20\x8e\xf1\x13\xab\xe8\x25\x95\x87\x3d\x4a\xbc\x73\x0e\x5b\x5d\x67\x95\x29\xbf\x6a\x4c\xeb\x63",
    "\xe7\xd3\x7f\x4d\xe0\xd8\x1f\xc6\xf4\x90\x1f\x5d\x8b\x9c\x83\x4c\x58\x1f\x78\x09\x72\x49\x78\x37\x9a\x05\x94\xb7\x0b\x6f\x71\x77",
    "\xea\x95\x39\x8d\x61\x1b\xa2\x44\x87\x6b\xc1\xaa\x2f\xab\xe4\xa4\xab\x6f\xe4\x1e\x3c\x80\x22\x3d\x00\xf2\x47\xd6\x95\x98\xf9\xce",
    "\xf7\x7b\x7f\x6b\x15\xc7\x3f\xe2\xcc\x54\x6b\x67\xfb\x77\x4c\xa1\x9b\x42\xcd\x46\x3e\xa9\xfb\xb9\x84\xca\x47\x7a\x77\xb6\xc7\x10",
};
// The first seed is also what published TLS vectors give as a public value, so the
// TLS guest starts at the second.
static void pq_start(size_t first) {
    for (size_t n = 0; n < MATERIAL; ++n)
        for (size_t at = 0; at < material[n].size; at += 32)
            make_private((const unsigned char *)material[n].bytes + at, 32, 0);
    for (size_t n = first; n < sizeof pq_secrets / sizeof *pq_secrets; ++n)
        make_private((const unsigned char *)pq_secrets[n], 32, 0);
}
// The TLS guest runs the published traces. A Python HKDF, HMAC and X25519 make
// from them these secrets, each of which must come up as a key, as an input or as
// an output of the system's cryptography, and none of which may be left behind.
static struct { const char *bytes; size_t size; const char *name; unsigned seen; } traced[] = {
    {"\x8b\xd4\x05\x4f\xb5\x5b\x9d\x63\xfd\xfb\xac\xf9\xf0\x4b\x9f\x0d\x35\xe6\xd6\x3f\x53\x75\x63\xef\xd4\x62\x72\x90\x0f\x89\x49\x2d", 32, "agreement", 0},
    {"\x1d\xc8\x26\xe9\x36\x06\xaa\x6f\xdc\x0a\xad\xc1\x2f\x74\x1b\x01\x04\x6a\xa6\xb9\x9f\x69\x1e\xd2\x21\xa9\xf0\xca\x04\x3f\xbe\xac", 32, "handshake secret", 0},
    {"\xb3\xed\xdb\x12\x6e\x06\x7f\x35\xa7\x80\xb3\xab\xf4\x5e\x2d\x8f\x3b\x1a\x95\x07\x38\xf5\x2e\x96\x00\x74\x6a\x0e\x27\xa5\x5a\x21", 32, "c hs traffic", 0},
    {"\xb8\x0a\xd0\x10\x15\xfb\x2f\x0b\xd6\x5f\xf7\xd4\xda\x5d\x6b\xf8\x3f\x84\x82\x1d\x1f\x87\xfd\xc7\xd3\xc7\x5b\x5a\x7b\x42\xd9\xc4", 32, "c finished", 0},
    {"\xdb\xfa\xa6\x93\xd1\x76\x2c\x5b\x66\x6a\xf5\xd9\x50\x25\x8d\x01", 16, "c hs key", 0},
    {"\xb6\x7b\x7d\x69\x0c\xc1\x6c\x4e\x75\xe5\x42\x13\xcb\x2d\x37\xb4\xe9\xc9\x12\xbc\xde\xd9\x10\x5d\x42\xbe\xfd\x59\xd3\x91\xad\x38", 32, "s hs traffic", 0},
    {"\x00\x8d\x3b\x66\xf8\x16\xea\x55\x9f\x96\xb5\x37\xe8\x85\xc3\x1f\xc0\x68\xbf\x49\x2c\x65\x2f\x01\xf2\x88\xa1\xd8\xcd\xc1\x9f\xc8", 32, "s finished", 0},
    {"\x3f\xce\x51\x60\x09\xc2\x17\x27\xd0\xf2\xe4\xe8\x6e\xe4\x03\xbc", 16, "s hs key", 0},
    {"\x18\xdf\x06\x84\x3d\x13\xa0\x8b\xf2\xa4\x49\x84\x4c\x5f\x8a\x47\x80\x01\xbc\x4d\x4c\x62\x79\x84\xd5\xa4\x1d\xa8\xd0\x40\x29\x19", 32, "master secret", 0},
    {"\x9e\x40\x64\x6c\xe7\x9a\x7f\x9d\xc0\x5a\xf8\x88\x9b\xce\x65\x52\x87\x5a\xfa\x0b\x06\xdf\x00\x87\xf7\x92\xeb\xb7\xc1\x75\x04\xa5", 32, "c ap traffic", 0},
    {"\x17\x42\x2d\xda\x59\x6e\xd5\xd9\xac\xd8\x90\xe3\xc6\x3f\x50\x51", 16, "c ap key", 0},
    {"\xa1\x1a\xf9\xf0\x55\x31\xf8\x56\xad\x47\x11\x6b\x45\xa9\x50\x32\x82\x04\xb4\xf4\x4b\xfb\x6b\x3a\x4b\x4f\x1f\x3f\xcb\x63\x16\x43", 32, "s ap traffic", 0},
    {"\x9f\x02\x28\x3b\x6c\x9c\x07\xef\xc2\x6b\xb9\xf2\xac\x92\xe3\x56", 16, "s ap key", 0},
    {"\x7d\xf2\x35\xf2\x03\x1d\x2a\x05\x12\x87\xd0\x2b\x02\x41\xb0\xbf\xda\xf8\x6c\xc8\x56\x23\x1f\x2d\x5a\xba\x46\xc4\x34\xec\x19\x6c", 32, "resumption master", 0},
    {"\xfc\xdf\xcc\x72\x72\x5a\xae\xe4\x8b\xf6\x4e\x4f\xd8\xb7\x49\xcd\xbd\xba\xb3\x9d\x90\xda\x0b\x26\xe2\x24\x5c\xa6\xea\x16\x72\x07", 32, "c ap traffic 1", 0},
    {"\x38\x79\xd8\x2f\x5f\x14\x05\x6e\x62\x3f\x2c\xe5\xbf\xc6\x6f\xce", 16, "its key", 0},
    {"\x87\x97\x25\x46\xec\xaf\xeb\x08\x78\x96\xe3\x80\x84\x2a\x1e\xb7\x64\xb9\xb8\x79\x65\x95\xe0\xb5\xda\x16\x9f\x4f\xea\x4e\xa6\x72", 32, "PSK 00 01", 0},
    {"\x4e\xcd\x0e\xb6\xec\x3b\x4d\x87\xf5\xd6\x02\x8f\x92\x2c\xa4\xc5\x85\x1a\x27\x7f\xd4\x13\x11\xc9\xe6\x2d\x2c\x94\x92\xe1\xc4\xf3", 32, "PSK", 0},
    {"\x9b\x21\x88\xe9\xb2\xfc\x6d\x64\xd7\x1d\xc3\x29\x90\x0e\x20\xbb\x41\x91\x50\x00\xf6\x78\xaa\x83\x9c\xbb\x79\x7c\xb7\xd8\x33\x2c", 32, "early secret", 0},
    {"\x69\xfe\x13\x1a\x3b\xba\xd5\xd6\x3c\x64\xee\xbc\xc3\x0e\x39\x5b\x9d\x81\x07\x72\x6a\x13\xd0\x74\xe3\x89\xdb\xc8\xa4\xe4\x72\x56", 32, "binder key", 0},
    {"\x55\x88\x67\x3e\x72\xcb\x59\xc8\x7d\x22\x0c\xaf\xfe\x94\xf2\xde\xa9\xa3\xb1\x60\x9f\x7d\x50\xe9\x0a\x48\x22\x7d\xb9\xed\x7e\xaa", 32, "its finished", 0},
    {"\xf4\x41\x94\x75\x6f\xf9\xec\x9d\x25\x18\x06\x35\xd6\x6e\xa6\x82\x4c\x6a\xb3\xbf\x17\x99\x77\xbe\x37\xf7\x23\x57\x0e\x7c\xcb\x2e", 32, "second agreement", 0},
    {"\x00\x5c\xb1\x12\xfd\x8e\xb4\xcc\xc6\x23\xbb\x88\xa0\x7c\x64\xb3\xed\xe1\x60\x53\x63\xfc\x7d\x0d\xf8\xc7\xce\x4f\xf0\xfb\x4a\xe6", 32, "second handshake secret", 0},
    {"\x2f\xaa\xc0\x8f\x85\x1d\x35\xfe\xa3\x60\x4f\xcb\x4d\xe8\x2d\xc6\x2c\x9b\x16\x4a\x70\x97\x4d\x04\x62\xe2\x7f\x1a\xb2\x78\x70\x0f", 32, "second c hs traffic", 0},
    {"\x5a\xce\x39\x4c\x26\x98\x0d\x58\x12\x43\xf6\x27\xd1\x15\x0a\xe2\x7e\x37\xfa\x52\x36\x4e\x0a\x7f\x20\xac\x68\x6d\x09\xcd\x0e\x8e", 32, "second c finished", 0},
    {"\xfe\x92\x7a\xe2\x71\x31\x2e\x8b\xf0\x27\x5b\x58\x1c\x54\xee\xf0\x20\x45\x0d\xc4\xec\xff\xaa\x05\xa1\xa3\x5d\x27\x51\x8e\x78\x03", 32, "second s hs traffic", 0},
    {"\x4b\xb7\x4c\xae\x7a\x5d\xc8\x91\x46\x04\xc0\xbf\xbe\x2f\x0c\x06\x23\x96\x88\x39\x22\xbe\xc8\xa1\x5e\x2a\x9b\x53\x2a\x5d\x39\x2c", 32, "second s finished", 0},
    {"\xe2\xd3\x2d\x4e\xd6\x6d\xd3\x78\x97\xa0\xe8\x0c\x84\x10\x75\x03\xce\x58\xbf\x8a\xad\x4c\xb5\x5a\x50\x02\xd7\x7e\xcb\x89\x0e\xce", 32, "second master secret", 0},
    {"\x2a\xbb\xf2\xb8\xe3\x81\xd2\x3d\xbe\xbe\x1d\xd2\xa7\xd1\x6a\x8b\xf4\x84\xcb\x49\x50\xd2\x3f\xb7\xfb\x7f\xa8\x54\x70\x62\xd9\xa1", 32, "second c ap traffic", 0},
    {"\xcc\x21\xf1\xbf\x8f\xeb\x7d\xd5\xfa\x50\x5b\xd9\xc4\xb4\x68\xa9\x98\x4d\x55\x4a\x99\x3d\xc4\x9e\x6d\x28\x55\x98\xfb\x67\x26\x91", 32, "second s ap traffic", 0},
    {"\x5e\x95\xbd\xf1\xf8\x90\x05\xea\x2e\x9a\xa0\xba\x85\xe7\x28\xe3\xc1\x9c\x5f\xe0\xc6\x99\xe3\xf5\xbe\xe5\x9f\xae\xbd\x0b\x54\x06", 32, "second resumption master", 0},
    {"\xd3\xa2\x4f\xd0\x46\xd8\xb5\xb0\x94\xd4\xf7\xd9\x56\xf8\xa9\x51\x27\x2b\x66\x0e\xee\x3a\xcc\x46\xa5\x2a\x86\x21\x9a\xa2\xa3\x69", 32, "second PSK", 0},
    {"\x3f\xbb\xe6\xa6\x0d\xeb\x66\xc3\x0a\x32\x79\x5a\xba\x0e\xff\x7e\xaa\x10\x10\x55\x86\xe7\xbe\x5c\x09\x67\x8d\x63\xb6\xca\xab\x62", 32, "early traffic", 0},
    {"\x47\x79\xe9\x1f\x01\xaa\x27\x7a\xc9\x4c\xd4\x89\xd9\xd4\xc3\x18\x57\xe8\x6c\x2d\x82\x79\x86\x5d\x86\xed\xa9\x32\x38\x66\x00\xb9", 32, "its packet key", 0},
    {"\x63\x96\xcd\x15\xe8\xf6\xec\x5d\x62\x96\x01\x5d\xa0\xbc\x1f\xae\x6d\x59\x07\x0a\xc9\x10\x7d\x3a\x64\xd2\x26\x70\x1d\x2f\x3f\x45", 32, "its mask key", 0},
    {"\x1a\xcc\x1d\xf6\x0a\x49\xf7\x15\x0c\x59\x31\x83\xaa\x6d\xbd\x37\xd1\x8d\xcc\x4e\x68\xeb\x25\x9f\x3a\x77\xdc\x6e\x00\xb6\xb6\xa2\x3a\xca\x01\xbc\xf4\xc8\x20\x02\xa3\x86\x54\xa8\x0b\xce\x47\x2b", 48, "early traffic, SHA-384", 0},
    {"\xaa\xf5\x73\x9e\x15\xb0\xfe\x8e\x5f\x58\x12\xaf\x14\x2a\x69\x03\x6f\xf6\xbc\x89\xad\x56\x0e\x90\xbc\xff\xf9\x88\xc5\xec\xbe\x97", 32, "its packet key", 0},
    {"\x9c\xc0\x8a\x86\x29\x57\x8e\x90\xb2\x58\x30\x9c\x17\x34\x6c\xa4\xb9\x5c\x92\x63\x9c\x4d\xfb\x9e\x51\xe5\xe8\x51\x89\xf3\x23\x11", 32, "its mask key", 0},
    {"\x9a\xc3\x12\xa7\xf8\x77\x46\x8e\xbe\x69\x42\x27\x48\xad\x00\xa1\x54\x43\xf1\x82\x03\xa0\x7d\x60\x60\xf6\x88\xf3\x0f\x21\x63\x2b", 32, "ChaCha20 packets", 0},
    {"\xc6\xd9\x8f\xf3\x44\x1c\x3f\xe1\xb2\x18\x20\x94\xf6\x9c\xaa\x2e\xd4\xb7\x16\xb6\x54\x88\x96\x0a\x7a\x98\x49\x79\xfb\x23\xe1\xc8", 32, "its packet key", 0},
    {"\x25\xa2\x82\xb9\xe8\x2f\x06\xf2\x1f\x48\x89\x17\xa4\xfc\x8f\x1b\x73\x57\x36\x85\x60\x85\x97\xd0\xef\xcb\x07\x6b\x0a\xb7\xa7\xa4", 32, "its mask key", 0},
    {"\x0c\xf4\xd8\x40\x18\x0c\xa1\x35\x2e\x53\x42\x09\x70\x72\x94\x95", 16, "s ap packet key", 0},
    {"\xb8\xe6\x11\x2f\x7e\x52\xcd\xa8\xd8\x64\x6e\x4e\x70\xc1\x99\x32", 16, "s ap mask key", 0},
    {"\xab\xbf\x1c\xc9\x29\xc0\x18\x38\x95\xf7\xd3\xb0\x9f\x01\xde\x7c\x68\xfa\x6e\xef\xcc\x9c\x1e\xd0\x49\x76\x77\x4b\x8d\x39\xa2\xca", 32, "s ap packets, next phase", 0},
    {"\xc5\x0b\x59\x78\x20\xac\x33\xea\x73\xb3\x35\x49\x42\x73\x0e\xbb", 16, "its packet key", 0},
    {"\xc6\x1e\x7a\x93\x74\x4f\x39\xee\x10\x73\x4a\xfe\x3f\xf7\xa0\x87", 16, "SRTP session key", 0},
    {"\xce\xbe\x32\x1f\x6f\xf7\x71\x6b\x6f\xd4\xab\x49\xaf\x25\x6a\x15\x6d\x38\xba\xa4", 20, "SRTP session MAC key", 0},
    {"\xd3\x4f\x54\x7f\x4c\xa4\xf9\xa7\x44\x70\x06\xfe\x7f\xcb\xf7\x68", 16, "SFrame key", 0},
    {"\xa5\x08\x36\x15\xf6\x02\xfa\xcd\x85\x54\xeb\xe9\x9d\x99\xc0\x34", 16, "SFrame key, KID 4", 0},
};
#define TRACED (sizeof traced / sizeof *traced)
// The salt of a SHA-384 handshake secret without a PSK, whose input is what the
// two sides agreed on.
static const char handshake_salt[] =
    "\x15\x91\xda\xc5\xcb\xbf\x03\x30\xa4\xa8\x4d\xe9\xc7\x53\x33\x0e\x92\xd0\x1f\x0a\x88\x21\x4b\x44\x64\x97\x2f\xd6\x68\x04\x9e\x93\xe5\x2f\x2b\x16\xfa\xd9\x22\xfd\xc0\x58\x44\x78\x42\x8f\x28\x2b";
static void tls_crypto_start(void) {
    pq_start(1);
    for (size_t n = 0; n < TRACED; ++n) make_private((const unsigned char *)traced[n].bytes, traced[n].size, 0);
}
static void came_up(const unsigned char *at, size_t size) {
    for (size_t n = 0; tls_crypto_guest && at && n < TRACED; ++n)
        traced[n].seen += size >= traced[n].size && !memcmp(at, traced[n].bytes, traced[n].size);
}
// The start of the plaintext that AES-GCM wrote before it refused a tag. The
// guest must clear it before it next asks for a block or a key.
static _Thread_local struct { const void *at; size_t size; unsigned char bytes[16]; } unproved;
static void unproved_gone(void) {
    CHECK(!unproved.at || memcmp(unproved.at, unproved.bytes, unproved.size));
    unproved.at = NULL;
}
// BCryptHash is given the password, which is in a block, and is given or gives
// each SCRAM key, which the guest has on its stack. The guest must clear those
// before it next asks for or gives back a block.
static _Thread_local struct { const void *at; size_t n; } laid[16];
static _Thread_local size_t lays;
static void lay(const void *p, unsigned size) {
    for (size_t n = HELD - 4; key_ops_guest && n < HELD; ++n)
        if (size >= held[n].size && !memcmp(p, held[n].bytes, held[n].size)) {
            ++held[n].seen;
            if (n == HELD - 4) continue;
            CHECK(lays < sizeof laid / sizeof *laid);
            laid[lays].at = p;
            laid[lays++].n = n;
        }
}
static void lifted(void) {
    while (lays) {
        --lays;
        CHECK(memcmp(laid[lays].at, held[laid[lays].n].bytes, 32));
    }
}
static void *blocks[1024];
static int holds(void *p, size_t i) {
    return held[i].size && memmem(p, malloc_usable_size(p), held[i].bytes, held[i].size) != NULL;
}
static void track(void *from, void *to) {
    if (!key_ops_guest && !pq_guest && !tls_crypto_guest) return;
    size_t i = 0;
    while (i < sizeof blocks / sizeof *blocks && blocks[i] != from) ++i;
    CHECK(i < sizeof blocks / sizeof *blocks);
    blocks[i] = to;
    for (size_t n = 0; pq_guest && n < MATERIAL; ++n) {
        unsigned copies = 0;
        for (i = 0; i < sizeof blocks / sizeof *blocks; ++i)
            copies += blocks[i] && memmem(blocks[i], malloc_usable_size(blocks[i]), material[n].bytes, material[n].size);
        if (copies > material[n].seen) material[n].seen = copies;
    }
    if (!key_ops_guest) return;
    for (size_t n = 0; n < HELD; ++n) {
        if (n && held[n].seen > 1) continue;
        unsigned copies = 0;
        for (i = 0; i < sizeof blocks / sizeof *blocks; ++i)
            if (blocks[i]) copies += holds(blocks[i], n);
        if (copies > held[n].seen) held[n].seen = copies;
    }
    for (size_t n = 0; n < privates; ++n) {
        int *seen = &in_block[private[n].raw][private[n].size == 48];
        for (i = 0; !*seen && i < sizeof blocks / sizeof *blocks; ++i)
            *seen = blocks[i] && memmem(blocks[i], malloc_usable_size(blocks[i]), private[n].bytes, private[n].size);
    }
}
// The guest computes with keys on its stack. No word of a key that is not of the
// first or last 8 bytes, which it may clamp, may be below its frames, in either
// byte order, when it next hashes, asks for a block or gives one back. This looks
// for the last keys only, or for the TLS guest for all of them. That guest and the
// PQ and ML-DSA guests may leave no word of them.
static __attribute__((noinline)) void unstacked(void) {
    const uint64_t *top = __builtin_frame_address(0);
    unsigned left = 0;
    int all = pq_guest || ml_dsa_guest || tls_crypto_guest;
    for (size_t at = 1; at < 512; ++at) {
        uint64_t found = top[-(ptrdiff_t)at], turned = __builtin_bswap64(found);
        if (!words[found & 65535]) continue;
        for (size_t n = privates > 32 && !tls_crypto_guest ? privates - 32 : 0; n < privates; ++n)
            for (size_t part = !all || private[n].size == 30; !private[n].raw && part < (all ? private[n].size / 8 : 2); ++part) {
                uint64_t word;
                memcpy(&word, private[n].bytes + 8 * part - (private[n].size == 30), 8);
                left += word == found || word == turned;
            }
    }
    CHECK(!left);
}
static WIN int register_class(void *spec) {
    CHECK(spec && !registered++);
    return 1;
}
static WIN void *system_library(void *name, void *file, unsigned flags) {
    CHECK(name && !file && flags == 0x800);
    return &registered;
}
static WIN uint64_t unused_export(void) { return 0; }
static WIN void *system_export(void *library, char *name) {
    CHECK(library == &registered && name && *name);
    return (void *)unused_export;
}
static WIN void *fault_handler(unsigned first, void *fn) {
    CHECK(first == 1 && fn);
    return &registered;
}
// The pages of a decision, reserved and then committed.
static WIN void *pages(void *at, size_t n, unsigned type, unsigned access) {
    if (at) {
        CHECK(type == 0x1000 && access == 4 && !mprotect(at, n, PROT_READ | PROT_WRITE));
        return at;
    }
    CHECK(type & 0x2000);
    at = mmap(NULL, n, type & 0x1000 ? PROT_READ | PROT_WRITE : PROT_NONE,
              MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
    CHECK(at != MAP_FAILED);
    return at;
}
static WIN uint64_t stop_handle(unsigned id) {
    CHECK(id == (unsigned)-12);
    return 23;
}
static const char memory_line[] = "run stop: HostMemory\n";
static WIN int stop_write(uint64_t h, char *src, unsigned len, unsigned *n, void *over) {
    CHECK(refused && h == 23 && !over && len && stop_bytes + len <= sizeof memory_line - 1);
    CHECK(!memcmp(src, memory_line + stop_bytes, len));
    *n = len > 7 ? 7 : len;
    stop_bytes += *n;
    return 1;
}
static WIN void memory_finish(unsigned status) {
    fprintf(stderr, "Win64 memory: allocation %u, registered %d, exit %u, %u stderr bytes\n",
            allocation, registered, status, stop_bytes);
    CHECK(refused && status == 102 && stop_bytes == sizeof memory_line - 1);
    if (refuse_growth) {
        CHECK(allocation && !registered);
        printf("%u\n", allocation);
    }
    exit(0);
}
static WIN void *allocate(void *h, int flags, size_t n) {
    if (memory_guest) {
        CHECK(!refused);
        ++allocation;
        // The first allocation after RegisterClassExW delivers the session handle.
        if (allocation == refuse_at || (refuse_owner && registered)) {
            refused = 1;
            return NULL;
        }
    }
    if (cores_guest && !ambient_guest) check_parallel();
    unproved_gone();
    lifted();
    unstacked();
    void *p = calloc(1, n);
    if (p && !test_guest) {
        ++live_blocks;
        track(NULL, p);
    }
    return p;
}
// The ML-DSA guest's space for a key or a signature. Nearly all of it depends on
// the key, so the guest must give it back as zeros, after its own 16-byte header.
#define LATTICE 45536
static unsigned lattices;
static void lattice_gone(const unsigned char *p) {
    if (malloc_usable_size((void *)p) < LATTICE + 16) return;
    ++lattices;
    for (size_t n = 16; n < LATTICE + 16; ++n) CHECK(!p[n]);
}
static WIN int release(void *h, int flags, void *p) {
    unproved_gone();
    lifted();
    unstacked();
    if (p && !test_guest) {
        for (size_t n = 0; key_ops_guest && n < HELD; ++n) CHECK(!holds(p, n));
        CHECK(!private_in(p, malloc_usable_size(p)));
        if (ml_dsa_guest) lattice_gone(p);
        --live_blocks;
        track(p, NULL);
    }
    free(p);
    return 1;
}
static WIN void *resize(void *h, int flags, void *p, size_t n) {
    if (memory_guest) {
        CHECK(!refused);
        if (refuse_growth) {
            refused = 1;
            return NULL;
        }
    }
    if (!key_ops_guest && !pq_guest && !ml_dsa_guest && !tls_crypto_guest) return realloc(p, n);
    // The system moves a block without clearing the old one.
    void *moved = allocate(h, flags, n);
    CHECK(moved);
    memcpy(moved, p, malloc_usable_size(p) < n ? malloc_usable_size(p) : n);
    release(h, flags, p);
    return moved;
}
static WIN int startup(int v, void *data) { CHECK(v == 0x202); return 0; }
static WIN int cleanup(void) { ++cleanups; return 0; }
static WIN int error(void) { return last_error; }
static WIN int literal(int family, const char *text, void *address) {
    return inet_pton(family == 2 ? AF_INET : AF_INET6, text, address);
}

struct info {
    int flags, family, type, protocol;
    size_t length;
    char *canonical;
    unsigned char *address;
    struct info *next;
};
static unsigned char v4[16] = {2, 0, 0, 0, 192, 0, 2, 9};
static unsigned char v6[28] = {23, 0, 0, 0, 0, 0, 0, 0, 0x20, 1, 0x0d, 0xb8,
                               0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0xab, 0xcd};
static unsigned char extra[16] = {2, 0, 0, 0, 192, 0, 2, 10};
static struct info rows[] = {
    {.family = 2, .length = 16, .address = v4, .next = &rows[1]},
    {.family = 2, .length = 16, .address = v4, .next = &rows[2]},
    {.family = 99, .length = 16, .address = v4, .next = &rows[3]},
    {.family = 2, .length = 3, .address = extra, .next = &rows[4]},
    {.family = 23, .length = 28, .address = v6, .next = &rows[5]},
    {.family = 2, .length = 16, .address = extra},
};
static struct info *owned;
static WIN int lookup(const char *name, const char *service, struct info *hints, struct info **out) {
    if (loopback) {
        CHECK(!strcmp(name, "localhost") && !owned && !*out && !service);
        ++queries;
        *out = owned = rows;
        return 0;
    }
    static const char *expected[] = {"LoCaLhOsT.", "Deep.Missing.Example.Test", "empty.host",
                                     "again.host", "invalid.host", "slow.host", "late.host", "a.example.test"};
    static const int errors[] = {0, 11001, 11004, 11002, 10022, 0, 0, 0};
    CHECK(queries < sizeof(errors) / sizeof(*errors));
    CHECK(!owned && !*out && !service);
    CHECK(hints->family == 0 && hints->type == 1 && hints->flags == 0 && hints->protocol == 0);
    CHECK(!strcmp(name, expected[queries]));
    int code = errors[queries++];
    if (!code) *out = owned = rows;
    if (!strcmp(name, "slow.host")) ticks += 20000000;
    return code;
}
static WIN void free_result(struct info *head) {
    CHECK(head && head == owned);
    owned = NULL;
    ++releases;
}

// Deterministic Win32 scheduling. The first call completes too late, the
// second is still running at timeout and the third finishes inside its wait.
typedef unsigned (WIN *worker)(void *);
static worker start;
static void *job;
static unsigned threads, handles;
static WIN uint64_t create_thread(void *attr, uint64_t stack, worker fn, void *arg,
                                  unsigned flags, void *id) {
    CHECK(!attr && !stack && !flags && !id);
    if (++threads == 3) {
        CHECK(job && job != arg && releases == 2);
        start(job);
        CHECK(releases == 3);
    }
    start = fn;
    job = arg;
    return threads;
}
static WIN int wait_thread(uint64_t handle, unsigned ms) {
    CHECK(handle == threads && ms == (loopback ? 5000 : 10));
    if (handle == 2) {
        ticks += 10000000;
        return 258;
    }
    start(job);
    return 0;
}
static WIN int close_handle(uint64_t handle) { CHECK(handle == ++handles); return 1; }

struct options {
    int recv, send, nodelay, enabled, idle, interval, count, exclusive;
};
static struct options opts[4];
static WIN uint64_t open_socket(int family, int type, int protocol, void *info, unsigned group, unsigned flags) {
    CHECK(family == 2 && type == 1 && !protocol && !info && !group && flags == 0x81 && created < 2);
    return ++created;
}
static WIN int socket_clear_inherit(uint64_t fd, int mask, int flags) {
    CHECK(fd && fd <= 3 && mask == 1 && flags == 0);
    return 1;
}
static WIN int nonblocking(uint64_t fd, unsigned mode, int *on) {
    CHECK(mode == 0x8004667e && *on == 1);
    return 0;
}
static int *option(uint64_t fd, int level, int name) {
    CHECK(fd && fd < 4);
    struct options *o = &opts[fd];
    if (level == 6) {
        switch (name) {
        case 1: return &o->nodelay;
        case 3: return &o->idle;
        case 17: return &o->interval;
        case 16: return &o->count;
        }
    }
    if (level == 0xffff) {
        switch (name) {
        case -5: return &o->exclusive;
        case 8: return &o->enabled;
        case 0x1001: return &o->send;
        case 0x1002: return &o->recv;
        }
    }
    fprintf(stderr, "unexpected setsockopt(%d, %d)\n", level, name);
    exit(1);
}
static unsigned updates, rollbacks;
static WIN int set_option(uint64_t fd, int level, int name, int *value, int size) {
    CHECK(size == 4);
    int *p = option(fd, level, name);
    if (level == 6 && name == 16 && *value == 7) {
        CHECK(opts[fd].idle == 20 && opts[fd].interval == 2 && !opts[fd].enabled);
        last_error = 10042;
        return -1;
    }
    if (level == 6 && name == 3 && *p == 20 && *value == 30) {
        CHECK(opts[fd].interval == 5 && opts[fd].count == 4);
        ++rollbacks;
    }
    if (level == 0xffff && name == 8) ++updates;
    *p = *value;
    return 0;
}
static WIN int get_option(uint64_t fd, int level, int name, int *value, int *size) {
    CHECK(*size == 4);
    *value = *option(fd, level, name);
    return 0;
}
static unsigned char bound[16] = {2, 0, 0x13, 0x89, 127, 0, 0, 1};
static WIN int bind_socket(uint64_t fd, unsigned char *addr, int size) {
    CHECK(fd == 1 && opts[1].exclusive == 1 && size == 16);
    CHECK(!addr[2] && !addr[3] && !memcmp(addr + 4, bound + 4, 4));
    return 0;
}
static WIN int socket_name(uint64_t fd, void *addr, int *size) {
    CHECK(*size >= 16 && fd == 1);
    memcpy(addr, bound, 16);
    *size = 16;
    return 0;
}
static void check_buffers(int fd) {
    CHECK(opts[fd].recv == 4096 && opts[fd].send == 8192);
}
static WIN int listen_socket(uint64_t fd, int backlog) {
    CHECK(fd == 1 && backlog == 8 && !opts[1].nodelay);
    check_buffers(1);
    return 0;
}
static WIN int connect_socket(uint64_t fd, void *addr, int size) {
    CHECK(fd == 2 && size == 16 && !memcmp(addr, bound, 16));
    CHECK(opts[2].nodelay == 1 && opts[2].enabled == 1);
    CHECK(opts[2].idle == 30 && opts[2].interval == 5 && opts[2].count == 4);
    check_buffers(2);
    return 0;
}
static WIN uint64_t accept_socket(uint64_t fd, void *addr, int *size) {
    socket_name(fd, addr, size);
    opts[3].nodelay = 1;
    return 3;
}
static WIN int close_socket(uint64_t fd) {
    CHECK(fd && fd <= 3 && !(closed & (1u << fd)));
    closed |= 1u << fd;
    return 0;
}
static WIN int send_bytes(uint64_t fd, const char *buf, int size, int flags) {
    static const int results[] = {1, 2, 1, 2, -1, -1, 2, 2, -1};
    static const char *data[] = {"ab", "ab", "cd", "ab", "cd", "ab", "ab", "cd", "cd"};
    CHECK(sends < sizeof(results) / sizeof(*results));
    CHECK(fd == 2 && size == 2 && flags == 0 && !memcmp(buf, data[sends], 2));
    last_error = 10035;
    return results[sends++];
}
static WIN int wait_socket(int n, void *r, uint64_t *w, uint64_t *ex, int *timeout) {
    CHECK(!r && w[0] == 1 && w[1] == 2 && ex[1] == 2 && timeout);
    if (++waits == 1) {
        CHECK(timeout[0] == 1 && !timeout[1]);
        return 1;
    }
    CHECK(waits == 2 && !timeout[0] && timeout[1] == 1000);
    ticks += 1000000;
    return 0;
}
static WIN void finish(unsigned status) {
    if (status) { fprintf(stderr, "Net guest exit %u\n", status); exit(1); }
    CHECK(queries == 8 && releases == 4 && !owned);
    CHECK(threads == 3 && handles == threads);
    CHECK(cleanups == 1 && created == 2 && closed == 14);
    CHECK(rollbacks == 1 && updates == 3 && !opts[2].nodelay && opts[2].enabled);
    CHECK(!opts[3].nodelay);
    check_buffers(3);
    CHECK(sends == 9 && waits == 2);
    printf("Win64 Net: %u checks, %u lookups, %u frees, %u sends, %u waits\n",
           checks, queries, releases, sends, waits);
    exit(0);
}

// Real loopback traffic. Translate Winsock's counted arrays to POSIX bitsets
// and compact the results, including the connect exception set, in place.
static unsigned char open_fd[FD_SETSIZE], reset_fd[FD_SETSIZE], send_closed[FD_SETSIZE];
static unsigned drained_sockets;
static unsigned peak_read, mixed, timeouts, probes, accepts, received, sent;
static unsigned clock_bound, socket_bound, capped, udp_sends, udp_reads;

static int checked_fd(uint64_t s) {
    CHECK(s < FD_SETSIZE && open_fd[s]);
    return (int)s;
}
static uint64_t track_fd(int fd) {
    CHECK(fd >= 0 && fd < FD_SETSIZE && !open_fd[fd]);
    open_fd[fd] = 1;
    reset_fd[fd] = send_closed[fd] = 0;
    ++created;
    return fd;
}
static int socket_result(int result) {
    if (result < 0) {
        int gone = tls_live_guest && (errno == ECONNRESET || errno == EPIPE);
        CHECK(gone || errno == EAGAIN || errno == EINPROGRESS);
        last_error = gone ? 10054 : 10035;
    }
    return result;
}
// A reset discards what a Winsock peer had not read yet. POSIX still reads it.
static int socket_reset(int fd, int code) {
    struct pollfd at = {fd, 0, 0};
    if (tls_live_guest && poll(&at, 1, 0) == 1 && (at.revents & POLLERR)) reset_fd[fd] = 1;
    if (reset_fd[fd]) last_error = code;
    return reset_fd[fd];
}
static WIN uint64_t posix_open(int family, int type, int protocol, void *info, unsigned group, unsigned flags) {
    CHECK(family == AF_INET && (type == SOCK_STREAM || type == SOCK_DGRAM) && !protocol && !info && !group && flags == 0x81);
    return track_fd(socket(family, type | SOCK_CLOEXEC, 0));
}
static WIN int posix_clear_inherit(uint64_t s, int mask, int flags) {
    checked_fd(s);
    CHECK(mask == 1 && flags == 0);
    return 1;
}
static WIN int posix_nonblock(uint64_t s, unsigned mode, int *on) {
    CHECK(mode == 0x8004667e && *on == 1);
    return ioctl(checked_fd(s), FIONBIO, on);
}
static WIN int posix_close(uint64_t s) {
    int fd = checked_fd(s);
    if (streams_guest && send_closed[fd]) {
        // This guest queues a finite reply before close. On Winsock, unread
        // bytes here can reset the connection and discard our last write.
        int queued;
        CHECK(ioctl(fd, FIONREAD, &queued) == 0 && queued == 0);
    }
    CHECK(close(fd) == 0);
    open_fd[s] = 0;
    ++closed;
    return 0;
}
static int option_name(int *level, int name) {
    if (*level == 0xffff) {
        *level = SOL_SOCKET;
        switch (name) {
        case 8: return SO_KEEPALIVE;
        case 0x1001: return SO_SNDBUF;
        case 0x1002: return SO_RCVBUF;
        case 0x1007: return SO_ERROR;
        }
    } else if (*level == IPPROTO_TCP) {
        switch (name) {
        case 1: return TCP_NODELAY;
        case 3: return TCP_KEEPIDLE;
        case 16: return TCP_KEEPCNT;
        case 17: return TCP_KEEPINTVL;
        }
    }
    CHECK(0 && "unmapped socket option");
    return 0;
}
static WIN int posix_option(uint64_t s, int level, int name, int *v, int len) {
    int fd = checked_fd(s);
    CHECK(len == 4);
    if (level == 0xffff && name == -5) { CHECK(*v == 1); return 0; }
    name = option_name(&level, name);
    return setsockopt(fd, level, name, v, len);
}
static WIN int posix_get_option(uint64_t s, int level, int name, int *v, socklen_t *len) {
    name = option_name(&level, name);
    return getsockopt(checked_fd(s), level, name, v, len);
}
static WIN int posix_bind(uint64_t s, struct sockaddr_in *addr, int len) {
    CHECK(len == sizeof *addr && addr->sin_addr.s_addr == htonl(INADDR_LOOPBACK));
    int rc = bind(checked_fd(s), (struct sockaddr *)addr, len);
    if (rc) {
        CHECK(errno == EADDRINUSE);
        last_error = 10048;
    }
    return rc;
}
static WIN int posix_name(uint64_t s, struct sockaddr *addr, socklen_t *len) {
    return getsockname(checked_fd(s), addr, len);
}
static WIN int posix_peer(uint64_t s, struct sockaddr *addr, socklen_t *len) {
    return getpeername(checked_fd(s), addr, len);
}
static WIN int posix_listen(uint64_t s, int backlog) {
    return listen(checked_fd(s), backlog);
}
static WIN int posix_connect(uint64_t s, struct sockaddr_in *addr, int len) {
    CHECK(len == sizeof *addr && addr->sin_addr.s_addr == htonl(INADDR_LOOPBACK));
    return socket_result(connect(checked_fd(s), (struct sockaddr *)addr, len));
}
static WIN uint64_t posix_accept(uint64_t s, struct sockaddr *addr, socklen_t *len) {
    int fd = socket_result(accept4(checked_fd(s), addr, len, SOCK_NONBLOCK | SOCK_CLOEXEC));
    ++accepts;
    return fd < 0 ? UINT64_MAX : track_fd(fd);
}
static WIN int posix_send(uint64_t s, void *data, int n, int flags) {
    if (socket_reset(checked_fd(s), 10053)) return -1;
    int rc = socket_result(send(checked_fd(s), data, n, flags | MSG_NOSIGNAL));
    if (rc > 0) sent += rc;
    return rc;
}
static WIN int posix_recv(uint64_t s, void *data, int n, int flags) {
    if (socket_reset(checked_fd(s), 10054)) return -1;
    int rc = socket_result(recv(checked_fd(s), data, n, flags));
    if (streams_guest && send_closed[s] == 1 && rc > 0 && !flags) {
        ++drained_sockets;
        send_closed[s] = 2;
    }
    if (rc > 0) received += rc;
    return rc;
}
static WIN int posix_sendto(uint64_t s, void *data, int n, int flags, struct sockaddr_in *addr, int len) {
    CHECK(len == sizeof *addr && addr->sin_addr.s_addr == htonl(INADDR_LOOPBACK));
    if (task_guest && !udp_sends++) {
        last_error = 10035;  // force a write readiness wait before the real datagram
        return -1;
    }
    return socket_result(sendto(checked_fd(s), data, n, flags, (struct sockaddr *)addr, len));
}
static WIN int posix_recvfrom(uint64_t s, void *data, int n, int flags, struct sockaddr *addr, socklen_t *len) {
    ++udp_reads;
    return socket_result(recvfrom(checked_fd(s), data, n, flags, addr, len));
}
static WIN int posix_shutdown(uint64_t s, int how) {
    CHECK(how == SHUT_WR);
    int fd = checked_fd(s);
    if (!send_closed[fd]) send_closed[fd] = 1;
    return shutdown(fd, how);
}
struct win_set { uint32_t count, pad; uint64_t fd[]; };
static WIN int posix_select(int ignored, struct win_set *r, struct win_set *w,
                            struct win_set *ex, int32_t *tv) {
    struct win_set *in[] = {r, w, ex};
    fd_set sets[3];
    int max_fd = -1;
    CHECK(!ignored && tv && tv[0] >= 0 && tv[0] <= 1000 && tv[1] >= 0 && tv[1] < 1000000);
    for (int i = 0; i < 3; ++i) {
        FD_ZERO(&sets[i]);
        if (!in[i]) continue;
        CHECK(in[i]->count <= FD_SETSIZE);
        for (unsigned j = 0; j < in[i]->count; ++j) {
            int fd = checked_fd(in[i]->fd[j]);
            FD_SET(fd, &sets[i]);
            if (fd > max_fd) max_fd = fd;
        }
    }
    CHECK(max_fd >= 0);
    CHECK(!w || (ex && w->count == ex->count && !memcmp(w->fd, ex->fd, w->count * 8)));
    if (r && r->count > peak_read) peak_read = r->count;
    if (r && r->count && w && w->count) ++mixed;
    if (!tv[0] && !tv[1]) ++probes;
    if (tv[0] == 1000 && !tv[1]) ++capped;
    if (r && r->count == 64 && !tv[0] && tv[1] == 2000) ++clock_bound;
    if (r && r->count == 65 && !tv[0] && tv[1] == 3000) ++socket_bound;
    struct timeval limit = {tv[0], tv[1]};
    int rc = select(max_fd + 1, &sets[0], &sets[1], &sets[2], &limit);
    CHECK(rc >= 0);
    if (!rc && (tv[0] || tv[1])) {
        ++timeouts;
        ticks += (uint64_t)tv[0] * 1000000000 + (uint64_t)tv[1] * 1000;
    }
    for (int i = 0; i < 3; ++i) {
        if (!in[i]) continue;
        unsigned n = 0;
        for (unsigned j = 0; j < in[i]->count; ++j) {
            int fd = in[i]->fd[j];
            if (FD_ISSET(fd, &sets[i])) in[i]->fd[n++] = fd;
        }
        in[i]->count = n;
    }
    ++waits;
    return rc;
}

struct nt_unicode_string {
    uint16_t length, max_length;
    uint32_t pad;
    uint16_t *buffer;
};
struct nt_object_attributes {
    uint32_t length, pad0;
    uint64_t root_directory;
    struct nt_unicode_string *object_name;
    uint32_t attributes, pad1;
    void *security_descriptor;
    void *security_qos;
};
struct nt_io_status_block {
    uint64_t status;
    uint64_t information;
};

// Process tests share the PE mapper, heap and deterministic clock with Net.
// Handles have distinct read/write ends. Child ends stay inheritable and the
// parent ends must be cleared before CreateProcessW, even on a failed launch.
enum kind { READ_END, WRITE_END, NUL_IN, NUL_OUT, PROCESS, THREAD, PIN_DIR, PE_IMAGE };
struct handle {
    enum kind kind;
    int live, inherit;
    unsigned code;
};
static struct handle table[128];
static unsigned issued, retired, pipes, clears, attempts, kills, exits, reads, writes;
static uint64_t parent[3], process;
static char echo[4];
static unsigned written, consumed, peeks, nowait, cancelled_waits;
static uint64_t blocked_at, reply_at;
static void *active_attr_list;
static uint64_t attr_handles[3];
static int attr_updated;

static uint64_t issue(enum kind kind) {
    CHECK(++issued < sizeof table / sizeof *table);
    table[issued] = (struct handle){kind, 1, 1, 0};
    return issued;
}
static uint64_t issue_noinherit(enum kind kind) {
    uint64_t h = issue(kind);
    table[h].inherit = 0;
    return h;
}
static struct handle *live(uint64_t h) {
    CHECK(h && h <= issued && table[h].live);
    return &table[h];
}
static WIN int exec_close(uint64_t h) {
    live(h)->live = 0;
    ++retired;
    return 1;
}
static WIN int attributes(const char *path, int level, unsigned *out) {
    CHECK(level == 0 && (!strcmp(path, ".") || !strcmp(path, ".\\sub")));
    *out = 16;
    return 1;
}
static WIN int wide(unsigned cp, unsigned flags, char *src, int len, char *dst, int room) {
    CHECK(cp == 65001 && flags == 8 && len > 0);
    iconv_t conv = iconv_open("UTF-16LE", "UTF-8");
    CHECK(conv != (iconv_t)-1);
    size_t left = len, avail = 2 * room;
    size_t rc = iconv(conv, &src, &left, &dst, &avail);
    iconv_close(conv);
    return rc == (size_t)-1 ? 0 : room - avail / 2;
}
static WIN int wide_to_utf8(unsigned cp, unsigned flags, char *src, int wchars,
                            char *dst, int room, const char *def, int *used) {
    CHECK(cp == 65001 && flags == 0x80 && wchars > 0 && dst && room > 0 && !def && !used);
    iconv_t conv = iconv_open("UTF-8", "UTF-16LE");
    CHECK(conv != (iconv_t)-1);
    size_t left = (size_t)wchars * 2, avail = (size_t)room;
    size_t rc = iconv(conv, &src, &left, &dst, &avail);
    iconv_close(conv);
    return rc == (size_t)-1 ? 0 : (int)((size_t)room - avail);
}
static void security(const uint64_t *attr) {
    CHECK(attr && attr[0] == 24 && attr[1] == 0 && attr[2] == 1);
}
static WIN uint64_t nul(const char *path, unsigned access, unsigned share, uint64_t *attr,
                        unsigned disposition, unsigned flags, uint64_t tpl) {
    if (flags == 0x02200000) {
        CHECK(!attr && !tpl && share == 7 && disposition == 3 && access == 0x001000A1);
        CHECK(!strcmp(path, ".") || !strcmp(path, ".\\sub"));
        return issue_noinherit(PIN_DIR);
    }
    security(attr);
    CHECK(!strcmp(path, "NUL") && share == 3 && disposition == 3 && !flags && !tpl);
    CHECK(access == 0x80000000 || access == 0x40000000);
    return issue(access == 0x80000000 ? NUL_IN : NUL_OUT);
}
static WIN int exec_dir_info(uint64_t h, unsigned *out) {
    CHECK(live(h)->kind == PIN_DIR && out);
    memset(out, 0, 52);
    out[0] = 0x10;
    return 1;
}
static WIN uint32_t exec_nt_open(uint64_t *out_h, uint32_t access, struct nt_object_attributes *oa,
                                 struct nt_io_status_block *iosb, uint64_t *alloc_size, uint32_t attrs,
                                 uint32_t share, uint32_t disp, uint32_t opts, void *ea, uint32_t ea_len) {
    CHECK(out_h && oa && oa->length == 48 && oa->attributes == 0x1040 && iosb && !alloc_size && !ea && !ea_len);
    CHECK(live(oa->root_directory)->kind == PIN_DIR && disp == 1 && share == 7 && (opts & 1));
    CHECK(oa->object_name);
    if (oa->object_name->length > 0) {
        static const uint16_t sub_w[3] = {'s', 'u', 'b'};
        CHECK(oa->object_name->length == 6 && !memcmp(oa->object_name->buffer, sub_w, 6));
    }
    *out_h = issue_noinherit(PIN_DIR);
    return 0;
}
static WIN uint64_t exec_open_pe(const uint16_t *path, unsigned access, unsigned share, void *attr,
                                 unsigned disposition, unsigned flags, uint64_t tpl) {
    CHECK(path && access == 0x80000000 && share == 7 && !attr && disposition == 3 && flags == 0x80 && !tpl);
    return issue_noinherit(PE_IMAGE);
}
static WIN int exec_seek(uint64_t h, int64_t to, int64_t *at, unsigned whence) {
    struct handle *entry = live(h);
    CHECK(entry->kind == PE_IMAGE && whence == 0 && to >= 0 && to <= 68);
    entry->code = (unsigned)to;
    if (at) *at = to;
    return 1;
}
static WIN int exec_init_attr(void *list, unsigned count, unsigned flags, size_t *size) {
    CHECK(count == 1 && !flags && size);
    if (!list) {
        *size = 64;
        last_error = 122;
        return 0;
    }
    CHECK(*size >= 64 && !active_attr_list);
    active_attr_list = list;
    attr_updated = 0;
    return 1;
}
static WIN int exec_update_attr(void *list, unsigned flags, uint64_t attr, const uint64_t *val,
                                size_t size, void *prev, size_t *ret_size) {
    CHECK(list && list == active_attr_list && !flags && attr == 0x20002 && val && size == 24 && !prev && !ret_size);
    memcpy(attr_handles, val, sizeof attr_handles);
    attr_updated = 1;
    return 1;
}
static WIN void exec_delete_attr(void *list) {
    CHECK(list && list == active_attr_list);
    active_attr_list = NULL;
    attr_updated = 0;
}
static WIN int create_pipe(uint64_t *r, uint64_t *w, uint64_t *attr, unsigned size) {
    security(attr);
    CHECK(size == 0 && r != w);
    *r = issue(READ_END);
    *w = issue(WRITE_END);
    ++pipes;
    return 1;
}
static WIN int clear_inherit(uint64_t h, int mask, int flags) {
    CHECK(mask == 1 && flags == 0 && live(h)->inherit);
    if (++clears == 2 && !smoke && !task_guest) { last_error = 5; return 0; }
    table[h].inherit = 0;
    return 1;
}
static WIN int set_pipe_mode(uint64_t h, unsigned *mode, void *count, void *timeout) {
    CHECK(task_guest && live(h)->kind == WRITE_END && !table[h].inherit);
    CHECK(*mode == 1 && !count && !timeout);
    ++nowait;
    return 1;
}
static WIN int launch_process(const char16_t *image, char16_t *cmd, void *pa, void *ta,
                              int inherit, int flags, const char16_t *env, const char16_t *cwd,
                              uint64_t *si, uint64_t *pi) {
    static const char16_t image_name[] = u"target/é child.exe";
    static const char16_t line[] = u"\"target/é child.exe\" \"go\" \"a b\" \"\" \"end\\\\\" \"x\\\\\\\"y\" \"é\"";
    static const char16_t block[] = u"FIXED=yes\0USER=value\0";
    CHECK(!pa && !ta && inherit == 1 && flags == 0x80400 && image != cmd);
    CHECK(si[0] == 112 && si[7] == (UINT64_C(0x100) << 32));
    CHECK(active_attr_list && attr_updated && (void *)si[13] == active_attr_list);
    if (task_guest) {
        CHECK(!memcmp(image, u"target/windows-pipe-child.exe", sizeof u"target/windows-pipe-child.exe"));
        CHECK(!memcmp(cmd, u"\"target/windows-pipe-child.exe\"", sizeof u"\"target/windows-pipe-child.exe\""));
        CHECK(!env[0] && !env[1] && !memcmp(cwd, u".", sizeof u"."));
        CHECK(nowait == attempts + 1);
    } else if (smoke) {
        CHECK(!memcmp(image, u"target/windows-smoke.exe", sizeof u"target/windows-smoke.exe"));
        CHECK(!memcmp(cmd, u"\"target/windows-smoke.exe\"", sizeof u"\"target/windows-smoke.exe\""));
        CHECK(!env[0] && !env[1] && !memcmp(cwd, u".", sizeof u"."));
    } else {
        CHECK(!memcmp(image, image_name, sizeof image_name));
        CHECK(!memcmp(cmd, line, sizeof line));
        CHECK(!memcmp(env, block, sizeof block) && !memcmp(cwd, u".\\sub", sizeof u".\\sub"));
    }
    cmd[0] = 0;  // the command line must be writable and separate from the image
    for (unsigned i = 0; i < 3; i++) {
        uint64_t h = si[10 + i];
        struct handle *child = live(h);
        CHECK(child->inherit && h == attr_handles[i]);
        if (task_guest ? i < 2 : smoke ? i == 1 : attempts < 2) {
            CHECK(child->kind == (i ? WRITE_END : READ_END));
            parent[i] = i ? h - 1 : h + 1;
            CHECK(!live(parent[i])->inherit);
        } else {
            CHECK(child->kind == (i ? NUL_OUT : NUL_IN));
        }
    }
    if (++attempts == 1 && !smoke && !task_guest) { last_error = 2; return 0; }
    pi[0] = process = issue(PROCESS);
    pi[1] = issue(THREAD);
    table[process].code = smoke || task_guest ? 0 : 0x12a;
    return 1;
}
static WIN int write_pipe(uint64_t h, const char *src, unsigned len, unsigned *n, void *over) {
    CHECK(!over && live(h)->kind == WRITE_END && h == parent[0]);
    if (task_guest) {
        CHECK(len == 1 && attempts == 1 && waits && live(process)->kind == PROCESS);
        CHECK(written < 2 && *src == "ac"[written]);
        if (!writes++) {
            // Simulate a full byte pipe. A successful zero-byte write must yield.
            blocked_at = ticks;
            *n = 0;
            return 1;
        }
        CHECK(ticks > blocked_at && written == consumed);
        reply_at = ticks + 1000000;
        ++written;
        *n = 1;
        return 1;
    }
    CHECK(len == 2 && written + len <= sizeof echo);
    memcpy(echo + written, src, len);
    written += *n = len;
    ++writes;
    return 1;
}
static WIN int peek_pipe(uint64_t h, void *buf, unsigned len, unsigned *n, unsigned *avail, void *left) {
    CHECK((h == parent[1] || h == parent[2]) && !len && !buf && !n && !left);
    if (task_guest) {
        CHECK(live(h)->kind == READ_END && h == parent[1]);
        ++peeks;
        if (attempts == 1 && written == 2) { last_error = 109; return 0; }
        *avail = attempts == 1 && written == 1 && !consumed && ticks >= reply_at;
        return 1;
    }
    if (h == parent[1] && written == consumed) { last_error = 109; return 0; }
    *avail = h == parent[1] ? written - consumed : 3;
    return 1;
}
static WIN int read_pipe(uint64_t h, char *dst, unsigned len, unsigned *n, void *over) {
    struct handle *entry = live(h);
    if (entry->kind == PE_IMAGE) {
        static const unsigned char pe_hdr[68] = {
            'M', 'Z', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64, 0, 0, 0,
            'P', 'E', 0, 0,
        };
        CHECK(!over && n && entry->code <= sizeof pe_hdr);
        unsigned avail = (unsigned)(sizeof pe_hdr - entry->code);
        unsigned take = len < avail ? len : avail;
        memcpy(dst, pe_hdr + entry->code, take);
        entry->code += take;
        *n = take;
        return 1;
    }
    CHECK(!over && entry->kind == READ_END);
    ++reads;
    if (task_guest) {
        CHECK(h == parent[1] && attempts == 1 && written == 1 && !consumed && len == 1);
        CHECK(peeks >= 2 && ticks >= reply_at);
        *dst = 'b';
        *n = ++consumed;
        return 1;
    }
    if (h == parent[2]) {
        CHECK(len == 3);
        memcpy(dst, "err", *n = 3);
        return 1;
    }
    CHECK(h == parent[1] && !table[h + 1].live);
    const char *src = smoke ? "hirsel windows smoke\r\n" : echo;
    unsigned size = smoke ? strlen(src) : written;
    if (size == consumed) { last_error = 109; return 0; }
    CHECK(smoke || (!table[parent[0]].live && written == 4 && len == (consumed ? 20 : 2)));
    *n = len < size - consumed ? len : size - consumed;
    memcpy(dst, src + consumed, *n);
    consumed += *n;
    return 1;
}
static WIN int wait_process(uint64_t h, unsigned ms) {
    static const unsigned expected[] = {0, 2, 0xfffffffe};
    CHECK(h == process && live(h)->kind == PROCESS);
    if (task_guest) {
        CHECK(ms == 0 && ++waits < 32);
        if (attempts == 2) ++cancelled_waits;
        return attempts == 1 && written == 2 ? 0 : 258;
    }
    if (!smoke && waits < 3) { CHECK(ms == expected[waits++]); return 258; }
    CHECK(ms == 0xffffffff);
    ++waits;
    return 0;
}
static WIN int exit_code(uint64_t h, unsigned *code) {
    CHECK(h == process && live(h)->kind == PROCESS);
    *code = table[h].code;
    ++exits;
    return 1;
}
static WIN int terminate(uint64_t h, unsigned code) {
    CHECK(h == process && live(h)->kind == PROCESS);
    CHECK(code == (task_guest || kills ? 137 : 143));
    ++kills;
    table[h].code = code;
    return 1;
}
static WIN void exec_finish(unsigned status) {
    if (status) { fprintf(stderr, "Exec guest exit %u (%u launches, %u handles open)\n",
                          status, attempts, issued - retired); exit(1); }
    CHECK(issued == retired && clears == pipes && !active_attr_list);
    if (smoke) {
        CHECK(attempts == 1 && pipes == 1 && waits == 1 && exits == 1 && reads == 2);
    } else {
        CHECK(attempts == 5 && pipes == 8 && kills == 3 && exits == 3);
        CHECK(writes == 2 && reads == 4 && waits == 6 && !memcmp(echo, "abcd", 4));
    }
    printf("Win64 Exec %s: %u checks, %u launches, %u waits, %u/%u handles closed\n",
           smoke ? "smoke" : "probe", checks, attempts, waits, retired, issued);
    exit(0);
}
// swapcontext saves the calling Win64 thunk's stack, including the compiler's
// nonvolatile register saves. Sleep and select timeouts advance the simulated clock.
typedef void (WIN *fiber_entry)(void *);
struct fiber {
    ucontext_t context;
    fiber_entry start;
    void *arg;
};
static _Thread_local struct fiber root, *current;
static _Atomic unsigned fibers, deleted, switches, dispatches;
static unsigned sleeps, entropy_draws;
static _Thread_local void *scheduler;
// What the image reserves for the stack of its main thread and of a fiber that asks for 0.
static struct rlimit reserve;

static WIN void *convert_fiber(void *arg) {
    CHECK(!current && !arg);
    current = &root;
    if (!cores_guest) startup_blocks = live_blocks;
    return current;
}
static void fiber_main(void) {
    current->start(current->arg);
    CHECK(0 && "fiber returned");
}
static WIN void *create_fiber(size_t size, fiber_entry start, void *arg) {
    CHECK(current && start && arg && !size);
    struct fiber *f = calloc(1, sizeof *f);
    CHECK(f && getcontext(&f->context) == 0);
    f->context.uc_stack.ss_sp = malloc(reserve.rlim_cur);
    CHECK(f->context.uc_stack.ss_sp);
    f->context.uc_stack.ss_size = reserve.rlim_cur;
    f->start = start;
    f->arg = arg;
    makecontext(&f->context, fiber_main, 0);
    ++fibers;
    return f;
}
static WIN void switch_fiber(struct fiber *next) {
    struct fiber *from = current;
    CHECK(next && next != from && ++switches < (served_tls_guest ? 20000 : 2000));
    if (scheduler && next == &root) ++dispatches;
    current = next;
    CHECK(swapcontext(&from->context, &next->context) == 0);
    CHECK(current == from);
}
static WIN void delete_fiber(struct fiber *f) {
    CHECK(f && f != &root && f != current && deleted < fibers);
    ++deleted;
    free(f->context.uc_stack.ss_sp);
    free(f);
}
// Hold both dedicated callbacks and the ambient callback until the sibling
// fiber also executes. Neither thread startup nor an idle worker qualifies.
static _Thread_local int participated;
static pthread_mutex_t gate = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t progress = PTHREAD_COND_INITIALIZER;
static unsigned computing, sibling;
static void check_parallel(void) {
    if (participated || (!scheduler && (!current || current == &root))) return;
    participated = 1;
    CHECK(!pthread_mutex_lock(&gate));
    if (scheduler) ++computing;
    else ++sibling;
    CHECK(!pthread_cond_broadcast(&progress));
    while (computing < 3 || !sibling) CHECK(!pthread_cond_wait(&progress, &gate));
    CHECK(!pthread_mutex_unlock(&gate));
}

struct worker_handle {
    pthread_t thread;
    worker entry;
    void *arg;
    int joined, signalled;
    pthread_mutex_t mutex;
    pthread_cond_t wake;
};
static unsigned joined, events, freed_events, allocated_tls;
static _Atomic unsigned signals;
static void *run_worker(void *arg) {
    struct worker_handle *h = arg;
    CHECK(h->entry(h->arg) == 0);
    return NULL;
}
static WIN struct worker_handle *start_worker(void *attr, uint64_t stack, worker entry, void *arg,
                                               unsigned flags, void *id) {
    if (memory_guest) {
        CHECK(!attr && stack && entry && !arg && flags == 0x10000 && !id && !threads);
    } else {
        CHECK(!attr && !stack && entry && arg && !flags && !id && threads < (ambient_guest ? 1 : 3));
    }
    struct worker_handle *h = calloc(1, sizeof *h);
    CHECK(h);
    h->entry = entry;
    h->arg = arg;
    CHECK(!pthread_create(&h->thread, NULL, run_worker, h));
    ++threads;
    return h;
}
static WIN struct worker_handle *create_event(void *attr, int manual, int initial, void *name) {
    CHECK(!attr && !manual && !initial && !name);
    struct worker_handle *h = calloc(1, sizeof *h);
    CHECK(h && !pthread_mutex_init(&h->mutex, NULL) && !pthread_cond_init(&h->wake, NULL));
    ++events;
    return h;
}
static WIN int set_event(struct worker_handle *h) {
    CHECK(h && !h->entry && !pthread_mutex_lock(&h->mutex));
    // Auto-reset events coalesce posts while the worker is already running.
    ++signals;
    h->signalled = 1;
    CHECK(!pthread_cond_signal(&h->wake) && !pthread_mutex_unlock(&h->mutex));
    return 1;
}
static WIN int worker_wait(struct worker_handle *h, unsigned ms) {
    CHECK(h && ms == UINT32_MAX);
    if (h->entry) {
        CHECK(!h->joined && !pthread_join(h->thread, NULL));
        ++joined;
        h->joined = 1;
    } else {
        CHECK(!pthread_mutex_lock(&h->mutex));
        while (!h->signalled) CHECK(!pthread_cond_wait(&h->wake, &h->mutex));
        h->signalled = 0;
        CHECK(!pthread_mutex_unlock(&h->mutex));
    }
    return 0;
}
static WIN int worker_close(struct worker_handle *h) {
    if (!h) return 1;
    if (h->entry) {
        CHECK(h->joined);
        ++handles;
    } else {
        CHECK(!pthread_cond_destroy(&h->wake) && !pthread_mutex_destroy(&h->mutex));
        ++freed_events;
    }
    free(h);
    return 1;
}
static WIN unsigned processors(unsigned group) { CHECK(group == 65535); return ambient_guest ? 1 : 2; }
static WIN unsigned tls_alloc(void) { CHECK(!allocated_tls++); return 0; }
static WIN int tls_free(unsigned key) { CHECK(!key && allocated_tls-- == 1 && joined == threads); return 1; }
static WIN void *tls_get(unsigned key) { if (key || !allocated_tls) abort(); return scheduler; }
static WIN int tls_set(unsigned key, void *s) {
    CHECK(!key && !scheduler && s && allocated_tls);
    scheduler = s;
    return 1;
}

typedef int (WIN *handler)(unsigned);
static handler console_handler;
static unsigned installed, removed, delivered, idle;
static _Atomic int landed;
static pthread_t console_thread[2];
static pthread_mutex_t registry = PTHREAD_MUTEX_INITIALIZER;
static WIN void acquire(void *p) { CHECK(p && !pthread_mutex_lock(&registry)); }
static WIN void release_lock(void *p) { CHECK(p && !pthread_mutex_unlock(&registry)); }
static WIN int set_console(handler fn, int add) {
    if (add) {
        CHECK(fn && !installed++ && !console_handler);
        console_handler = fn;
        CHECK(!fn(5) && !fn(6));
    } else {
        CHECK(fn && fn == console_handler && !removed++);
        console_handler = NULL;
    }
    return 1;
}
static void *send_console(void *arg) {
    CHECK(console_handler((unsigned)(uintptr_t)arg));
    landed = 1;
    return NULL;
}
static WIN void wall_clock_real(uint64_t *v) {
    struct timespec ts;
    CHECK(!clock_gettime(CLOCK_REALTIME, &ts));
    *v = 116444736000000000ULL + (uint64_t)ts.tv_sec * 10000000ULL + (uint64_t)ts.tv_nsec / 100ULL;
}
static WIN void wall_clock(uint64_t *v) { *v = 116444736000000000 + ticks / 100; }
// What the loader's own hashes leave on the stack is not the guest's.
static __attribute__((noinline)) void unhashed(void) {
    volatile uint64_t words[576];
    for (size_t n = 0; n < sizeof words / sizeof *words; ++n) words[n] = 0;
}
// Verification for ML-DSA-65 from FIPS 204. The transform is the evaluation at the
// odd powers of 1753, as section 7.5 defines it, so it shares no loop with the
// guest's.
#define DSA_Q 8380417
struct shake { uint64_t a[25]; unsigned rate, at; };
static void keccak_f(uint64_t *a) {
    unsigned lfsr = 1;
    for (int round = 0; round < 24; ++round) {
        uint64_t c[5], t;
        for (int x = 0; x < 5; ++x) c[x] = a[x] ^ a[x + 5] ^ a[x + 10] ^ a[x + 15] ^ a[x + 20];
        for (int x = 0; x < 5; ++x)
            for (int y = 0; y < 25; y += 5) a[x + y] ^= c[(x + 4) % 5] ^ (c[(x + 1) % 5] << 1 | c[(x + 1) % 5] >> 63);
        t = a[1];
        for (int x = 1, y = 0, n = 1; n <= 24; ++n) {
            int next = (2 * x + 3 * y) % 5, turn = n * (n + 1) / 2 % 64;
            uint64_t held_lane;
            x = y;
            y = next;
            held_lane = a[x + 5 * y];
            a[x + 5 * y] = turn ? t << turn | t >> (64 - turn) : t;
            t = held_lane;
        }
        for (int y = 0; y < 25; y += 5) {
            memcpy(c, a + y, sizeof c);
            for (int x = 0; x < 5; ++x) a[x + y] = c[x] ^ (~c[(x + 1) % 5] & c[(x + 2) % 5]);
        }
        for (int bit = 0; bit < 7; ++bit) {
            if (lfsr & 1) a[0] ^= (uint64_t)1 << ((1 << bit) - 1);
            lfsr = lfsr << 1 ^ (lfsr >> 7) * 0x171;
        }
    }
}
static void shake_byte(struct shake *s, unsigned char byte) {
    s->a[s->at / 8] ^= (uint64_t)byte << s->at % 8 * 8;
    if (++s->at == s->rate) keccak_f(s->a), s->at = 0;
}
static void shake_in(struct shake *s, const unsigned char *in, size_t size) {
    while (size--) shake_byte(s, *in++);
}
static void shake_end(struct shake *s) {
    s->a[s->at / 8] ^= (uint64_t)0x1f << s->at % 8 * 8;
    s->a[s->rate / 8 - 1] ^= (uint64_t)1 << 63;
    s->at = s->rate;
}
static unsigned char shake_out(struct shake *s) {
    if (s->at == s->rate) keccak_f(s->a), s->at = 0;
    unsigned char byte = s->a[s->at / 8] >> s->at % 8 * 8;
    ++s->at;
    return byte;
}
static void shake256(const unsigned char *a, size_t an, const unsigned char *b, size_t bn, unsigned char *out, size_t n) {
    struct shake s = {.rate = 136};
    shake_in(&s, a, an);
    shake_in(&s, b, bn);
    shake_end(&s);
    while (n--) *out++ = shake_out(&s);
    explicit_bzero(&s, sizeof s);
}
static uint32_t dsa_powers[512];
static void dsa_evaluate(const uint32_t *in, uint32_t *out) {
    for (unsigned i = 0; i < 256; ++i) {
        uint64_t sum = 0;
        for (unsigned j = 0; j < 256; ++j) sum += (uint64_t)in[j] * dsa_powers[(2 * i + 1) * j % 512];
        out[i] = sum % DSA_Q;
    }
}
static void dsa_interpolate(const uint32_t *in, uint32_t *out) {
    for (unsigned j = 0; j < 256; ++j) {
        uint64_t sum = 0;
        for (unsigned i = 0; i < 256; ++i) sum += (uint64_t)in[i] * dsa_powers[(512 - (2 * i + 1) * j % 512) % 512];
        out[j] = sum % DSA_Q * 8347681 % DSA_Q;
    }
}
static uint32_t bits_at(const unsigned char *from, unsigned index, unsigned width) {
    uint32_t v = 0;
    for (unsigned n = 0, at = index * width; n < width; ++n, ++at) v |= (uint32_t)(from[at / 8] >> at % 8 & 1) << n;
    return v;
}
static int dsa_verifies(const unsigned char *public, const unsigned char *sig, const unsigned char *msg, size_t size) {
    static uint32_t z[5][256], c[256], t[256], sum[256], row[256], w[256];
    unsigned char hint[6][256] = {{0}}, tr[66] = {0}, mu[64], high[768] = {0}, again[48];
    if (!dsa_powers[0])
        for (uint64_t n = 0, power = 1; n < 512; ++n, power = power * 1753 % DSA_Q) dsa_powers[n] = power;
    const unsigned char *hints = sig + 3248;
    unsigned used = 0;
    for (unsigned i = 0; i < 6; ++i) {
        unsigned end = hints[55 + i], first = used;
        if (end < used || end > 55) return 0;
        for (; used < end; ++used) {
            if (used > first && hints[used] <= hints[used - 1]) return 0;
            hint[i][hints[used]] = 1;
        }
    }
    for (; used < 55; ++used) if (hints[used]) return 0;
    for (unsigned i = 0; i < 5; ++i) {
        uint32_t plain[256];
        for (unsigned j = 0; j < 256; ++j) {
            int v = (1 << 19) - (int)bits_at(sig + 48 + 640 * i, j, 20);
            if (abs(v) >= (1 << 19) - 196) return 0;
            plain[j] = v < 0 ? v + DSA_Q : v;
        }
        dsa_evaluate(plain, z[i]);
    }
    struct shake s = {.rate = 136};
    shake_in(&s, sig, 48);
    shake_end(&s);
    uint64_t signs = 0;
    uint32_t ball[256] = {0};
    for (int i = 0; i < 8; ++i) signs |= (uint64_t)shake_out(&s) << 8 * i;
    for (unsigned i = 207; i < 256; ++i, signs >>= 1) {
        unsigned j = shake_out(&s);
        while (j > i) j = shake_out(&s);
        ball[i] = ball[j];
        ball[j] = signs & 1 ? DSA_Q - 1 : 1;
    }
    dsa_evaluate(ball, c);
    shake256(public, 1952, NULL, 0, tr, 64);
    shake256(tr, 66, msg, size, mu, 64);
    for (unsigned i = 0; i < 6; ++i) {
        memset(sum, 0, sizeof sum);
        for (unsigned j = 0; j < 5; ++j) {
            unsigned char at[2] = {j, i};
            struct shake entry = {.rate = 168};
            shake_in(&entry, public, 32);
            shake_in(&entry, at, 2);
            shake_end(&entry);
            // The matrix is in the order of the standard's transform, which puts the
            // power 2 * brv(n) + 1 at n.
            for (unsigned n = 0; n < 256;) {
                uint32_t v = shake_out(&entry);
                v |= (uint32_t)shake_out(&entry) << 8;
                v |= (uint32_t)(shake_out(&entry) & 127) << 16;
                if (v >= DSA_Q) continue;
                unsigned place = 0;
                for (int b = 0; b < 8; ++b) place |= (n >> b & 1) << (7 - b);
                sum[place] = (sum[place] + (uint64_t)v * z[j][place]) % DSA_Q;
                ++n;
            }
        }
        for (unsigned j = 0; j < 256; ++j) row[j] = bits_at(public + 32 + 320 * i, j, 10) << 13;
        dsa_evaluate(row, t);
        for (unsigned j = 0; j < 256; ++j) sum[j] = (sum[j] + (uint64_t)(DSA_Q - c[j]) * t[j]) % DSA_Q;
        dsa_interpolate(sum, w);
        for (unsigned j = 0; j < 256; ++j) {
            int low = w[j] % 523776, top;
            if (low > 261888) low -= 523776;
            top = (int)w[j] - low == DSA_Q - 1 ? (--low, 0) : ((int)w[j] - low) / 523776;
            if (hint[i][j]) top = (top + (low > 0 ? 1 : 15)) % 16;
            high[128 * i + j / 2] |= top << j % 2 * 4;
        }
    }
    shake256(mu, 64, high, sizeof high, again, 48);
    return !memcmp(sig, again, 48);
}
// The guest gives an HMAC the signature, the public key and the message.
static unsigned verified, forged;
static void lattice_seen(const unsigned char *secret, unsigned secret_size, const unsigned char *in, unsigned size) {
    int valid = secret_size == 5 && !memcmp(secret, "valid", 5);
    if (!valid && (secret_size != 6 || memcmp(secret, "forged", 6))) return;
    CHECK(size >= 5261 && dsa_verifies(in + 3309, in, in + 5261, size - 5261) == valid);
    ++*(valid ? &verified : &forged);
}
// A draw is a key's seed or a signature's. The seed of the key's small numbers
// and the one that its masks come from are what FIPS 204 makes of the first.
static void lattice_draw(const unsigned char *seed) {
    static unsigned char made[128];
    make_private(seed, 32, 0);
    shake256(seed, 32, (const unsigned char *)"\6\5", 2, made, sizeof made);
    for (int at = 32; at < 128; at += 32) make_private(made + at, 32, 0);
}
static WIN int fill_random(void *algorithm, unsigned char *to, unsigned n, unsigned flags) {
    static uint64_t state = 88172645463325252;
    CHECK(!algorithm && flags == 2);
    ++entropy_draws;
    // The TLS guest's first two exchanges are the PQ guest's.
    if (pq_guest || (tls_crypto_guest && entropy_draws <= 4)) {
        CHECK(n == 32 || n == 64 || n == 96);
        for (unsigned i = 0; i < n; ++i) to[i] = i;
        return 0;
    }
    for (unsigned i = 0; i < n; ++i) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        to[i] = state;
    }
    if (key_ops_guest && !held[3].size) {
        CHECK(n == sizeof ticket_key);
        memcpy(ticket_key, to, held[3].size = n);
    } else if (!tls_live_guest && points_made && n >= 32) {
        size_t part = n > 48 ? 32 : n;
        for (size_t at = 0; at < n; at += part) make_private(to + at, part, 0);
    }
    if (ml_dsa_guest) {
        CHECK(n == 32);
        lattice_draw(to);
        unhashed();
    }
    return 0;
}
// BCryptHash for its hash and HMAC pseudo-handles, from FIPS 180-4 and RFC 2104. The constants of SHA-256 are the high halves of these.
static void sha2(unsigned room, const unsigned char *in, size_t size, unsigned char *out) {
    static const uint64_t k[80] = {
        0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc,
        0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
        0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2,
        0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
        0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65,
        0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
        0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4,
        0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
        0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df,
        0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
        0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30,
        0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
        0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8,
        0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
        0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec,
        0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
        0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178,
        0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
        0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c,
        0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
    };
    static const uint64_t starts[2][8] = {{
        0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
        0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
    }, {
        0xcbbb9d5dc1059ed8, 0x629a292a367cd507, 0x9159015a3070dd17, 0x152fecd8f70e5939,
        0x67332667ffc00b31, 0x8eb44a8768581511, 0xdb0c2e0d64f98fa7, 0x47b5481dbefa4fa4,
    }};
    // The two sums and the two schedule functions, whose last count is a shift.
    static const int turns[2][12] = {
        {2, 13, 22, 6, 11, 25, 7, 18, 3, 17, 19, 10},
        {28, 34, 39, 14, 18, 41, 1, 8, 7, 19, 61, 6},
    };
    int wide = room > 32, bits = wide ? 64 : 32, word = bits / 8, rounds = wide ? 80 : 64;
    const int *t = turns[wide];
    uint64_t mask = wide ? ~0ull : 0xffffffff, h[8];
#define TURN(x, n) (((x) >> (n) | (x) << (bits - (n))) & mask)
    for (int i = 0; i < 8; ++i) h[i] = starts[room == 48][i] >> (64 - bits);
    size_t block = word * 16, total = (size + 1 + word * 2 + block - 1) / block * block;
    for (size_t at = 0; at < total; at += block) {
        uint64_t w[80], v[8];
        for (int i = 0; i < 16; ++i) {
            w[i] = 0;
            for (int j = 0; j < word; ++j) {
                size_t n = at + i * word + j;
                unsigned byte = n < size ? in[n] : n == size ? 0x80
                    : n >= total - 8 ? (uint8_t)((uint64_t)size * 8 >> (total - 1 - n) * 8) : 0;
                w[i] = w[i] << 8 | byte;
            }
        }
        for (int i = 16; i < rounds; ++i)
            w[i] = (w[i - 16] + w[i - 7]
                + (TURN(w[i - 15], t[6]) ^ TURN(w[i - 15], t[7]) ^ w[i - 15] >> t[8])
                + (TURN(w[i - 2], t[9]) ^ TURN(w[i - 2], t[10]) ^ w[i - 2] >> t[11])) & mask;
        memcpy(v, h, sizeof v);
        for (int i = 0; i < rounds; ++i) {
            uint64_t a = v[7] + (k[i] >> (64 - bits)) + w[i] + ((v[4] & v[5]) ^ (~v[4] & v[6]))
                + (TURN(v[4], t[3]) ^ TURN(v[4], t[4]) ^ TURN(v[4], t[5]));
            uint64_t b = ((v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]))
                + (TURN(v[0], t[0]) ^ TURN(v[0], t[1]) ^ TURN(v[0], t[2]));
            memmove(v + 1, v, sizeof v - sizeof *v);
            v[4] = (v[4] + a) & mask;
            v[0] = (a + b) & mask;
        }
        for (int i = 0; i < 8; ++i) h[i] = (h[i] + v[i]) & mask;
    }
#undef TURN
    for (unsigned i = 0; i < room; ++i) out[i] = h[i / word] >> (bits - 8 - i % word * 8);
}
// MD5 from RFC 1321 and SHA-1 from FIPS 180-4, which pad alike and differ in
// byte order.
static void old_hash(int sha, const unsigned char *in, size_t size, unsigned char *out) {
    static const uint32_t k[64] = {
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    };
    static const int turns[4][4] = {{7, 12, 17, 22}, {5, 9, 14, 20}, {4, 11, 16, 23}, {6, 10, 15, 21}};
    uint32_t h[5] = {0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0};
#define LEFT(x, n) ((x) << (n) | (x) >> (32 - (n)))
    for (size_t at = 0, total = (size + 72) / 64 * 64; at < total; at += 64) {
        uint32_t w[80] = {0}, a = h[0], b = h[1], c = h[2], d = h[3], e = h[4];
        for (int i = 0; i < 64; ++i) {
            size_t n = at + i;
            uint32_t byte = n < size ? in[n] : n == size ? 0x80
                : n >= total - 8 ? (uint8_t)((uint64_t)size * 8 >> (sha ? total - 1 - n : n + 8 - total) * 8) : 0;
            w[i / 4] |= byte << (sha ? 24 - i % 4 * 8 : i % 4 * 8);
        }
        for (int i = 16; sha && i < 80; ++i) w[i] = LEFT(w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16], 1);
        for (int i = 0; i < (sha ? 80 : 64); ++i) {
            if (sha) {
                uint32_t f = i < 20 ? ((b & c) | (~b & d)) + 0x5a827999 : i < 40 ? (b ^ c ^ d) + 0x6ed9eba1
                    : i < 60 ? ((b & c) | (b & d) | (c & d)) + 0x8f1bbcdc : (b ^ c ^ d) + 0xca62c1d6;
                f += LEFT(a, 5) + e + w[i];
                e = d; d = c; c = LEFT(b, 30); b = a; a = f;
            } else {
                int r = i / 16, g = r == 0 ? i : r == 1 ? 5 * i + 1 : r == 2 ? 3 * i + 5 : 7 * i;
                uint32_t f = r == 0 ? (b & c) | (~b & d) : r == 1 ? (d & b) | (~d & c) : r == 2 ? b ^ c ^ d : c ^ (b | ~d);
                f += a + k[i] + w[g % 16];
                a = d; d = c; c = b; b += LEFT(f, turns[r][i % 4]);
            }
        }
        h[0] += a; h[1] += b; h[2] += c; h[3] += d;
        if (sha) h[4] += e;
    }
#undef LEFT
    for (int i = 0; i < (sha ? 20 : 16); ++i) out[i] = h[i / 4] >> (sha ? 24 - i % 4 * 8 : i % 4 * 8);
}
static void digest(unsigned room, const unsigned char *in, size_t size, unsigned char *out) {
    if (room < 32) old_hash(room == 20, in, size, out);
    else sha2(room, in, size, out);
}
static unsigned expanded;
static __attribute__((noinline)) int hashed(void *algorithm, const unsigned char *secret, unsigned secret_size,
                                            const unsigned char *in, unsigned size, unsigned char *out, unsigned room) {
    static const struct { uintptr_t handle; unsigned room; int keyed; } known[] = {
        {0x21, 16, 0}, {0x41, 32, 0}, {0x51, 48, 0}, {0x61, 64, 0},
        {0xa1, 20, 1}, {0xb1, 32, 1}, {0xc1, 48, 1}, {0xd1, 64, 1},
    };
    size_t i = 0;
    while (i < sizeof known / sizeof *known && known[i].handle != (uintptr_t)algorithm) ++i;
    CHECK(i < sizeof known / sizeof *known && known[i].room == room && out && (in || !size));
    if (!known[i].keyed) {
        CHECK(!secret && !secret_size);
        digest(room, in, size, out);
        lay(in, size);
        if (points_made && room == 64 && size == 32) {
            make_private(out + 1, 30, 0);
            make_private(out + 32, 32, 0);
            ++expanded;
        }
        return 0;
    }
    CHECK(secret);
    for (size_t n = 0; tls_crypto_guest && n < MATERIAL; ++n)
        material[n].seen += secret_size == 48 && !memcmp(secret, handshake_salt, 48)
            && size == material[n].size && !memcmp(in, material[n].bytes, size);
    came_up(secret, secret_size);
    came_up(in, size);
    unsigned block = room > 32 ? 128 : 64;
    unsigned char key[128] = {0}, inner[64], outer[192];
    if (secret_size > block) digest(room, secret, secret_size, key);
    else memcpy(key, secret, secret_size);
    unsigned char *text = malloc((size_t)block + size);
    CHECK(text);
    for (unsigned n = 0; n < block; ++n) {
        text[n] = key[n] ^ 0x36;
        outer[n] = key[n] ^ 0x5c;
    }
    if (size) memcpy(text + block, in, size);
    digest(room, text, (size_t)block + size, inner);
    free(text);
    memcpy(outer + block, inner, room);
    digest(room, outer, (size_t)block + room, out);
    came_up(out, room);
    lay(secret, secret_size);
    lay(out, room);
    return 0;
}
static WIN int hash(void *algorithm, const unsigned char *secret, unsigned secret_size,
                    const unsigned char *in, unsigned size, unsigned char *out, unsigned room) {
    unstacked();
    int status = hashed(algorithm, secret, secret_size, in, size, out, room);
    if (ml_dsa_guest) lattice_seen(secret, secret_size, in, size);
    unhashed();
    return status;
}
// AES-GCM from FIPS 197 and SP 800-38D behind the bcrypt.h calls, for 96-bit
// nonces and whole tags. As CNG may, a refused opening leaves its text behind.
struct gcm { unsigned rounds, blocks; unsigned char round[15][16]; };
static unsigned keys_made, keys_gone;
static unsigned char gf_double(unsigned char x) { return x << 1 ^ (x >> 7) * 0x1b; }
static unsigned char aes_box(unsigned char x) {
    static unsigned char box[256];
    if (!box[0]) {
        unsigned char p = 1, q = 1;
        do {
            p ^= gf_double(p);
            q ^= q << 1; q ^= q << 2; q ^= q << 4; q ^= (q >> 7) * 0x09;
            box[p] = q ^ (q << 1 | q >> 7) ^ (q << 2 | q >> 6) ^ (q << 3 | q >> 5) ^ (q << 4 | q >> 4) ^ 0x63;
        } while (p != 1);
        box[0] = 0x63;
    }
    return box[x];
}
static void aes(const struct gcm *k, const unsigned char *in, unsigned char *out) {
    unsigned char s[16], t[16];
    for (int i = 0; i < 16; ++i) s[i] = in[i] ^ k->round[0][i];
    for (unsigned r = 1; r <= k->rounds; ++r) {
        for (int i = 0; i < 16; ++i) t[i] = aes_box(s[(i + i % 4 * 4) % 16]);
        for (int i = 0; i < 16; ++i) {
            const unsigned char *c = t + i / 4 * 4;
            s[i] = k->round[r][i] ^ (r == k->rounds ? t[i]
                : gf_double(c[i % 4] ^ c[(i + 1) % 4]) ^ c[(i + 1) % 4] ^ c[(i + 2) % 4] ^ c[(i + 3) % 4]);
        }
    }
    memcpy(out, s, 16);
}
static void ghash(const unsigned char *h, unsigned char *y, const unsigned char *in, size_t size) {
    for (size_t at = 0; at < size; at += 16) {
        unsigned char v[16], z[16] = {0};
        memcpy(v, h, 16);
        for (size_t i = 0; i < 16 && at + i < size; ++i) y[i] ^= in[at + i];
        for (int i = 0; i < 128; ++i) {
            int low = v[15] & 1;
            for (int j = 0; j < 16; ++j) if (y[i / 8] >> (7 - i % 8) & 1) z[j] ^= v[j];
            for (int j = 15; j > 0; --j) v[j] = v[j] >> 1 | v[j - 1] << 7;
            v[0] = v[0] >> 1 ^ low * 0xe1;
        }
        memcpy(y, z, 16);
    }
}
static WIN int gcm_key(void *algorithm, struct gcm **out, void *object, unsigned object_size,
                       const unsigned char *secret, unsigned size, unsigned flags) {
    CHECK((algorithm == (void *)0x1e1 || algorithm == (void *)0x1b1) && out && !object && !object_size && !flags);
    CHECK(secret && (size == 16 || size == 32));
    unproved_gone();
    struct gcm *k = calloc(1, sizeof *k);
    CHECK(k);
    k->rounds = size / 4 + 6;
    k->blocks = algorithm == (void *)0x1b1;
    came_up(secret, size);
    if (tls_live_guest) make_private(secret, size, 1);
    unsigned char *w = k->round[0], turn = 1;
    memcpy(w, secret, size);
    for (unsigned i = size; i < (k->rounds + 1) * 16; ++i) {
        // The four bytes of a word follow from the whole word before it.
        unsigned char from = i % size < 4 ? w[i - 4 + (i % 4 == 3 ? -3 : 1)] : w[i - 4];
        if (i % size < 4 || (size == 32 && i % size / 4 == 4)) from = aes_box(from);
        if (i % size == 0) { from ^= turn; turn = gf_double(turn); }
        w[i] = w[i - size] ^ from;
    }
    ++keys_made;
    *out = k;
    return 0;
}
// ECDH behind the bcrypt.h calls, on libcrypto's curves. The number of rounds
// is zero, which tells a curve's key from an AES key.
struct ecc { unsigned rounds, size; int own, signs; unsigned char d[48], point[97]; BIGNUM *n, *power; };
struct agreed { unsigned size; unsigned char z[48]; };
static unsigned secrets_made, secrets_gone;
static int wide_is(const uint16_t *name, const char *want) {
    size_t i = 0;
    while (want[i] && name[i] == want[i]) ++i;
    return !want[i] && !name[i];
}
static EC_GROUP *curve(unsigned size) {
    EC_GROUP *g = EC_GROUP_new_by_curve_name(size == 32 ? NID_X9_62_prime256v1 : NID_secp384r1);
    CHECK(g);
    return g;
}
static void backwards(const unsigned char *from, unsigned size) {
    unsigned char low[48];
    CHECK(size >= sizeof low);
    for (size_t i = 0; i < sizeof low; ++i) low[i] = from[size - 1 - i];
    make_private(low, sizeof low, 1);
}
static int rsa_key(const uint16_t *type, struct ecc **out, const unsigned char *blob, unsigned blob_size) {
    struct { unsigned magic, bits, e, n, p, q; } head;
    CHECK(wide_is(type, "RSAPRIVATEBLOB") && blob_size > sizeof head);
    memcpy(&head, blob, sizeof head);
    CHECK(head.magic == 0x32415352 && blob_size == sizeof head + head.e + head.n + head.p + head.q);
    const unsigned char *at = blob + sizeof head;
    struct ecc *k = calloc(1, sizeof *k);
    BN_CTX *work = BN_CTX_new();
    BIGNUM *e = BN_bin2bn(at, head.e, NULL), *n = BN_bin2bn(at += head.e, head.n, NULL);
    BIGNUM *p = BN_bin2bn(at += head.n, head.p, NULL), *q = BN_bin2bn(at += head.p, head.q, NULL);
    BIGNUM *product = BN_new(), *order = BN_new();
    CHECK(k && work && e && n && p && q && product && order);
    CHECK(BN_mul(product, p, q, work) && !BN_cmp(product, n) && BN_num_bits(n) == head.bits && BN_num_bytes(n) == head.n);
    CHECK(BN_sub_word(p, 1) && BN_sub_word(q, 1) && BN_mul(order, p, q, work));
    backwards(at - head.p, head.p);
    backwards(at, head.q);
    k->size = head.n;
    k->own = k->signs = 1;
    k->n = n;
    CHECK(k->power = BN_mod_inverse(NULL, e, order, work));
    BN_free(e); BN_clear_free(p); BN_clear_free(q); BN_free(product); BN_clear_free(order); BN_CTX_free(work);
    ++keys_made;
    *out = k;
    return 0;
}
static WIN int ecc_key(uintptr_t algorithm, void *wrapper, const uint16_t *type, struct ecc **out,
                       const unsigned char *blob, unsigned blob_size, unsigned flags) {
    CHECK(!wrapper && out && blob && !flags);
    if (algorithm == 0xe1) return rsa_key(type, out, blob, blob_size);
    CHECK(algorithm == 0x2a1 || algorithm == 0x2b1 || algorithm == 0x2e1);
    unsigned size = algorithm == 0x2b1 ? 48 : 32, magic, field;
    int own = wide_is(type, "ECCPRIVATEBLOB");
    CHECK(own || wide_is(type, "ECCPUBLICBLOB"));
    memcpy(&magic, blob, 4);
    memcpy(&field, blob + 4, 4);
    CHECK(magic == (algorithm == 0x2e1 ? own ? 0x32534345 : 0x31534345
        : size == 32 ? own ? 0x324b4345 : 0x314b4345 : own ? 0x344b4345 : 0x334b4345));
    CHECK(field == size && blob_size == 8 + size * (2 + own));
    struct ecc *k = calloc(1, sizeof *k);
    EC_GROUP *g = curve(size);
    EC_POINT *p = EC_POINT_new(g);
    BIGNUM *x = BN_bin2bn(blob + 8, size, NULL), *y = BN_bin2bn(blob + 8 + size, size, NULL), *d = BN_new();
    CHECK(k && p && x && y && d);
    k->size = size;
    k->own = own;
    k->signs = algorithm == 0x2e1;
    int good = 1;
    if (own) {
        memcpy(k->d, blob + 8 + 2 * size, size);
        BN_bin2bn(k->d, size, d);
        CHECK(!BN_is_zero(d) && BN_cmp(d, EC_GROUP_get0_order(g)) < 0);
        CHECK(EC_POINT_mul(g, p, d, NULL, NULL, NULL));
    } else {
        good = BN_cmp(x, EC_GROUP_get0_field(g)) < 0 && BN_cmp(y, EC_GROUP_get0_field(g)) < 0
            && EC_POINT_set_affine_coordinates(g, p, x, y, NULL);
    }
    if (good) {
        CHECK(EC_POINT_point2oct(g, p, POINT_CONVERSION_UNCOMPRESSED, k->point, 2 * size + 1, NULL) == 2 * size + 1);
        if (own && !(BN_is_zero(x) && BN_is_zero(y))) CHECK(!memcmp(k->point + 1, blob + 8, 2 * size));
        ++keys_made;
        ++points_made;
        *out = k;
    } else free(k);
    BN_free(x); BN_free(y); BN_clear_free(d); EC_POINT_free(p); EC_GROUP_free(g);
    return good ? 0 : (int)0xc000000d;
}
static WIN int ecc_public(struct ecc *k, void *wrapper, const uint16_t *type, unsigned char *out, unsigned room,
                          unsigned *size, unsigned flags) {
    CHECK(k && !k->rounds && !wrapper && wide_is(type, "ECCPUBLICBLOB") && size && !flags);
    CHECK(out && room == 8 + 2 * k->size);
    memcpy(out, k->size == 32 ? "ECK1" : "ECK3", 4);
    memcpy(out + 4, &k->size, 4);
    memcpy(out + 8, k->point + 1, *size = room - 8);
    *size = room;
    return 0;
}
static WIN int ecc_agree(struct ecc *mine, struct ecc *theirs, struct agreed **out, unsigned flags) {
    CHECK(mine && !mine->rounds && mine->own && !mine->signs && !theirs->signs && theirs && !theirs->rounds && mine->size == theirs->size && out && !flags);
    EC_GROUP *g = curve(mine->size);
    EC_POINT *p = EC_POINT_new(g);
    BIGNUM *d = BN_bin2bn(mine->d, mine->size, NULL);
    unsigned char product[97];
    struct agreed *z = calloc(1, sizeof *z);
    CHECK(p && d && z && EC_POINT_oct2point(g, p, theirs->point, 2 * mine->size + 1, NULL));
    CHECK(EC_POINT_mul(g, p, NULL, p, d, NULL));
    CHECK(EC_POINT_point2oct(g, p, POINT_CONVERSION_UNCOMPRESSED, product, sizeof product, NULL) == 2 * mine->size + 1);
    memcpy(z->z, product + 1, z->size = mine->size);
    ++secrets_made;
    *out = z;
    BN_clear_free(d); EC_POINT_free(p); EC_GROUP_free(g);
    return 0;
}
// BCRYPT_KDF_RAW_SECRET gives the X coordinate with its low byte first.
static WIN int raw_secret(struct agreed *z, const uint16_t *kdf, void *parameters, unsigned char *out, unsigned room,
                          unsigned *size, unsigned flags) {
    CHECK(z && z->size && wide_is(kdf, "TRUNCATE") && !parameters && out && size && !flags && room >= z->size);
    for (unsigned i = 0; i < z->size; ++i) out[i] = z->z[z->size - 1 - i];
    *size = z->size;
    make_private(z->z, z->size, 1);
    make_private(out, z->size, 1);
    return 0;
}
// EMSA-PSS from RFC 8017 section 9.1.1, with a salt as long as the digest.
struct pss { const uint16_t *name; unsigned salt; };
static void pss_text(const struct pss *how, const unsigned char *in, unsigned size, unsigned bits,
                     unsigned char *text, unsigned room) {
    const EVP_MD *md = wide_is(how->name, "SHA256") ? EVP_sha256() : wide_is(how->name, "SHA384") ? EVP_sha384() : EVP_sha512();
    CHECK((size != 64 || wide_is(how->name, "SHA512")) && EVP_MD_size(md) == (int)size && how->salt == size);
    CHECK(bits % 8 == 0 && room == bits / 8 && room >= 2 * size + 2);
    unsigned char salt[64], block[8 + 128] = {0}, tag[64], seed[68];
    CHECK(getentropy(salt, size) == 0);
    memcpy(block + 8, in, size);
    memcpy(block + 8 + size, salt, size);
    CHECK(EVP_Digest(block, 8 + 2 * size, tag, NULL, md, NULL));
    unsigned mask = room - size - 1;
    memset(text, 0, mask);
    text[mask - size - 1] = 1;
    memcpy(text + mask - size, salt, size);
    memcpy(seed, tag, size);
    for (unsigned at = 0, turn = 0; at < mask; at += size, ++turn) {
        unsigned char part[64];
        unsigned big = htobe32(turn);
        memcpy(seed + size, &big, 4);
        CHECK(EVP_Digest(seed, size + 4, part, NULL, md, NULL));
        for (unsigned i = 0; i < size && at + i < mask; ++i) text[at + i] ^= part[i];
    }
    text[0] &= 0x7f;
    memcpy(text + mask, tag, size);
    text[room - 1] = 0xbc;
}
// ECDSA from FIPS 186-5, and from RFC 8017 both RSASSA-PSS and RSASSA-PKCS1-v1_5
// with the DigestInfo of SHA-256.
static unsigned ec_signed, rsa_signed;
static WIN int sign_hash(struct ecc *k, const uint16_t *const *padding, const unsigned char *in, unsigned size,
                         unsigned char *out, unsigned room, unsigned *made, unsigned flags) {
    CHECK(k && !k->rounds && k->signs && k->own && in && out && made);
    CHECK(size == 32 || (k->n && flags == 8 && (size == 48 || size == 64)));
    BN_CTX *work = BN_CTX_new();
    CHECK(work);
    if (k->n) {
        static const unsigned char info[] = "\x30\x31\x30\x0d\x06\x09\x60\x86\x48\x01\x65\x03\x04\x02\x01\x05\x00\x04";
        CHECK((flags == 2 || flags == 8) && padding && room == k->size);
        unsigned char *text = malloc(room);
        CHECK(text);
        if (flags == 8) pss_text((const struct pss *)padding, in, size, BN_num_bits(k->n), text, room);
        else {
            CHECK(wide_is(*padding, "SHA256"));
            memset(text, 0xff, room);
            text[0] = 0; text[1] = 1; text[room - 52] = 0;
            memcpy(text + room - 51, info, 18);
            text[room - 33] = 32;
            memcpy(text + room - 32, in, 32);
        }
        BIGNUM *m = BN_bin2bn(text, room, NULL);
        CHECK(m && BN_mod_exp(m, m, k->power, k->n, work) && BN_bn2binpad(m, out, room) == (int)room);
        BN_free(m);
        free(text);
        ++rsa_signed;
    } else {
        CHECK(!flags && !padding && room == 64);
        EC_GROUP *g = curve(32);
        const BIGNUM *n = EC_GROUP_get0_order(g);
        EC_POINT *p = EC_POINT_new(g);
        BIGNUM *d = BN_bin2bn(k->d, 32, NULL), *z = BN_bin2bn(in, 32, NULL), *once = BN_new(), *r = BN_new(), *s = BN_new();
        CHECK(p && d && z && once && r && s);
        do {
            CHECK(BN_rand_range(once, n) && EC_POINT_mul(g, p, once, NULL, NULL, work));
        } while (BN_is_zero(once));
        CHECK(EC_POINT_get_affine_coordinates(g, p, r, NULL, work) && BN_nnmod(r, r, n, work));
        CHECK(BN_mod_mul(s, r, d, n, work) && BN_mod_add(s, s, z, n, work));
        CHECK(BN_mod_inverse(once, once, n, work) && BN_mod_mul(s, s, once, n, work) && !BN_is_zero(r) && !BN_is_zero(s));
        CHECK(BN_bn2binpad(r, out, 32) == 32 && BN_bn2binpad(s, out + 32, 32) == 32);
        BN_clear_free(d); BN_free(z); BN_clear_free(once); BN_free(r); BN_free(s); EC_POINT_free(p); EC_GROUP_free(g);
        ++ec_signed;
    }
    BN_CTX_free(work);
    *made = room;
    return 0;
}
static WIN int secret_done(struct agreed *z) {
    CHECK(z && z->size);
    explicit_bzero(z, sizeof *z);
    free(z);
    ++secrets_gone;
    return 0;
}
static WIN int key_done(void *k) {
    CHECK(k);
    if (((struct gcm *)k)->rounds) explicit_bzero(k, sizeof(struct gcm));
    else {
        CHECK(((struct ecc *)k)->size);
        BN_free(((struct ecc *)k)->n);
        BN_clear_free(((struct ecc *)k)->power);
        explicit_bzero(k, sizeof(struct ecc));
    }
    free(k);
    ++keys_gone;
    return 0;
}
struct gcm_info {
    unsigned size, version;
    const unsigned char *nonce; unsigned nonce_size;
    const unsigned char *more; unsigned more_size;
    unsigned char *tag; unsigned tag_size;
    void *chain; unsigned chain_size;
    unsigned chained_more;
    uint64_t chained;
    unsigned flags;
};
_Static_assert(sizeof(struct gcm_info) == 88 && offsetof(struct gcm_info, tag) == 40
    && offsetof(struct gcm_info, chain_size) == 64 && offsetof(struct gcm_info, chained) == 72, "bcrypt.h");
static int gcm(int opening, const struct gcm *k, const unsigned char *in, unsigned size, struct gcm_info *info,
               unsigned char *iv, unsigned iv_size, unsigned char *out, unsigned room, unsigned *made, unsigned flags) {
    CHECK(k && k->rounds && !k->blocks && in && out && made && room >= size && !iv && !iv_size && !flags);
    CHECK(info && info->size == sizeof *info && info->version == 1 && info->nonce && info->nonce_size == 12);
    CHECK((info->more || !info->more_size) && info->tag && info->tag_size == 16);
    CHECK(!info->chain && !info->chain_size && !info->chained_more && !info->chained && !info->flags);
    unsigned char h[16] = {0}, y[16] = {0}, count[16] = {0}, pad[16], first[16], lengths[16] = {0};
    aes(k, h, h);
    memcpy(count, info->nonce, 12);
    count[15] = 1;
    aes(k, count, first);
    ghash(h, y, info->more, info->more_size);
    if (opening) ghash(h, y, in, size);
    for (unsigned at = 0; at < size; ++at) {
        if (at % 16 == 0) {
            uint32_t next = htonl(at / 16 + 2);
            memcpy(count + 12, &next, 4);
            aes(k, count, pad);
        }
        out[at] = in[at] ^ pad[at % 16];
    }
    if (!opening) ghash(h, y, out, size);
    uint64_t bits[2] = {htobe64((uint64_t)info->more_size * 8), htobe64((uint64_t)size * 8)};
    memcpy(lengths, bits, 16);
    ghash(h, y, lengths, 16);
    for (int i = 0; i < 16; ++i) y[i] ^= first[i];
    *made = size;
    if (opening && memcmp(info->tag, y, 16)) {
        if (size >= sizeof unproved.bytes) {
            unproved.at = out;
            memcpy(unproved.bytes, out, unproved.size = sizeof unproved.bytes);
        }
        return (int)0xc000a002;
    }
    if (opening) return 0;
    memcpy(info->tag, y, 16);
    return 0;
}
// The TLS guest seals "late" once both sides have retired the handshake's space, so
// no block may still have a traffic secret of it.
static unsigned retirements;
static void handshake_gone(void) {
    ++retirements;
    for (size_t n = 0; n < TRACED; ++n)
        for (size_t i = 0; !strcmp(traced[n].name + 1, " hs traffic") && i < sizeof blocks / sizeof *blocks; ++i)
            CHECK(!blocks[i] || !memmem(blocks[i], malloc_usable_size(blocks[i]), traced[n].bytes, traced[n].size));
}
static WIN int gcm_seal(struct gcm *k, unsigned char *in, unsigned size, struct gcm_info *info, unsigned char *iv,
                        unsigned iv_size, unsigned char *out, unsigned room, unsigned *made, unsigned flags) {
    if (k && k->blocks) {
        CHECK(in && out && made && size && size % 16 == 0 && room >= size && !info && !iv && !iv_size && !flags);
        for (unsigned at = 0; at < size; at += 16) aes(k, in + at, out + at);
        came_up(out, size);
        *made = size;
        return 0;
    }
    if (tls_crypto_guest && size == 4 && !memcmp(in, "late", 4)) handshake_gone();
    return gcm(0, k, in, size, info, iv, iv_size, out, room, made, flags);
}
static WIN int gcm_open(struct gcm *k, unsigned char *in, unsigned size, struct gcm_info *info, unsigned char *iv,
                        unsigned iv_size, unsigned char *out, unsigned room, unsigned *made, unsigned flags) {
    return gcm(1, k, in, size, info, iv, iv_size, out, room, made, flags);
}
static WIN void provided_finish(unsigned status) {
    static const struct { const char *name; unsigned fibers, draws; int sleeps; } expected[] = {
        {"Clock", 17, 0, 0}, {"Random", 8, 2, 0}, {"direct providers", 0, 2, 1},
        {"Local connections", 0, 0, 0},
    };
    int i = provided_guest - 1;
    if (status) fprintf(stderr, "%s guest exit %u (%u fibers, %u sleeps)\n", expected[i].name, status, fibers, sleeps);
    CHECK(!status && !live_blocks && deleted == fibers && fibers == expected[i].fibers);
    CHECK(current == (fibers ? &root : NULL));
    CHECK(entropy_draws == expected[i].draws && !!sleeps == expected[i].sleeps);
    printf("Win64 %s: %u checks, %u switches, %u sleeps, %u entropy draws, %u/%u fibers deleted, %u live blocks\n",
           expected[i].name, checks, switches, sleeps, entropy_draws, deleted, fibers, live_blocks);
    exit(0);
}
static WIN void task_sleep(uint32_t ms) {
    if (provided_guest) {
        CHECK(ms && ms <= 3 && ++sleeps < 8);
        ticks += (uint64_t)ms * 1000000;
        return;
    }
    // Only the handler of a close waits like this, until the guest has finished.
    if (console_guest && ms == 10) { landed = 1; usleep(10000); return; }
    if (cores_guest || console_guest || process_guest) {
        CHECK(ms == 1);
        // The second signal follows once the guest has taken the first, or the two could coalesce.
        if (console_guest && (!delivered || (delivered == 1 && landed && idle++))) {
            uintptr_t signal = delivered ? 0 : console_guest - 1;
            CHECK(console_handler && !pthread_create(&console_thread[delivered++], NULL, send_console, (void *)signal));
        }
        usleep(1000);
        ticks += 1000000;
        return;
    }
    static const unsigned expected[] = {1, 2, 3, 117, 1, 1, 1};
    if (tls_live_guest) {
        CHECK(ms && ms <= 20 && sleeps < 4096);
    } else if (loopback || exec_guest) {
        CHECK(ms && ms <= 2 && sleeps < 32);
    } else {
        CHECK(sleeps < sizeof expected / sizeof *expected && ms == expected[sleeps]);
    }
    ++sleeps;
    ticks += (uint64_t)ms * 1000000;
}
static WIN void task_finish(unsigned status) {
    if (status) fprintf(stderr, "Tasks guest exit %u (%u switches, %u sleeps)\n", status, switches, sleeps);
    if (console_guest) {
        CHECK(!status && delivered == 2 && !pthread_join(console_thread[0], NULL) && !pthread_join(console_thread[1], NULL));
        CHECK(installed == 1 && removed == 1 && !console_handler && !live_blocks);
        printf("Win64 Console %d: %u checks, handler removed\n", console_guest - 1, checks);
        exit(0);
    }
    CHECK(!status && current == &root);
    if (cores_guest) {
        if (served_clock_cores_guest) {
            CHECK(threads == 0 && joined == 0 && handles == 0);
            CHECK(events == 0 && freed_events == 0 && !allocated_tls);
            CHECK(fibers == 0 && !live_blocks);
            printf("Win64 ServedClock + Cores: %u checks, 0 workers, 0 live blocks\n", checks);
            exit(0);
        }
        CHECK(threads == (ambient_guest ? 1 : 3) && joined == threads && handles == threads);
        CHECK(events == 2 * threads && freed_events == events && !allocated_tls);
        CHECK(dispatches == (connections_guest ? 2 : ambient_host_guest ? 1 : ambient_guest ? 14 : 7));
        CHECK(signals == dispatches + 2 * threads);
        if (ambient_host_guest) {
            CHECK(installed == 1 && removed == 1 && !console_handler);
            CHECK(cleanups == 1 && entropy_draws == 1);
        }
        if (!ambient_guest) CHECK(computing == 3 && sibling == 1);
        CHECK(fibers == dispatches + (connections_guest ? 6 : ambient_guest && !ambient_host_guest ? 2 : 1));
        CHECK(deleted == fibers && !live_blocks);
        const char *name = connections_guest ? "Connections" :
                           ambient_host_guest ? "Unit host" : ambient_guest ? "Units" : "Cores";
        printf("Win64 %s: %u checks, workers=%u, jobs=%u, %u/%u handles closed, "
               "%u/%u fibers deleted, %u live blocks\n", name, checks, threads, dispatches,
               handles + freed_events, threads + events, deleted, fibers, live_blocks);
        exit(0);
    }
    if (served_net_guest) {
        CHECK(fibers && deleted == fibers && !live_blocks);
        printf("Win64 Served Net: %u checks, %u/%u fibers deleted, 0 live blocks\n",
               checks, deleted, fibers);
        exit(0);
    }
    if (process_guest) {
        CHECK(installed == 1 && removed == 1 && !console_handler);
        CHECK(fibers == 3 && deleted == fibers && !live_blocks);
        printf("Win64 Process: %u checks, %u switches, %u/%u fibers deleted, %u live blocks\n",
               checks, switches, deleted, fibers, live_blocks);
        exit(0);
    }
    if (narrow_guest) {
        CHECK(!status && fibers && deleted == fibers && !live_blocks);
        CHECK(created && closed == created && cleanups == 1 && queries == 1 && releases == queries);
        printf("Win64 narrowed Net: %u checks, %u/%u sockets closed, %u/%u fibers deleted, %u live blocks\n",
               checks, closed, created, deleted, fibers, live_blocks);
        exit(0);
    }
    if (loopback) {
        CHECK(fibers == 67 && deleted == fibers && cleanups == 1);
        CHECK(created == 70 && closed == created && received == 2 && sent == 2);
        CHECK(peak_read >= 65 && mixed >= 2 && clock_bound && socket_bound && timeouts == 3);
        CHECK(udp_reads == 2 && udp_sends == 2 && capped && probes && accepts == 131);
        CHECK(!sleeps && ticks == 6000001 && !live_blocks);
        printf("Win64 Tasks+Net: %u checks, %u switches, %u selects (%u mixed, %u peak reads), "
               "%u/%u sockets closed, %u/%u fibers deleted\n",
               checks, switches, waits, mixed, peak_read, closed, created, deleted, fibers);
        exit(0);
    }
    if (exec_guest) {
        CHECK(fibers == 2 && deleted == fibers && attempts == 2 && exits == 1);
        CHECK(pipes == 4 && clears == pipes && nowait == 2 && retired == issued && !active_attr_list);
        CHECK(written == 2 && writes == 3 && reads == 1 && peeks >= 4);
        CHECK(kills == 1 && cancelled_waits && sleeps && ticks < 20000000);
        printf("Win64 Tasks+Exec: %u checks, %u switches, %u polls, %u peeks, "
               "%u/%u handles closed, %u/%u fibers deleted\n",
               checks, switches, waits, peeks, retired, issued, deleted, fibers);
        exit(0);
    }
    CHECK(fibers == 20 && deleted == fibers);
    CHECK(live_blocks + 2 == startup_blocks);
    CHECK(sleeps == 7 && ticks == 126000001);
    printf("Win64 Tasks: %u checks, %u switches, %u sleeps, %u/%u fibers deleted\n",
           checks, switches, sleeps, deleted, fibers);
    exit(0);
}

static WIN uint64_t std_handle(unsigned id) {
    CHECK(id == (unsigned)-11 || ((test_guest || ambient_host_guest) && id == (unsigned)-12)
          || (pipe_child && id == (unsigned)-10));
    return (pipe_child && id == (unsigned)-10) ? 2 : 1;
}
static WIN int std_read(uint64_t h, char *dst, unsigned len, unsigned *n, void *over) {
    CHECK(pipe_child && h == 2 && !over && reads < 2 && writes == reads && len == 2 - reads);
    *dst = "ac"[reads++];
    *n = 1;
    return 1;
}
static WIN int std_write(uint64_t h, char *src, unsigned len, unsigned *n, void *over) {
    if (test_guest) {
        CHECK(h == 1 && !over && len > 0);
        CHECK(test_report_bytes + len < 65536);
        if (test_report_bytes == 0) CHECK(memmem(src, len, "second", 6) != NULL);
        fwrite(src, 1, len, stderr);
        test_report_bytes += len;
        ++test_report_writes;
        *n = len;
        return 1;
    }
    static const char expected[] = "win32-net-ok:udp=14,tcp=19/13,eof=0,denied=ok\r\n";
    CHECK(h == 1 && !over && !writes++);
    if (pipe_child) {
        CHECK(reads == 1 && len == 1 && *src == 'b');
    } else {
        CHECK(len == sizeof expected - 1 && !memcmp(src, expected, len));
    }
    *n = len;
    return 1;
}
static WIN void test_finish(unsigned status) {
    if (test_failure_guest) {
        CHECK(status == 64 && test_report_bytes > 0 && test_report_writes > 0);
        CHECK(fibers == 0);
        printf("Win64 @test suite: exit 64, %u report bytes, %u writes\n",
               test_report_bytes, test_report_writes);
    } else {
        CHECK(status == 0 && test_report_bytes == 0);
        CHECK(fibers == 0);
        printf("Win64 @test suite: pass, %u report bytes, %u writes\n",
               test_report_bytes, test_report_writes);
    }
    exit(0);
}
static WIN void key_ops_finish(unsigned status) {
    if (status) fprintf(stderr, "key-ops guest exit %u\n", status);
    CHECK(!status && current == &root && fibers && deleted == fibers && !live_blocks);
    // Two copies of a PSK show that its ticket opened, was sealed again and
    // gave the same PSK back.
    for (size_t n = 0; n < 4; ++n) CHECK(held[n].seen > (n == 1 || n == 2));
    for (size_t n = 5; n < HELD; ++n) CHECK(held[n].seen);
    CHECK(keys_made && points_made && keys_gone == keys_made);
    CHECK(secrets_made && secrets_gone == secrets_made);
    CHECK(in_block[0][0] && in_block[0][1] && in_block[1][0] && in_block[1][1]);
    unsigned raw = 0;
    for (size_t n = 0; n < privates; ++n) raw += private[n].raw;
    CHECK(expanded && ec_signed && rsa_signed);
    printf("Win64 served secrets: %u checks, %u switches, %u/%u fibers deleted, %u sealed, %u PSKs opened, "
           "%u/%u CNG keys and %u/%u CNG secrets destroyed, %u ECDSA and %u RSA signatures, "
           "%u private keys and %u raw secrets cleared, "
           "%u entropy draws, %u live blocks\n",
           checks, switches, deleted, fibers, held[0].seen, !!held[1].seen + !!held[2].seen, keys_gone, keys_made,
           secrets_gone, secrets_made, ec_signed, rsa_signed, (unsigned)privates - raw, raw, entropy_draws, live_blocks);
    exit(0);
}
static WIN void direct_finish(unsigned status) {
    if (pipe_child) {
        CHECK(!status && reads == 2 && writes == 1);
        printf("Win64 pipe child: %u checks, %u reads, %u writes\n", checks, reads, writes);
    } else {
        CHECK(status == 43 && queries == 1 && releases == 1 && !owned && writes == 1);
        CHECK(threads == 1 && handles == threads && cleanups == 1 && created == 4 && closed == created);
        CHECK(received == 32 && sent == 32 && waits >= 2);
        printf("Win64 loopback: %u checks, %u selects, %u/%u sockets closed\n", checks, waits, closed, created);
    }
    exit(0);
}

// The Dir laws work on real trees. Every opening call resolves the parent of
// its path here and must stay below a grant, whatever the guest checked.
#define DIRS "target/windows-dirs"
#define SCOPED "target/windows-scoped/home/.config/hirsel-smoke"
#define SCOPED_STATE "target/windows-scoped/state/hirsel-smoke"
static const struct { const char *guest, *host, *grant; } dir_mounts[] = {
    {"target\\windows-dirs", DIRS, DIRS},
    {"C:\\Users\\smoke", "target/windows-scoped/home", "target/windows-scoped/home"},
    {"D:\\state", "target/windows-scoped/state", SCOPED_STATE},
};
#define FILE_BASE 0x1000
static unsigned files, files_closed, finds, finds_closed, link_looks;
static int dos_error(void) {
    last_error = errno == ENOENT ? 2 : errno == ENOTDIR ? 3 : errno == EEXIST ? 183 :
                 errno == ENOTEMPTY ? 145 : errno == EBADF ? 6 : 5;
    return 0;
}
static char *native_path(const char *path, char *out, int opening) {
    size_t n = strlen(path), at = scoped_guest ? path[0] == 'D' ? 2 : 1 : 0, cut = strlen(dir_mounts[at].guest);
    CHECK(n < 1024 && !strchr(path, '/') && !strstr(path, ".."));
    CHECK(!strncmp(path, dir_mounts[at].guest, cut) && (!path[cut] || path[cut] == '\\'));
    strcpy(out, dir_mounts[at].host);
    size_t base = strlen(out);
    for (size_t i = cut; i <= n; ++i) out[base + i - cut] = path[i] == '\\' ? '/' : path[i];
    if (opening && out[base]) {
        char parent[PATH_MAX], real[PATH_MAX], root[PATH_MAX];
        CHECK(realpath(dir_mounts[at].grant, root));
        if (!strcmp(out, dir_mounts[at].grant)) {
            if (realpath(out, real)) CHECK(!strcmp(real, root));
        } else {
            strcpy(parent, out);
            *strrchr(parent, '/') = 0;
            if (realpath(parent, real)) {
                size_t length = strlen(root);
                CHECK(!strncmp(real, root, length) && (!real[length] || real[length] == '/'));
            }
        }
    }
    return out;
}
// The configuration base is relative, so it must be ignored for the profile.
static WIN unsigned scoped_variable(const char *name, char *out, unsigned size) {
    const char *value = !strcmp(name, "XDG_CONFIG_HOME") ? "target\\windows-scoped" :
                        !strcmp(name, "USERPROFILE") ? "C:\\Users\\smoke" :
                        !strcmp(name, "XDG_STATE_HOME") ? "D:/state/" : NULL;
    if (!value) { CHECK(!strcmp(name, "HOME")); last_error = 203; return 0; }
    size_t n = strlen(value);
    if (n >= size) return n + 1;
    strcpy(out, value);
    return n;
}
static unsigned dos_attributes(const char *path, const struct stat *st) {
    struct stat target;
    if (S_ISLNK(st->st_mode)) return path && !stat(path, &target) && S_ISDIR(target.st_mode) ? 0x410 : 0x400;
    return S_ISDIR(st->st_mode) ? 0x10 : 0x80;
}
static uint64_t dos_time(const struct stat *st) {
    return (uint64_t)st->st_mtim.tv_sec * 10000000 + st->st_mtim.tv_nsec / 100 + 116444736000000000;
}
static WIN int dir_attributes(const char *path, int level, unsigned *out) {
    char name[PATH_MAX];
    struct stat st;
    CHECK(!level);
    if (lstat(native_path(path, name, 0), &st)) return dos_error();
    uint64_t time = dos_time(&st);
    memset(out, 0, 36);
    out[0] = dos_attributes(name, &st);
    memcpy(out + 5, &time, 8);
    if (S_ISREG(st.st_mode)) out[8] = st.st_size;
    if (S_ISLNK(st.st_mode)) ++link_looks;
    return 1;
}
struct dir_fd_slot {
    int active;
    int is_dir;
    int is_link;
    char path[1024];
    DIR *enum_dir;
};
static struct dir_fd_slot dir_slots[FD_SETSIZE];

static uint32_t errno_to_ntstatus(int err) {
    switch (err) {
    case ENOENT: return 0xC0000034;
    case ENOTDIR: return 0xC0000103;
    case EISDIR: return 0xC00000BA;
    case EEXIST: return 0xC0000035;
    case ENOTEMPTY: return 0xC0000101;
    case ELOOP: return 0xC000050B;
    case ENAMETOOLONG: return 0xC0000106;
    case ENOSPC: return 0xC000007F;
    case EBADF: return 0xC0000008;
    case EINVAL: return 0xC000000D;
    default: return 0xC0000022;
    }
}
static WIN uint32_t dir_nt_to_dos(uint32_t status) {
    switch (status) {
    case 0xC0000034: return 2;
    case 0xC000003A: return 3;
    case 0xC0000035: return 183;
    case 0xC0000101: return 145;
    case 0xC0000008: return 6;
    default: return 5;
    }
}
static void record_dir_slot(int fd, const char *path, int is_dir, int is_link) {
    CHECK(fd >= 0 && fd < FD_SETSIZE && strlen(path) < sizeof dir_slots[fd].path);
    dir_slots[fd].active = 1;
    dir_slots[fd].is_dir = is_dir;
    dir_slots[fd].is_link = is_link;
    strcpy(dir_slots[fd].path, path);
    dir_slots[fd].enum_dir = NULL;
}
static WIN uint64_t dir_open(const char *path, unsigned access, unsigned share, void *security,
                             unsigned disposition, unsigned flags, void *template) {
    char name[PATH_MAX];
    struct stat st;
    CHECK(!security && !template && disposition == 3 && (flags & 0x02200000) == 0x02200000);
    native_path(path, name, 1);
    if (lstat(name, &st)) { dos_error(); return -1; }
    int fd;
    if (S_ISLNK(st.st_mode)) {
        ++link_looks;
        fd = open(name, O_PATH | O_NOFOLLOW | O_CLOEXEC);
    } else if (S_ISDIR(st.st_mode)) {
        fd = open(name, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
    } else {
        fd = open(name, O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
    }
    if (fd < 0) { dos_error(); return -1; }
    record_dir_slot(fd, name, S_ISDIR(st.st_mode), S_ISLNK(st.st_mode));
    ++files;
    return FILE_BASE + fd;
}
static WIN int dir_close(uint64_t h) {
    CHECK(h >= FILE_BASE);
    int fd = (int)(h - FILE_BASE);
    if (fd >= 0 && fd < FD_SETSIZE && dir_slots[fd].active) {
        if (dir_slots[fd].enum_dir) {
            CHECK(!closedir(dir_slots[fd].enum_dir));
            dir_slots[fd].enum_dir = NULL;
            ++finds_closed;
        }
        dir_slots[fd].active = 0;
    }
    CHECK(!close(fd));
    ++files_closed;
    return 1;
}
static WIN int dir_information(uint64_t h, unsigned *out) {
    struct stat st;
    CHECK(!fstat(h - FILE_BASE, &st));
    uint64_t time = dos_time(&st);
    memset(out, 0xaa, 52);
    out[0] = S_ISLNK(st.st_mode) ? 0x410
        : S_ISDIR(st.st_mode) ? 0x10
        : (st.st_mode & 0200) ? 0x80 : 0x01;
    memcpy(out + 5, &time, 8);
    out[7] = st.st_dev;
    out[8] = 0;
    out[9] = S_ISREG(st.st_mode) ? st.st_size : 0;
    out[11] = st.st_ino >> 32;
    out[12] = st.st_ino;
    return 1;
}
static WIN int dir_read(uint64_t h, void *to, unsigned len, unsigned *n, void *over) {
    ssize_t got = read(h - FILE_BASE, to, len);
    if (got < 0) return dos_error();
    *n = got;
    return 1;
}
static WIN int dir_write(uint64_t h, const void *from, unsigned len, unsigned *n, void *over) {
    ssize_t put = write(h - FILE_BASE, from, len);
    if (put < 0) return dos_error();
    *n = put;
    return 1;
}
static WIN int dir_seek(uint64_t h, int64_t to, int64_t *at, unsigned whence) {
    off_t now = lseek(h - FILE_BASE, to, whence);
    if (now < 0) return dos_error();
    if (at) *at = now;
    return 1;
}
static int decode_utf16_name(const uint16_t *buf, size_t byte_len, char *out, size_t room) {
    if (!byte_len) { out[0] = 0; return 0; }
    if (byte_len & 1) return -1;
    iconv_t conv = iconv_open("UTF-8", "UTF-16LE");
    CHECK(conv != (iconv_t)-1);
    char *in = (char *)buf;
    char *dst = out;
    size_t left = byte_len, avail = room - 1;
    size_t rc = iconv(conv, &in, &left, &dst, &avail);
    iconv_close(conv);
    if (rc == (size_t)-1 || left) return -1;
    *dst = 0;
    return (int)(dst - out);
}
static WIN uint32_t dir_nt_create_file(
    uint64_t *out_handle, uint32_t access, struct nt_object_attributes *oa,
    struct nt_io_status_block *iosb, uint64_t *alloc_size, uint32_t file_attrs,
    uint32_t share, uint32_t disp, uint32_t opts, void *ea, uint32_t ea_len) {
    CHECK(out_handle && oa && oa->length == 48 && oa->object_name && iosb && !alloc_size && !ea && !ea_len);
    CHECK(oa->root_directory >= FILE_BASE);
    int root_fd = (int)(oa->root_directory - FILE_BASE);
    CHECK(root_fd >= 0 && root_fd < FD_SETSIZE && dir_slots[root_fd].active && dir_slots[root_fd].is_dir);

    char rel[1024];
    int rel_len = decode_utf16_name(oa->object_name->buffer, oa->object_name->length, rel, sizeof rel);
    if (rel_len < 0) return 0xC0000033;

    if (rel_len == 0) {
        CHECK(disp == 1);
        int fd = openat(root_fd, ".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
        if (fd < 0) return errno_to_ntstatus(errno);
        record_dir_slot(fd, dir_slots[root_fd].path, 1, 0);
        ++files;
        *out_handle = FILE_BASE + fd;
        return 0;
    }

    int dont_reparse = (oa->attributes & 0x1000) != 0;
    int open_reparse = (opts & 0x00200000) != 0;
    int want_dir = (opts & 0x00000001) != 0;
    int want_nondir = (opts & 0x00000040) != 0;

    int cur_fd = root_fd;
    char cur_path[1024];
    strcpy(cur_path, dir_slots[root_fd].path);

    char *p = rel;
    while (1) {
        char *sep = strchr(p, '\\');
        if (!sep) break;
        *sep = 0;
        CHECK(*p && strcmp(p, ".") && strcmp(p, "..") && !strchr(p, '/'));
        struct stat st;
        if (fstatat(cur_fd, p, &st, AT_SYMLINK_NOFOLLOW)) {
            int err = errno;
            if (cur_fd != root_fd) close(cur_fd);
            return err == ENOENT ? 0xC000003A : errno_to_ntstatus(err);
        }
        if (S_ISLNK(st.st_mode)) {
            ++link_looks;
            CHECK(dont_reparse);
            if (cur_fd != root_fd) close(cur_fd);
            return 0xC000050B;
        }
        if (!S_ISDIR(st.st_mode)) {
            if (cur_fd != root_fd) close(cur_fd);
            return 0xC0000103;
        }
        int next_fd = openat(cur_fd, p, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
        if (cur_fd != root_fd) close(cur_fd);
        if (next_fd < 0) return errno_to_ntstatus(errno);
        cur_fd = next_fd;
        CHECK(strlen(cur_path) + 1 + strlen(p) < sizeof cur_path);
        strcat(cur_path, "/");
        strcat(cur_path, p);
        p = sep + 1;
    }

    CHECK(*p && strcmp(p, ".") && strcmp(p, "..") && !strchr(p, '/'));
    CHECK(strlen(cur_path) + 1 + strlen(p) < sizeof cur_path);
    char leaf_path[1024];
    snprintf(leaf_path, sizeof leaf_path, "%s/%s", cur_path, p);

    struct stat st;
    int exists = !fstatat(cur_fd, p, &st, AT_SYMLINK_NOFOLLOW);
    if (exists && S_ISLNK(st.st_mode)) {
        ++link_looks;
        if (dont_reparse) {
            if (cur_fd != root_fd) close(cur_fd);
            return 0xC000050B;
        }
        CHECK(open_reparse);
        if (disp == 2) {
            if (cur_fd != root_fd) close(cur_fd);
            return 0xC0000035;
        }
        int fd = openat(cur_fd, p, O_PATH | O_NOFOLLOW | O_CLOEXEC);
        int err = errno;
        if (cur_fd != root_fd) close(cur_fd);
        if (fd < 0) return errno_to_ntstatus(err);
        record_dir_slot(fd, leaf_path, 0, 1);
        ++files;
        *out_handle = FILE_BASE + fd;
        return 0;
    }

    uint32_t status = 0;
    int fd = -1;
    int is_dir = 0;
    if (want_dir && disp == 2) {
        if (mkdirat(cur_fd, p, 0700) < 0) status = errno_to_ntstatus(errno);
        else {
            fd = openat(cur_fd, p, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
            if (fd < 0) status = errno_to_ntstatus(errno);
            is_dir = 1;
        }
    } else if (want_dir) {
        CHECK(disp == 1);
        if (!exists) status = 0xC0000034;
        else if (!S_ISDIR(st.st_mode)) status = 0xC0000103;
        else {
            fd = openat(cur_fd, p, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
            if (fd < 0) status = errno_to_ntstatus(errno);
            is_dir = 1;
        }
    } else if (exists && S_ISDIR(st.st_mode)) {
        if (want_nondir) status = 0xC00000BA;
        else if (disp == 2) status = 0xC0000035;
        else {
            fd = openat(cur_fd, p, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
            if (fd < 0) status = errno_to_ntstatus(errno);
            is_dir = 1;
        }
    } else {
        int oflags = disp == 1 ? 0
                   : disp == 2 ? (O_CREAT | O_EXCL)
                   : disp == 3 ? O_CREAT
                   : disp == 5 ? (O_CREAT | O_TRUNC) : -1;
        CHECK(oflags >= 0);
        int want_r = (access & 0x01) != 0;
        int want_w = (access & 0x02) != 0;
        int amode = (want_r && want_w) ? O_RDWR : want_w ? O_WRONLY : O_RDONLY;
        mode_t mode = (file_attrs & 1) ? 0400 : 0600;
        fd = openat(cur_fd, p, amode | oflags | O_NOFOLLOW | O_CLOEXEC, mode);
        if (fd < 0) status = errno_to_ntstatus(errno);
    }

    if (cur_fd != root_fd) close(cur_fd);
    if (status) return status;
    record_dir_slot(fd, leaf_path, is_dir, 0);
    ++files;
    *out_handle = FILE_BASE + fd;
    return 0;
}
static WIN uint32_t dir_nt_query_dir(
    uint64_t h, uint64_t event, void *apc, void *apc_ctx,
    struct nt_io_status_block *iosb, void *buf, uint32_t buf_len,
    uint32_t info_class, uint8_t single, void *mask, uint8_t restart) {
    CHECK(!event && !apc && !apc_ctx && iosb && buf && buf_len >= 68 && info_class == 1 && single == 1 && !mask && !restart);
    CHECK(h >= FILE_BASE);
    int fd = (int)(h - FILE_BASE);
    CHECK(fd >= 0 && fd < FD_SETSIZE && dir_slots[fd].active && dir_slots[fd].is_dir);
    if (!dir_slots[fd].enum_dir) {
        int dup_fd = dup(fd);
        CHECK(dup_fd >= 0);
        dir_slots[fd].enum_dir = fdopendir(dup_fd);
        CHECK(dir_slots[fd].enum_dir);
        ++finds;
    }
    struct dirent *e = readdir(dir_slots[fd].enum_dir);
    if (!e) return 0x80000006;
    struct stat st;
    CHECK(!fstatat(fd, e->d_name, &st, AT_SYMLINK_NOFOLLOW));
    memset(buf, 0, 64);
    uint32_t attrs = S_ISLNK(st.st_mode) ? 0x410
        : S_ISDIR(st.st_mode) ? 0x10
        : (st.st_mode & 0200) ? 0x80 : 0x01;
    int wchars = wide(65001, 8, e->d_name, (int)strlen(e->d_name), (char *)buf + 64, (int)(buf_len - 64) / 2);
    CHECK(wchars > 0);
    uint32_t name_bytes = (uint32_t)wchars * 2;
    memcpy((char *)buf + 56, &attrs, 4);
    memcpy((char *)buf + 60, &name_bytes, 4);
    return 0;
}
static WIN uint32_t dir_nt_set_info(
    uint64_t h, struct nt_io_status_block *iosb, const void *buf, uint32_t buf_len, uint32_t info_class) {
    CHECK(h >= FILE_BASE && iosb && buf);
    int fd = (int)(h - FILE_BASE);
    CHECK(fd >= 0 && fd < FD_SETSIZE && dir_slots[fd].active);
    if (info_class == 4) { // FileBasicInformation
        CHECK(buf_len >= 40);
        uint32_t attrs;
        memcpy(&attrs, (const char *)buf + 32, 4);
        if (!(attrs & 1) && !dir_slots[fd].is_link) {
            CHECK(!fchmod(fd, dir_slots[fd].is_dir ? 0700 : 0600));
        }
        return 0;
    }
    // Every other deletion meets a file system that only knows the older class, which keeps
    // the name for as long as any other handle is open.
    static unsigned deletions;
    static uint64_t refused;
    if (info_class == 64 && deletions++ % 2) { refused = h; return 0xC000000D; }
    if (info_class == 64 || info_class == 13) { // FileDispositionInformation(Ex)
        uint32_t flags = ((const uint8_t *)buf)[0];
        if (info_class == 64) { CHECK(buf_len == 4); memcpy(&flags, buf, 4); }
        else CHECK(buf_len == 1 && refused == h);
        refused = 0;
        CHECK(flags == (info_class == 64 ? 3 : 1) && !dir_slots[fd].is_link);
        int rc = dir_slots[fd].is_dir ? rmdir(dir_slots[fd].path) : unlink(dir_slots[fd].path);
        if (rc < 0) refused = h;
        if (rc < 0) return errno_to_ntstatus(errno);
        return 0;
    }
    if (info_class == 10) { // FileRenameInformation
        CHECK(buf_len >= 20 && !dir_slots[fd].is_link);
        uint8_t replace = ((const uint8_t *)buf)[0];
        uint64_t dst_root_h;
        uint32_t name_bytes;
        memcpy(&dst_root_h, (const char *)buf + 8, 8);
        memcpy(&name_bytes, (const char *)buf + 16, 4);
        CHECK(dst_root_h >= FILE_BASE && name_bytes > 0 && 20 + name_bytes <= buf_len);
        int dst_fd = (int)(dst_root_h - FILE_BASE);
        CHECK(dst_fd >= 0 && dst_fd < FD_SETSIZE && dir_slots[dst_fd].active && dir_slots[dst_fd].is_dir);
        char leaf[512];
        int leaf_len = decode_utf16_name((const uint16_t *)((const char *)buf + 20), name_bytes, leaf, sizeof leaf);
        CHECK(leaf_len > 0 && !strchr(leaf, '/') && !strchr(leaf, '\\') && strcmp(leaf, ".") && strcmp(leaf, ".."));
        char dst_path[1024];
        CHECK(strlen(dir_slots[dst_fd].path) + 1 + strlen(leaf) < sizeof dst_path);
        snprintf(dst_path, sizeof dst_path, "%s/%s", dir_slots[dst_fd].path, leaf);
        int rc = renameat2(AT_FDCWD, dir_slots[fd].path, AT_FDCWD, dst_path, replace ? 0 : RENAME_NOREPLACE);
        if (rc < 0) return errno_to_ntstatus(errno);
        strcpy(dir_slots[fd].path, dst_path);
        return 0;
    }
    CHECK(0 && "unexpected NtSetInformationFile class");
    return 0xC000000D;
}
static WIN int dir_make(const char *path, void *security) {
    char name[PATH_MAX];
    return !mkdir(native_path(path, name, 1), 0700) || dos_error();
}
static unsigned entries_left(const char *path) {
    struct dirent *e;
    unsigned left = 0;
    DIR *d = opendir(path);
    CHECK(d);
    while ((e = readdir(d))) left += strcmp(e->d_name, ".") && strcmp(e->d_name, "..");
    closedir(d);
    return left;
}
static WIN void dir_finish(unsigned status) {
    if (status) fprintf(stderr, "Dir guest exit %u (error %d)\n", status, last_error);
    CHECK(!status && link_looks && files_closed == files && finds_closed == finds && !live_blocks);
    if (scoped_guest) {
        CHECK(files > 20 && !entries_left(SCOPED) && entries_left(SCOPED_STATE) == 1);
        CHECK(entries_left("target/windows-scoped") == 3 && entries_left("target/windows-scoped/home") == 1);
    } else CHECK(files > 100 && finds >= 2 && entries_left(DIRS) == 1);
    CHECK(!access(scoped_guest ? "target/windows-scoped/windows-secret" : "target/windows-secret", F_OK));
    printf("Win64 %s: %u checks, %u/%u files closed, %u/%u listings closed, %u live blocks\n",
           scoped_guest ? "scoped Dirs" : "Dir views", checks, files_closed, files, finds_closed, finds, live_blocks);
    exit(0);
}

static WIN void pq_finish(unsigned status) {
    if (status) fprintf(stderr, "PQ guest exit %u\n", status);
    CHECK(!status && !live_blocks && entropy_draws);
    // Both sides had the same key material at once, and only the client that of
    // a changed answer.
    for (size_t n = 0; n < MATERIAL; ++n) CHECK(material[n].seen == (n % 3 ? 1 : 2));
    printf("Win64 PQ exchange: %u checks, %u entropy draws, %u kinds of key material, %u secrets cleared, %u live blocks\n",
           checks, entropy_draws, (unsigned)MATERIAL, (unsigned)privates, live_blocks);
    exit(0);
}
static WIN void ml_dsa_finish(unsigned status) {
    if (status) fprintf(stderr, "ML-DSA guest exit %u\n", status);
    CHECK(!status && !live_blocks && entropy_draws && verified && forged);
    CHECK(lattices > verified);
    printf("Win64 ML-DSA-65: %u checks, %u entropy draws, %u signatures verified and %u forgeries refused, "
           "%u signing spaces and %u secrets cleared, %u live blocks\n",
           checks, entropy_draws, verified, forged, lattices, (unsigned)privates, live_blocks);
    exit(0);
}
// The seeds of RFC 8032, section 7.1, tests 1 and 2. The guest makes keys of them
// with no provider, and no freed block may hold one or what SHA-512 makes of it.
static void scalars_start(void) {
    static const char *const seeds[] = {
        "\x9d\x61\xb1\x9d\xef\xfd\x5a\x60\xba\x84\x4a\xf4\x92\xec\x2c\xc4\x44\x49\xc5\x69\x7b\x32\x69\x19\x70\x3b\xac\x03\x1c\xae\x7f\x60",
        "\x4c\xcd\x08\x9b\x28\xff\x96\xda\x9d\xb6\xc3\x46\xec\x11\x4e\x0f\x5b\x8a\x31\x9f\x35\xab\xa6\x24\xda\x8c\xf6\xed\x4f\xb8\xa6\xfb",
    };
    for (size_t n = 0; n < sizeof seeds / sizeof *seeds; ++n) make_private((const unsigned char *)seeds[n], 32, 1);
    points_made = 1;
}
static WIN void scalars_finish(unsigned status) {
    if (status) fprintf(stderr, "Scalars guest exit %u\n", status);
    CHECK(!status && !live_blocks && !fibers && !entropy_draws);
    printf("Win64 scalars and seeds: %u checks, %u secrets cleared, %u live blocks\n",
           checks, (unsigned)privates, live_blocks);
    exit(0);
}
static WIN void verifiers_finish(unsigned status) {
    if (status) fprintf(stderr, "Verifiers guest exit %u\n", status);
    CHECK(!status && current == &root && fibers && deleted == fibers && !live_blocks && ec_signed);
    printf("Win64 verifiers: %u checks, %u entropy draws, %u P-256 signatures of the host, %u/%u fibers deleted, "
           "%u live blocks\n", checks, entropy_draws, ec_signed, deleted, fibers, live_blocks);
    exit(0);
}
// The guest's output is for a comparison with what the same program writes on Linux.
static WIN int tls_crypto_write(uint64_t h, char *src, unsigned len, unsigned *n, void *over) {
    CHECK(h == 1 && !over && fwrite(src, 1, len, stdout) == len);
    *n = len;
    return 1;
}
// The TLS auth guest's credential, as itself and as a JSON string, a form field
// and base64, and the seeds of its two Ed25519 keys. No block may hold one when
// the guest gives it back, which covers the buffers that a sealed write renders.
static void tls_live_start(void) {
    static const char *const sealed[] = {
        "sealed \"33\" \\+/ word\xfe", "sealed \\\"33\\\" \\\\+/ word\xfe",
        "sealed+%2233%22+%5C%2B%2F+word%FE", "c2VhbGVkICIzMyIgXCsvIHdvcmT+dGFpbA==",
    };
    for (size_t n = 0; n < sizeof sealed / sizeof *sealed; ++n)
        make_private((const unsigned char *)sealed[n], strlen(sealed[n]), 1);
    make_private((const unsigned char *)"\x75\x95\x78\x05\x95\x02\x89\x44\xf7\xb2\x01\xc0\x3b\x80\x7c\xdd\xcb\x17\xc8\x19\xf4\x5b\xdc\x0e\xa5\x29\xf3\x76\x5f\xbe\x4a\xb2", 32, 1);
    make_private((const unsigned char *)"\xf5\x2b\x06\x41\xe3\xd9\xfd\xbe\xe4\x05\x44\x92\xb1\x16\x95\x0a\xd2\xf4\x54\xf6\x68\x82\xe6\xca\x8f\x6f\xc0\x45\x2b\xbb\x4f\x2c", 32, 1);
}
// The current user's ROOT store holds one entry that is no certificate, then those
// of the PEM file that LOADER_ROOTS names. A context lives until the next one or
// the close, and its bytes go bad with it.
struct cert_context { unsigned encoding; unsigned char *der; unsigned size; void *info, *store; };
static STACK_OF(X509) *store_roots;
static struct cert_context *shown;
static int store_at;
static unsigned stores, stores_closed, roots_shown;
static WIN void *cert_open(uint64_t provider, const uint16_t *name) {
    CHECK(!provider && wide_is(name, "ROOT") && !store_roots);
    CHECK(store_roots = sk_X509_new_null());
    const char *path = getenv("LOADER_ROOTS");
    FILE *f = path ? fopen(path, "r") : NULL;
    for (X509 *one; f && (one = PEM_read_X509(f, NULL, NULL, NULL));) CHECK(sk_X509_push(store_roots, one));
    if (f) fclose(f);
    store_at = -1;
    ++stores;
    return &store_roots;
}
static void cert_gone(void) {
    if (!shown) return;
    memset(shown->der, 0xaa, shown->size);
    free(shown->der);
    memset(shown, 0xaa, sizeof *shown);
    free(shown);
    shown = NULL;
}
static WIN struct cert_context *cert_next(void *store, struct cert_context *before) {
    CHECK(store == &store_roots && store_roots && before == shown);
    if (!before) store_at = -1;
    cert_gone();
    if (store_at >= sk_X509_num(store_roots)) return NULL;
    CHECK(shown = calloc(1, sizeof *shown));
    shown->encoding = 1;
    shown->store = store;
    if (store_at < 0) {
        CHECK(shown->der = malloc(shown->size = 3));
        memcpy(shown->der, "\x30\x82\xff", 3);
    } else CHECK((int)(shown->size = i2d_X509(sk_X509_value(store_roots, store_at), &shown->der)) > 0);
    ++store_at;
    ++roots_shown;
    return shown;
}
static WIN int cert_close(void *store, unsigned flags) {
    CHECK(store == &store_roots && store_roots && !flags && !shown);
    sk_X509_pop_free(store_roots, X509_free);
    store_roots = NULL;
    ++stores_closed;
    return 1;
}
static WIN unsigned trust_variable(const char *name, char *out, unsigned size) {
    CHECK(!strcmp(name, "SSL_CERT_FILE"));
    const char *value = getenv(name);
    if (!value) { last_error = 203; return 0; }
    size_t n = strlen(value);
    if (n >= size) return n + 1;
    strcpy(out, value);
    return n;
}
static WIN uint64_t trust_open(const char *path, unsigned access, unsigned share, void *security,
                               unsigned disposition, unsigned flags, void *template) {
    CHECK(access == 0x80000000 && (share & 1) && !security && disposition == 3 && flags == 128 && !template);
    int fd = open(path, O_RDONLY | O_CLOEXEC);
    if (fd < 0) { dos_error(); return -1; }
    ++files;
    return FILE_BASE + fd;
}
static WIN void tls_live_finish(unsigned status) {
    if (status) fprintf(stderr, "TLS live guest exit %u\n", status);
    CHECK(!status && current == &root && fibers && deleted == fibers && !live_blocks);
    // The guest leaves data queued on both plain and encrypted streams.
    if (streams_guest) CHECK(drained_sockets >= 2);
    // A provided Net opens no socket of the system.
    CHECK((created == 0) == served_tls_guest && closed == created && (entropy_draws || udp_group_guest));
    CHECK(keys_gone == keys_made && secrets_gone == secrets_made);
    CHECK(files == files_closed && stores == stores_closed && !shown);
    CHECK(!stores || !getenv("SSL_CERT_FILE"));
    if (stores || files) fprintf(stderr, "%u/%u stores closed after %u certificates, %u/%u root files closed\n",
                                 stores_closed, stores, roots_shown, files_closed, files);
    fprintf(stderr, "Win64 %s: %u checks, %u/%u sockets closed, %u entropy draws, %u/%u keys and %u/%u agreements destroyed, "
            "%u/%u fibers deleted, %u live blocks\n",
            udp_group_guest ? "UDP group" : served_tls_guest ? "served TLS" : "TLS live", checks, closed, created, entropy_draws, keys_gone, keys_made, secrets_gone, secrets_made,
            deleted, fibers, live_blocks);
    exit(0);
}
static WIN void tls_crypto_finish(unsigned status) {
    if (status) fprintf(stderr, "TLS guest exit %u\n", status);
    CHECK(!status && current == &root && fibers && deleted == fibers && !live_blocks);
    CHECK(keys_made && keys_gone == keys_made && secrets_made && secrets_gone == secrets_made);
    CHECK(material[0].seen >= 2 && material[3].seen >= 2 && retirements);
    for (size_t n = 0; n < TRACED; ++n) {
        if (!traced[n].seen) fprintf(stderr, "not derived: %s\n", traced[n].name);
        CHECK(traced[n].seen);
    }
    fprintf(stderr, "Win64 TLS crypto: %u checks, %u entropy draws, %u/%u keys and %u/%u agreements destroyed, "
            "%u published secrets, none of %u secrets left behind, %u/%u fibers deleted, %u live blocks\n",
            checks, entropy_draws, keys_gone, keys_made, secrets_gone, secrets_made, (unsigned)TRACED,
            (unsigned)privates, deleted, fibers, live_blocks);
    exit(0);
}
static WIN uint64_t unused_import(void) { return 0; }
static void *thunk(const char *name) {
    static const struct { const char *name; void *fn; } pool_imports[] = {
        {"CreateThread", start_worker}, {"WaitForSingleObject", worker_wait},
        {"CloseHandle", worker_close}, {"CreateEventW", create_event}, {"SetEvent", set_event},
        {"GetActiveProcessorCount", processors}, {"TlsAlloc", tls_alloc}, {"TlsGetValue", tls_get},
        {"TlsSetValue", tls_set}, {"TlsFree", tls_free},
    };
    static const struct { const char *name; void *fn; } dir_imports[] = {
        {"GetFileAttributesExA", dir_attributes}, {"CreateFileA", dir_open}, {"CloseHandle", dir_close},
        {"GetFileInformationByHandle", dir_information}, {"ReadFile", dir_read}, {"WriteFile", dir_write},
        {"SetFilePointerEx", dir_seek}, {"CreateDirectoryA", dir_make},
        {"MultiByteToWideChar", wide}, {"WideCharToMultiByte", wide_to_utf8},
        {"NtCreateFile", dir_nt_create_file}, {"NtQueryDirectoryFile", dir_nt_query_dir},
        {"NtSetInformationFile", dir_nt_set_info}, {"RtlNtStatusToDosError", dir_nt_to_dos},
        {"GetLastError", error}, {"ExitProcess", dir_finish},
    };
    if (ambient_host_guest && !strcmp(name, "GetStdHandle")) return std_handle;
    if (ambient_host_guest && !strcmp(name, "BCryptGenRandom")) return fill_random;
    if (scoped_guest && !strcmp(name, "GetEnvironmentVariableA")) return scoped_variable;
    if (dirs_guest)
        for (size_t i = 0; i < sizeof dir_imports / sizeof *dir_imports; ++i)
            if (!strcmp(name, dir_imports[i].name)) return dir_imports[i].fn;
    if (memory_guest) {
        if (!strcmp(name, "RegisterClassExW")) return register_class;
        if (!strcmp(name, "LoadLibraryExW")) return system_library;
        if (!strcmp(name, "GetProcAddress")) return system_export;
        if (!strcmp(name, "AddVectoredExceptionHandler")) return fault_handler;
        if (!strcmp(name, "VirtualAlloc")) return pages;
        if (!strcmp(name, "GetStdHandle")) return stop_handle;
        if (!strcmp(name, "WriteFile")) return stop_write;
        if (!strcmp(name, "ExitProcess")) return memory_finish;
    }
    if (cores_guest || memory_guest)
        for (size_t i = 0; i < sizeof pool_imports / sizeof *pool_imports; ++i)
            if (!strcmp(name, pool_imports[i].name)) return pool_imports[i].fn;
    if (!strcmp(name, "SetConsoleCtrlHandler")) return set_console;
    if (!strcmp(name, "AcquireSRWLockExclusive")) return acquire;
    if (!strcmp(name, "ReleaseSRWLockExclusive")) return release_lock;
    if (provided_guest) {
        if (!strcmp(name, "GetSystemTimeAsFileTime")) return wall_clock;
        if (!strcmp(name, "BCryptGenRandom")) return fill_random;
        if (!strcmp(name, "Sleep")) return task_sleep;
        if (!strcmp(name, "ExitProcess")) return provided_finish;
    }
    if (served_clock_cores_guest && !strcmp(name, "GetSystemTimeAsFileTime")) return wall_clock;
    if (served_clock_cores_guest && !strcmp(name, "ExitProcess")) return task_finish;
    if (key_ops_guest) {
        if (!strcmp(name, "BCryptGenRandom")) return fill_random;
        if (!strcmp(name, "ExitProcess")) return key_ops_finish;
    }
    if (pq_guest) {
        if (!strcmp(name, "BCryptGenRandom")) return fill_random;
        if (!strcmp(name, "ExitProcess")) return pq_finish;
    }
    if (ml_dsa_guest) {
        if (!strcmp(name, "BCryptGenRandom")) return fill_random;
        if (!strcmp(name, "ExitProcess")) return ml_dsa_finish;
    }
    if (scalars_guest && !strcmp(name, "ExitProcess")) return scalars_finish;
    if (verifiers_guest) {
        if (!strcmp(name, "BCryptGenRandom")) return fill_random;
        if (!strcmp(name, "ExitProcess")) return verifiers_finish;
    }
    if (tls_live_guest) {
        if (!strcmp(name, "BCryptGenRandom")) return fill_random;
        if (!strcmp(name, "GetSystemTimeAsFileTime")) return wall_clock_real;
        if (!strcmp(name, "GetStdHandle")) return std_handle;
        if (!strcmp(name, "WriteFile")) return tls_crypto_write;
        if (!strcmp(name, "ExitProcess")) return tls_live_finish;
        if (!strcmp(name, "CertOpenSystemStoreW")) return cert_open;
        if (!strcmp(name, "CertEnumCertificatesInStore")) return cert_next;
        if (!strcmp(name, "CertCloseStore")) return cert_close;
        if (!strcmp(name, "GetEnvironmentVariableA")) return trust_variable;
        if (!strcmp(name, "CreateFileA")) return trust_open;
        if (!strcmp(name, "ReadFile")) return dir_read;
        if (!strcmp(name, "CloseHandle")) return dir_close;
    }
    if (tls_crypto_guest) {
        if (!strcmp(name, "BCryptGenRandom")) return fill_random;
        if (!strcmp(name, "GetStdHandle")) return std_handle;
        if (!strcmp(name, "WriteFile")) return tls_crypto_write;
        if (!strcmp(name, "ExitProcess")) return tls_crypto_finish;
    }
    if (test_guest) {
        if (!strcmp(name, "GetStdHandle")) return std_handle;
        if (!strcmp(name, "WriteFile")) return std_write;
        if (!strcmp(name, "ExitProcess")) return test_finish;
    }
    static const struct { const char *name; void *fn; } task_imports[] = {
        {"ConvertThreadToFiber", convert_fiber}, {"CreateFiber", create_fiber},
        {"SwitchToFiber", switch_fiber}, {"DeleteFiber", delete_fiber},
        {"Sleep", task_sleep}, {"ExitProcess", task_finish},
    };
    if (task_guest)
        for (size_t i = 0; i < sizeof task_imports / sizeof *task_imports; ++i)
            if (!strcmp(name, task_imports[i].name)) return task_imports[i].fn;
    static const struct { const char *name; void *fn; } exec_imports[] = {
        {"GetFileAttributesExA", attributes}, {"MultiByteToWideChar", wide},
        {"CreateFileA", nul}, {"CreateFileW", exec_open_pe}, {"SetFilePointerEx", exec_seek},
        {"GetFileInformationByHandle", exec_dir_info}, {"NtCreateFile", exec_nt_open},
        {"InitializeProcThreadAttributeList", exec_init_attr},
        {"UpdateProcThreadAttribute", exec_update_attr},
        {"DeleteProcThreadAttributeList", exec_delete_attr},
        {"CreatePipe", create_pipe}, {"SetHandleInformation", clear_inherit},
        {"SetNamedPipeHandleState", set_pipe_mode},
        {"CreateProcessW", launch_process}, {"ReadFile", read_pipe}, {"WriteFile", write_pipe},
        {"PeekNamedPipe", peek_pipe}, {"GetLastError", error}, {"CloseHandle", exec_close},
        {"WaitForSingleObject", wait_process}, {"GetExitCodeProcess", exit_code},
        {"TerminateProcess", terminate}, {"ExitProcess", exec_finish},
    };
    if (exec_guest)
        for (size_t i = 0; i < sizeof exec_imports / sizeof *exec_imports; ++i)
            if (!strcmp(name, exec_imports[i].name)) return exec_imports[i].fn;
    if (pipe_child || (loopback && !task_guest)) {
        if (!strcmp(name, "GetStdHandle")) return std_handle;
        if (!strcmp(name, "ReadFile")) return std_read;
        if (!strcmp(name, "WriteFile")) return std_write;
        if (!strcmp(name, "ExitProcess")) return direct_finish;
    }
    static const struct { const char *name; void *fn; } loop_imports[] = {
        {"WSASocketW", posix_open}, {"SetHandleInformation", posix_clear_inherit},
        {"ioctlsocket", posix_nonblock}, {"closesocket", posix_close},
        {"setsockopt", posix_option}, {"getsockopt", posix_get_option}, {"bind", posix_bind},
        {"getsockname", posix_name}, {"getpeername", posix_peer}, {"listen", posix_listen},
        {"connect", posix_connect}, {"accept", posix_accept}, {"send", posix_send},
        {"recv", posix_recv}, {"select", posix_select}, {"shutdown", posix_shutdown},
        {"sendto", posix_sendto}, {"recvfrom", posix_recvfrom}, {"Sleep", task_sleep},
    };
    if (loopback)
        for (size_t i = 0; i < sizeof loop_imports / sizeof *loop_imports; ++i)
            if (!strcmp(name, loop_imports[i].name)) return loop_imports[i].fn;
    static const struct { const char *name; void *fn; } imports[] = {
        {"GetProcessHeap", heap}, {"GetCommandLineA", command_line},
        {"QueryPerformanceFrequency", frequency}, {"QueryPerformanceCounter", counter},
        {"HeapAlloc", allocate}, {"HeapReAlloc", resize}, {"HeapFree", release},
        {"CreateThread", create_thread}, {"WaitForSingleObject", wait_thread},
        {"CloseHandle", close_handle}, {"WSAStartup", startup}, {"WSACleanup", cleanup}, {"WSAGetLastError", error},
        {"inet_pton", literal}, {"getaddrinfo", lookup}, {"freeaddrinfo", free_result},
        {"WSASocketW", open_socket}, {"SetHandleInformation", socket_clear_inherit},
        {"ioctlsocket", nonblocking}, {"setsockopt", set_option},
        {"getsockopt", get_option}, {"bind", bind_socket}, {"getsockname", socket_name},
        {"listen", listen_socket}, {"connect", connect_socket}, {"accept", accept_socket},
        {"send", send_bytes}, {"select", wait_socket}, {"closesocket", close_socket},
        {"BCryptHash", hash}, {"BCryptGenerateSymmetricKey", gcm_key}, {"BCryptDestroyKey", key_done},
        {"BCryptImportKeyPair", ecc_key}, {"BCryptExportKey", ecc_public}, {"BCryptSecretAgreement", ecc_agree},
        {"BCryptDeriveKey", raw_secret}, {"BCryptDestroySecret", secret_done},
        {"BCryptEncrypt", gcm_seal}, {"BCryptDecrypt", gcm_open}, {"BCryptSignHash", sign_hash},
        {"ExitProcess", finish},
    };
    for (size_t i = 0; i < sizeof(imports) / sizeof(*imports); ++i)
        if (!strcmp(name, imports[i].name)) return imports[i].fn;
    return (void *)unused_import;
}

static uint32_t word(const unsigned char *p) {
    uint32_t v;
    memcpy(&v, p, sizeof(v));
    return v;
}

int main(int argc, char **argv) {
    if (argc == 4 && !strcmp(argv[1], "--host-memory")) {
        memory_guest = task_guest = 1;
        refuse_growth = !strcmp(argv[2], "grow");
        refuse_owner = !strcmp(argv[2], "owner");
        if (!refuse_growth && !refuse_owner) {
            char *end;
            unsigned long index = strtoul(argv[2], &end, 10);
            CHECK(index && index <= UINT_MAX && !*end);
            refuse_at = index;
        }
        argv += 2;
    } else if (argc == 3 && (!strcmp(argv[1], "--ambient") || !strcmp(argv[1], "--ambient-host") ||
                      !strcmp(argv[1], "--connections"))) {
        connections_guest = !strcmp(argv[1], "--connections");
        ambient_host_guest = !strcmp(argv[1], "--ambient-host");
        task_guest = cores_guest = ambient_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--cores")) {
        task_guest = cores_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--served-clock-cores")) {
        // The guest combines a direct Clock with a served virtual clock and
        // the Cores scheduler. Keep the ordinary Cores finish checks while
        // supplying the direct wall-clock import as well.
        task_guest = cores_guest = served_clock_cores_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--served-key-ops")) {
        key_ops_guest = 1;
        task_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--pq-exchange")) {
        task_guest = pq_guest = 1;
        pq_start(0);
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--ml-dsa")) {
        task_guest = ml_dsa_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--scalars")) {
        scalars_guest = 1;
        scalars_start();
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--verifiers")) {
        task_guest = verifiers_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--udp-group")) {
        task_guest = loopback = tls_live_guest = udp_group_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--served-tls")) {
        task_guest = loopback = tls_live_guest = served_tls_guest = 1;
        argv++;
    } else if (argc == 3 && (!strcmp(argv[1], "--tls-live") || !strcmp(argv[1], "--tls-streams"))) {
        streams_guest = !strcmp(argv[1], "--tls-streams");
        task_guest = loopback = tls_live_guest = 1;
        tls_live_start();
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--tls-crypto")) {
        task_guest = tls_crypto_guest = 1;
        tls_crypto_start();
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--served-net-ops")) {
        served_net_guest = 1;
        task_guest = 1;
        argv++;
    } else if (argc == 3 && (!strcmp(argv[1], "--test-pass") || !strcmp(argv[1], "--test-fail"))) {
        test_guest = 1;
        test_failure_guest = !strcmp(argv[1], "--test-fail");
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--process")) {
        task_guest = process_guest = 1;
        argv++;
    } else if (argc == 3 && (!strcmp(argv[1], "--ctrl-c") || !strcmp(argv[1], "--break") || !strcmp(argv[1], "--close"))) {
        console_guest = !strcmp(argv[1], "--ctrl-c") ? 1 : !strcmp(argv[1], "--break") ? 2 : 3;
        task_guest = 1;
        argv++;
    } else if (argc == 3 && (!strcmp(argv[1], "--clock") || !strcmp(argv[1], "--random") ||
                             !strcmp(argv[1], "--provided") || !strcmp(argv[1], "--local-connections"))) {
        provided_guest = !strcmp(argv[1], "--clock") ? 1 : !strcmp(argv[1], "--random") ? 2 :
                         !strcmp(argv[1], "--provided") ? 3 : 4;
        task_guest = provided_guest < 3;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--dirs")) {
        dirs_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--scoped")) {
        dirs_guest = scoped_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--net")) {
        loopback = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--pipe-child")) {
        pipe_child = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--tasks-exec")) {
        task_guest = exec_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--tasks-net")) {
        task_guest = loopback = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--net-narrow")) {
        task_guest = loopback = narrow_guest = 1;
        argv++;
    } else if (argc == 3 && !strcmp(argv[1], "--tasks")) {
        task_guest = 1;
        argv++;
    } else if (argc == 3 && (!strcmp(argv[1], "--exec") || !strcmp(argv[1], "--smoke"))) {
        exec_guest = 1;
        smoke = !strcmp(argv[1], "--smoke");
        argv++;
    } else if (argc != 2) return 2;
    FILE *f = fopen(argv[1], "rb");
    unsigned char header[1024];
    CHECK(f && fread(header, 1, sizeof(header), f) == sizeof(header));
    CHECK(!memcmp(header, "MZ", 2) && word(header + 60) == 128);
    unsigned sections = memory_guest ? 7 : 5;
    CHECK(!memcmp(header + 128, "PE\0\0\x64\x86", 6) && (word(header + 134) & 0xffff) == sections);
    unsigned char *opt = header + 0x98;
    CHECK((word(opt) & 0xffff) == 0x20b);
    size_t length = word(opt + 56);
    unsigned char *base = mmap(NULL, length, PROT_READ | PROT_WRITE,
                               MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    CHECK(base != MAP_FAILED);
    for (unsigned i = 0; i < sections; i++) {
        unsigned char *s = header + 0x188 + i * 40;
        size_t rva = word(s + 12), bytes = word(s + 16);
        CHECK(rva + bytes <= length && !fseek(f, word(s + 20), SEEK_SET));
        CHECK(fread(base + rva, 1, bytes, f) == bytes);
    }
    fclose(f);
    uint64_t preferred, moved;
    memcpy(&preferred, opt + 24, 8);
    unsigned char *fixes = base + word(opt + 152), *end = fixes + word(opt + 156);
    for (; fixes < end; fixes += word(fixes + 4)) {
        for (uint32_t i = 8; i < word(fixes + 4); i += 2) {
            uint32_t fix = word(fixes + i) & 0xffff;
            if (fix >> 12 == 0) continue;
            CHECK(fix >> 12 == 10);
            unsigned char *site = base + word(fixes) + (fix & 4095);
            memcpy(&moved, site, 8);
            moved += (uint64_t)base - preferred;
            memcpy(site, &moved, 8);
        }
    }
    unsigned char *dir = base + word(opt + 120);
    for (; word(dir); dir += 20) {
        uint64_t *names = (uint64_t *)(base + word(dir));
        void **iat = (void **)(base + word(dir + 16));
        for (; *names; names++) *iat++ = thunk((char *)base + *names + 2);
    }
    CHECK(!mprotect(base + 4096, word(header + 0x188 + 8), PROT_READ | PROT_EXEC));
    CHECK(!getrlimit(RLIMIT_STACK, &reserve));
    memcpy(&reserve.rlim_cur, opt + 72, 8);
    CHECK(!setrlimit(RLIMIT_STACK, &reserve));
    ((void (WIN *)(void))(base + word(opt + 16)))();
    return 1;
}
