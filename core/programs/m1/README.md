# M1 native milestone

The retired M1 corpus runner and its 61 golden output sets are no longer part of
CI. The package sources remain as workload documentation and are checked by the
package laws listed below.

The runner supplies every source in the entry package and its package dependency
closure. Each manifest entry records the entry declaration's capability parameters
under `parameters`. The runner uses them to supply grants, with `Dir` bound to
the case's working directory and `Args` supplied by the launcher.
The driver builds the entry
once, then runs every applicable case from its workload's
The former corpus cases used `core/corpus/m1/<workload>/cases.json` and a fresh
working directory for each input. Those expected output files were orphaned from
CI and have been retired.

The runner compares stdout and stderr as bytes and the exit status as a number.
`EXPECTED/<case>.files/`, when present, lists exact changed output paths and
bytes. Without that directory, no files may change. Input deletion or mutation
also fails. Cleanup-event order is part of the exact stdout oracle. Every
applicable case runs even after a case fails; the table retains the first failure.
A checker refusal/gap, unsupported emission, link error or missing native product
produces a failing row. Empty entry/case selections fail. JSON reports retain
all checker diagnostics and the table is written beside them as Markdown.

Build/run acceptance belongs to the driver and covers every definition of the
supplied sources, reached or not, as package `check` and image production do.
Each engine also has a standing `core + std fully checked; canonical image
accepted` row. That row stays red until the canonical image can be produced.

The report includes a census for each stopped program row. Each reached body or
declaration contributes its first stop. Completed bodies follow emitted calls and
function references; incomplete bodies follow their resolved source names, so a
gap at main does not conceal its callees. Counts rank current stops and do not
estimate later work. JSON includes the first-stop definition, rule and byte span.

## Coverage after golden retirement

The M1 workload scenarios remain covered by package laws. Resource acquire/release
ordering and cleanup are exercised by `core/core/tests` resource and region laws,
capacity limits and refusal cleanup by `core/core/tests` capacity laws, and error
handling by the corresponding `core/core/tests` and `core/std/tests` I/O, JSON,
filesystem, pipeline, and cancellation laws. The M1 sources and `DERIVATION.md`
files retain the workload-specific algorithms and hand checks without carrying
unexecuted output snapshots.
