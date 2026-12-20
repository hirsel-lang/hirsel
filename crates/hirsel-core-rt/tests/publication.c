#define _POSIX_C_SOURCE 200809L
#include "hirsel_core_rt_publication.h"
#include <assert.h>
#include <stdlib.h>
#include <unistd.h>

enum { INPUT = 6, TASKS = 9, COMPILER = 15 };
struct HirselCorePublicationResult { uint8_t byte; };

static unsigned calls;
static uint8_t verify(HirselCoreContext *context, const HirselCorePublicationRequest *request,
                      HirselCorePublicationResult *result) {
    assert(context && request->kind == 3 && request->digest[31] == 42);
    assert(request->recipe_bytes == 11 && request->closure_objects == 12 &&
           request->object_bytes == 13 && request->decoded_bytes == 14 &&
           request->members == 15 && request->edges == 16 && request->nesting == 17);
    ++calls;
    assert(read(STDIN_FILENO, &result->byte, 1) == 1);
    return 0;
}

const HirselCorePublicationCompiler __hirsel_publication_grant_v1 = {
    .grant = {&hirsel_core_os_compiler_table, {1}, {2}},
    .compiler_id = {3}, .checker_id = {4}, .verify = verify,
};
static const HirselCoreCompilerOperations copy = {&hirsel_core_os_compiler_table, {1}, {2}};
static const uint8_t compiler_id[32] = {3}, checker_id[32] = {4};
static bool installed;

static void denied(HirselCoreContext *ctx, HirselCorePublicationRequest req,
                   const uint8_t *compiler, const uint8_t *checker) {
    HirselCorePublicationResult result = {99};
    HirselCorePublicationCall call = hirsel_core_admit_publication(ctx, compiler, checker, &req, &result, 0);
    assert(call.denied && !call.status && !calls && result.byte == 99);
}

static uint8_t cancelled(HirselCoreContext *ctx, void *out, void *input) {
    (void)out;
    HirselCorePublicationResult result = {99};
    HirselCorePublicationCall call = hirsel_core_admit_publication(ctx, compiler_id, checker_id, input, &result, 0);
    assert(!call.denied && call.status == 1 && !calls && result.byte == 99);
    return call.status;
}

static uint8_t enter(HirselCoreContext *ctx, const HirselCoreProcessConfig *run,
                     HirselCoreMainResult *main_result) {
    *main_result = (HirselCoreMainResult){0};
    uint64_t compiler = hirsel_core_entry_grant(run, COMPILER, 0);
    uint64_t input = hirsel_core_entry_grant(run, INPUT, 0);
    uint64_t tasks = hirsel_core_entry_grant(run, TASKS, 0);
    assert(compiler && input && tasks && hirsel_core_capability_handle(ctx, compiler));
    HirselCorePublicationRequest req = {compiler, input, 3, {[31] = 42}, 11, 12, 13, 14, 15, 16, 17};
    if (!installed) {
        denied(ctx, req, compiler_id, checker_id);
        return 0;
    }
    denied(ctx, req, (uint8_t[32]){3, [31] = 1}, checker_id);
    denied(ctx, req, compiler_id, (uint8_t[32]){4, [31] = 1});
    req.compiler = tasks;
    denied(ctx, req, compiler_id, checker_id);
    req.compiler = 0;
    denied(ctx, req, compiler_id, checker_id);
    req.compiler = compiler;
    req.input = compiler;
    denied(ctx, req, compiler_id, checker_id);
    req.input = input;
    HirselCoreTaskLayout layout = {
        .input = {sizeof(req), _Alignof(HirselCorePublicationRequest), sizeof(req), NULL},
        .result = {1, 1, 1, NULL},
    };
    HirselCoreSpawn child = hirsel_core_spawn(ctx, tasks, 65536, &req, cancelled, layout, 0);
    assert(child.task && !child.status);
    hirsel_core_cancel(ctx, child.task);
    uint8_t output = 0;
    HirselCoreJoin joined = hirsel_core_join(ctx, child.task, &output, 0);
    assert(!joined.status && joined.kind == 2 && !calls);
    hirsel_core_causes_drop(joined.causes);
    HirselCorePublicationResult result = {99};
    HirselCorePublicationCall call = hirsel_core_admit_publication(ctx, compiler_id, checker_id, &req, &result, 0);
    assert(!call.denied && !call.status && calls == 1 && result.byte == 73);
    return 0;
}

#define VIEW(s) {(const uint8_t *)(s), sizeof(s) - 1}
int main(void) {
    int pipefd[2];
    assert(pipe(pipefd) == 0 && write(pipefd[1], "I", 1) == 1);
    close(pipefd[1]);
    assert(dup2(pipefd[0], STDIN_FILENO) == STDIN_FILENO);
    close(pipefd[0]);
    assert(setenv("HIRSEL_LAUNCH_COMPILER", "/unused", 1) == 0);
    const HirselCoreEntryRequirement requirements[] = {{COMPILER, 0}, {INPUT, 0}, {TASKS, 0}};
    const HirselCoreView names[] = {VIEW("compiler"), VIEW("input"), VIEW("tasks")};
    HirselCoreOsConfig config = {
        .root_limit = 1 << 20, .parameters = requirements, .parameters_len = 3,
        .grant_mask = (1 << COMPILER) | (1 << INPUT) | (1 << TASKS),
        .stdout_fd = 1, .stderr_fd = 2, .target = VIEW("x86_64-unknown-linux-gnu"),
        .compiler_ops = &hirsel_core_os_compiler_ops,
    };
    assert(!hirsel_core_os_run_with_sources(&config, names, NULL, enter));
    config.compiler_ops = &copy;
    assert(!hirsel_core_os_run_with_sources(&config, names, NULL, enter));
    config.compiler_ops = &__hirsel_publication_grant_v1.grant;
    installed = true;
    assert(!hirsel_core_os_run_with_sources(&config, names, NULL, enter));
    assert(calls == 1);
}
