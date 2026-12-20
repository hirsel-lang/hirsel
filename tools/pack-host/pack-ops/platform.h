#ifndef HIRSEL_PACK_PLATFORM_H
#define HIRSEL_PACK_PLATFORM_H

#ifdef __linux__
#include <sys/syscall.h>

#define os_socketpair(...) syscall(SYS_socketpair, __VA_ARGS__)
#define os_shutdown(...) syscall(SYS_shutdown, __VA_ARGS__)
#define os_recvmsg(...) syscall(SYS_recvmsg, __VA_ARGS__)
#define os_sendmsg(...) syscall(SYS_sendmsg, __VA_ARGS__)
#define os_getsockopt(...) syscall(SYS_getsockopt, __VA_ARGS__)
#define os_getsockname(...) syscall(SYS_getsockname, __VA_ARGS__)
#define os_getpeername(...) syscall(SYS_getpeername, __VA_ARGS__)
#define os_getpid() syscall(SYS_getpid)
#define os_geteuid() ((uid_t)syscall(SYS_geteuid))
#define os_getegid() ((gid_t)syscall(SYS_getegid))
#define os_fstat(...) syscall(SYS_fstat, __VA_ARGS__)
#define os_fchmod(...) syscall(SYS_fchmod, __VA_ARGS__)
#define os_openat(...) syscall(SYS_openat, __VA_ARGS__)
#define os_linkat(...) syscall(SYS_linkat, __VA_ARGS__)
#define os_adjtimex(t) syscall(SYS_adjtimex, t)
#define os_sync(fd) fsync(fd)

static inline bool random_nonce(uint64_t *nonce) {
    return syscall(SYS_getrandom, nonce, sizeof(*nonce), 0) == sizeof(*nonce);
}
#else
#include <sys/random.h>

#define os_socketpair socketpair
#define os_shutdown shutdown
#define os_recvmsg recvmsg
#define os_sendmsg sendmsg
#define os_getsockopt getsockopt
#define os_getsockname getsockname
#define os_getpeername getpeername
#define os_getpid getpid
#define os_geteuid geteuid
#define os_getegid getegid
#define os_fstat fstat
#define os_fchmod fchmod
#define os_openat openat
#define os_linkat linkat
#define os_sync(fd) fcntl(fd, F_FULLFSYNC)

static inline bool random_nonce(uint64_t *nonce) {
    return !getentropy(nonce, sizeof(*nonce));
}
#endif
#endif
