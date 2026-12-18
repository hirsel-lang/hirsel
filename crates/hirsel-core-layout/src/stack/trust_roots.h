#ifndef HIRSEL_TRUST_ROOTS_H
#define HIRSEL_TRUST_ROOTS_H

#if defined(__linux__) && (defined(__x86_64__) || defined(__aarch64__))
#elif defined(__APPLE__) && defined(__aarch64__) && __is_target_os(macos)
#else
#error unsupported trust roots target
#endif

#include <stddef.h>
#include <stdint.h>

// Called once per unique trust file with borrowed bytes valid only during the call.
typedef void (*hs_trust_pem_fn)(void *ctx, const uint8_t *data, size_t len);

#pragma GCC visibility push(hidden)
// Reads PEM trust files from SSL_CERT_FILE / SSL_CERT_DIR when either names a
// path, otherwise from the fixed per-target OS trust bundle paths. Returns 0 on
// completion or a positive errno on allocation failure.
int hs_trust_read_system_pem(hs_trust_pem_fn on_file, void *ctx);

// Same as hs_trust_read_system_pem with explicit overrides and default lists.
int hs_trust_read_pem_paths(
    const char *env_file,
    const char *env_dir,
    const char *const *default_files,
    size_t default_file_count,
    const char *const *default_dirs,
    size_t default_dir_count,
    hs_trust_pem_fn on_file,
    void *ctx);
#pragma GCC visibility pop
#endif
