#if defined(__APPLE__) && defined(__aarch64__)
#include <TargetConditionals.h>
#if TARGET_OS_OSX
#include <spawn.h>
#include <stddef.h>

#pragma GCC visibility push(hidden)
// The checked launcher pins the image, arguments, environment and all action
// sources through spawn. The fresh action list already names the stdio slots.
struct hs_resolver_spawn_plan {
    const char *program;
    char *const *argv, *const *envp;
    posix_spawn_file_actions_t *actions;
    sigset_t defaults, running;
    int child;
};

_Static_assert(sizeof(struct hs_resolver_spawn_plan) == 48 &&
               offsetof(struct hs_resolver_spawn_plan, child) == 40, "resolver spawn layout");

int hs_resolver_spawn(const struct hs_resolver_spawn_plan *plan, pid_t *pid) {
    posix_spawnattr_t attr;
    int e = posix_spawnattr_init(&attr);
    if (e) return e;
    e = posix_spawnattr_setflags(&attr, POSIX_SPAWN_CLOEXEC_DEFAULT |
                                       POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK);
    if (!e) e = posix_spawnattr_setsigdefault(&attr, &plan->defaults);
    if (!e) e = posix_spawnattr_setsigmask(&attr, &plan->running);
    if (!e) e = posix_spawn_file_actions_adddup2(plan->actions, plan->child, 4);
    if (!e) e = posix_spawn(pid, plan->program, plan->actions, &attr, plan->argv, plan->envp);
    posix_spawnattr_destroy(&attr);
    return e;
}
#pragma GCC visibility pop
#endif
#endif
