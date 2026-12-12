#[test]
fn cores_conservation_on_both_native_engines() {
    use hirsel_core_ids::launch::GrantKind;
    let source = include_str!("../../../../core/front/fixtures/recording/cores.hirsel");
    let (program, names) = SourceProgram::lower(source, None);
    let symbol = program
        .identity(program.functions[names["check_cores"].index()].instance)
        .symbol();
    let caller = format!(
        r#"
#include "hirsel_core_rt.h"
#include "hirsel_core_rt_host.h"
{sites}
extern uint8_t {symbol}(HirselCoreContext *, uint64_t, uint64_t, uint64_t);
static uint8_t entry(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {{
    (void)out;
    return {symbol}(ctx, cfg->grants[0], cfg->grants[1], 0);
}}
int main(void) {{
    const HirselCoreEntryRequirement requirements[] = {{{{ {tasks}, 0 }}, {{ {cores}, 0 }}}};
    const HirselCoreView names[] = {{{{(const uint8_t *)"tasks", 5}}, {{(const uint8_t *)"c", 1}}}};
    const HirselCoreOsConfig cfg = {{
        .root_limit = 1048576, .grant_mask = {mask}, .workers = 2,
        .stdout_fd = 1, .stderr_fd = 2, .parameters = requirements, .parameters_len = 2,
        .cores = 2,
    }};
    return hirsel_core_os_run_with_units(&cfg, names, 0, entry, true);
}}
"#,
        sites = program.site_bindings(),
        tasks = GrantKind::Tasks as u8,
        cores = GrantKind::Cores as u8,
        mask = GrantKind::Tasks.bit() | GrantKind::Cores.bit(),
    );
    for backend in [Backend::Cranelift, Backend::Llvm] {
        let engine = Engine {
            program: &program,
            backend,
        };
        let scratch = NativeArtifacts::new();
        fs::write(
            scratch.path().join("input.o"),
            engine.object(false, false, false),
        )
        .unwrap();
        let executable = link_program(&scratch, &caller);
        let output = Command::new(executable)
            .env("HIRSEL_UNIT_OBSERVE", "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{backend:?}: {stderr}");
        assert!(
            stderr.lines().any(|line| {
                line.strip_prefix("unit-observe worker=hirsel-d0 entries=")
                    .and_then(|tail| tail.split_whitespace().next())
                    .and_then(|entries| entries.parse::<usize>().ok())
                    .is_some_and(|entries| entries >= 5)
            }),
            "{backend:?}: no dedicated worker ran the admitted helpers\n{stderr}"
        );
    }
}
