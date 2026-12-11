"""Check the linked libc counter from C, Rust and cgo, including a native archive."""

import os
from pathlib import Path
import subprocess
import tempfile

from allocations import COUNT_ENV, go_link_flags, link_flags, read_count

C = r"""
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdlib.h>
#include <unistd.h>

uint64_t total(void) {
    int fd = open(getenv("HIRSEL_BENCH_C_ALLOC"), O_RDONLY);
    uint64_t count;
    assert(fd >= 0);
    assert(read(fd, &count, sizeof count) == sizeof count);
    assert(close(fd) == 0);
    return count;
}

void check_allocations(void) {
    uint64_t before = total();
    size_t volatile huge = SIZE_MAX - 63;
    void *p = malloc(16);
    assert(p && total() == before + 1);
    void *q = calloc(4, 8);
    assert(q && total() == before + 2);
    p = realloc(p, 32);
    assert(p && total() == before + 3);
    void *a = aligned_alloc(64, 64);
    assert(a && total() == before + 4);
    void *b = NULL;
    assert(posix_memalign(&b, 64, 64) == 0 && b && total() == before + 5);
    assert(malloc(huge) == NULL && total() == before + 5);
    assert(calloc(huge, 2) == NULL && total() == before + 5);
    assert(realloc(p, huge) == NULL && total() == before + 5);
    assert(aligned_alloc(64, huge) == NULL && total() == before + 5);
    assert(posix_memalign(&b, 3, 64) == EINVAL && total() == before + 5);
    assert(posix_memalign(&b, 64, huge) == ENOMEM && total() == before + 5);
    free(b);
    free(a);
    free(q);
    free(p);
}
"""

RUST = """
use std::alloc::{Layout, alloc, dealloc};
unsafe extern "C" {
    fn total() -> u64;
    fn check_allocations();
}
fn main() {
    unsafe {
        check_allocations();
        let before = total();
        let layout = Layout::from_size_align(32, 8).unwrap();
        let bytes = std::hint::black_box(alloc(layout));
        assert!(!bytes.is_null());
        assert_eq!(total(), before + 1);
        dealloc(bytes, layout);
    }
}
"""

GO = """
package main
// void check_allocations(void);
import "C"
func main() { C.check_allocations() }
"""


def check(directory):
    def run(*command, **kwargs):
        subprocess.run(command, cwd=directory, check=True, **kwargs)

    (directory / "fixture.c").write_text(C)
    (directory / "main.c").write_text("void check_allocations(void);\nint main(void) { check_allocations(); }\n")
    (directory / "main.rs").write_text(RUST)
    (directory / "main.go").write_text(GO)
    flags = link_flags(directory)
    run("cc", "-O2", "-fno-builtin", "-c", "fixture.c")
    run("ar", "rcs", "fixture.a", "fixture.o")
    flags.append(str(directory / "fixture.a"))
    run("cc", "-o", "c-check", "main.c", *flags)
    run("rustc", "--edition=2024", "-O", "-o", "rust-check", "main.rs",
        *(f"-Clink-arg={arg}" for arg in flags))
    run("go", "build", "-o", "go-check", *go_link_flags(flags), "main.go")
    try:
        read_count(directory / "missing.count")
    except RuntimeError as error:
        if not isinstance(error.__cause__, FileNotFoundError):
            raise
    else:
        raise RuntimeError("missing allocation count was accepted")
    for language in ("c", "rust", "go"):
        count = directory / f"{language}.count"
        run(directory / f"{language}-check", env=os.environ | {COUNT_ENV: str(count)})
        if read_count(count) < 5:
            raise RuntimeError(f"{language} allocation count was never published")
        print(f"{language}: five successful libc calls, failed calls excluded")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="allocations-") as directory:
        check(Path(directory))
