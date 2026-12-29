/* Lightweight LD_PRELOAD allocator counter (used ONLY in dedicated alloc-probe runs,
 * NEVER during timed perf runs). Reports total malloc/calloc/realloc calls, total bytes
 * allocated, and peak live heap bytes via malloc_usable_size().
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <malloc.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static void *(*real_malloc)(size_t) = NULL;
static void *(*real_calloc)(size_t, size_t) = NULL;
static void *(*real_realloc)(void *, size_t) = NULL;
static void (*real_free)(void *) = NULL;
static int (*real_posix_memalign)(void **, size_t, size_t) = NULL;
static void *(*real_aligned_alloc)(size_t, size_t) = NULL;
static void *(*real_memalign)(size_t, size_t) = NULL;

static _Atomic int64_t g_allocs = 0;
static _Atomic int64_t g_frees = 0;
static _Atomic int64_t g_total_bytes = 0;
static _Atomic int64_t g_live_bytes = 0;
static _Atomic int64_t g_peak_live = 0;

static __thread int in_hook = 0;
static char bootstrap_buf[65536];
static _Atomic size_t bootstrap_off = 0;

static void init_syms(void) {
  if (!real_malloc) {
    real_malloc = dlsym(RTLD_NEXT, "malloc");
    real_calloc = dlsym(RTLD_NEXT, "calloc");
    real_realloc = dlsym(RTLD_NEXT, "realloc");
    real_free = dlsym(RTLD_NEXT, "free");
    real_posix_memalign = dlsym(RTLD_NEXT, "posix_memalign");
    real_aligned_alloc = dlsym(RTLD_NEXT, "aligned_alloc");
    real_memalign = dlsym(RTLD_NEXT, "memalign");
  }
}

static void record_alloc(size_t sz) {
  atomic_fetch_add_explicit(&g_allocs, 1, memory_order_relaxed);
  atomic_fetch_add_explicit(&g_total_bytes, (int64_t)sz, memory_order_relaxed);
  int64_t live = atomic_fetch_add_explicit(&g_live_bytes, (int64_t)sz, memory_order_relaxed) + (int64_t)sz;
  int64_t pk = atomic_load_explicit(&g_peak_live, memory_order_relaxed);
  while (live > pk && !atomic_compare_exchange_weak_explicit(&g_peak_live, &pk, live, memory_order_relaxed, memory_order_relaxed)) {}
}

static void record_free(size_t sz) {
  atomic_fetch_add_explicit(&g_frees, 1, memory_order_relaxed);
  atomic_fetch_sub_explicit(&g_live_bytes, (int64_t)sz, memory_order_relaxed);
}

void *malloc(size_t size) {
  if (!real_malloc) {
    if (in_hook) {
      size_t off = atomic_fetch_add(&bootstrap_off, (size + 15) & ~15u);
      return bootstrap_buf + off;
    }
    in_hook = 1; init_syms(); in_hook = 0;
  }
  void *p = real_malloc(size);
  if (p && !in_hook) {
    in_hook = 1;
    record_alloc(malloc_usable_size(p));
    in_hook = 0;
  }
  return p;
}

void *calloc(size_t nmemb, size_t size) {
  if (!real_calloc) {
    if (in_hook) {
      size_t tot = nmemb * size;
      size_t off = atomic_fetch_add(&bootstrap_off, (tot + 15) & ~15u);
      return bootstrap_buf + off;
    }
    in_hook = 1; init_syms(); in_hook = 0;
  }
  void *p = real_calloc(nmemb, size);
  if (p && !in_hook) {
    in_hook = 1;
    record_alloc(malloc_usable_size(p));
    in_hook = 0;
  }
  return p;
}

void *realloc(void *ptr, size_t size) {
  if (!real_realloc) { in_hook = 1; init_syms(); in_hook = 0; }
  size_t old_sz = (ptr && !in_hook) ? malloc_usable_size(ptr) : 0;
  void *p = real_realloc(ptr, size);
  if (p && !in_hook) {
    in_hook = 1;
    if (ptr) record_free(old_sz);
    record_alloc(malloc_usable_size(p));
    in_hook = 0;
  }
  return p;
}

int posix_memalign(void **memptr, size_t alignment, size_t size) {
  if (!real_posix_memalign) { in_hook = 1; init_syms(); in_hook = 0; }
  int rc = real_posix_memalign(memptr, alignment, size);
  if (rc == 0 && *memptr && !in_hook) {
    in_hook = 1;
    record_alloc(malloc_usable_size(*memptr));
    in_hook = 0;
  }
  return rc;
}

void *aligned_alloc(size_t alignment, size_t size) {
  if (!real_aligned_alloc) { in_hook = 1; init_syms(); in_hook = 0; }
  void *p = real_aligned_alloc(alignment, size);
  if (p && !in_hook) {
    in_hook = 1;
    record_alloc(malloc_usable_size(p));
    in_hook = 0;
  }
  return p;
}

void *memalign(size_t alignment, size_t size) {
  if (!real_memalign) { in_hook = 1; init_syms(); in_hook = 0; }
  void *p = real_memalign(alignment, size);
  if (p && !in_hook) {
    in_hook = 1;
    record_alloc(malloc_usable_size(p));
    in_hook = 0;
  }
  return p;
}

void free(void *ptr) {
  if (!ptr) return;
  if ((char *)ptr >= bootstrap_buf && (char *)ptr < bootstrap_buf + sizeof(bootstrap_buf)) return;
  if (!real_free) { in_hook = 1; init_syms(); in_hook = 0; }
  if (!in_hook) {
    in_hook = 1;
    record_free(malloc_usable_size(ptr));
    in_hook = 0;
  }
  real_free(ptr);
}

__attribute__((destructor))
static void report_allocs(void) {
  fprintf(stderr, "ALLOC_PROBE allocs=%ld frees=%ld total_bytes=%ld peak_live_bytes=%ld\n",
          (long)atomic_load(&g_allocs),
          (long)atomic_load(&g_frees),
          (long)atomic_load(&g_total_bytes),
          (long)atomic_load(&g_peak_live));
}
