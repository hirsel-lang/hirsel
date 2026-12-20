#!/usr/bin/env python3
import os
from pathlib import Path
import shlex
import subprocess

EX_DEFERRED = 75
OPTIONS = ('detect_leaks=1:detect_stack_use_after_return=0:quarantine_size_mb=16:'
           'abort_on_error=1:halt_on_error=1:allocator_may_return_null=1')
DIAGNOSTICS = ('AddressSanitizer', 'LeakSanitizer', 'UndefinedBehaviorSanitizer', 'ThreadSanitizer',
               'MemorySanitizer')


def toolchain(cc: Path | None, archive: Path) -> tuple[bool, str]:
    driver = str(cc or 'cc')
    try:
        symbols = subprocess.run(['nm', '-u', archive], capture_output=True, text=True, check=True)
        if '__asan_' not in symbols.stdout:
            raise ValueError(f'{archive} has no AddressSanitizer instrumentation')
        probe = subprocess.run([driver, '-fsanitize=address', '-x', 'c', '-', '-o', os.devnull],
                               input='int main(void) { return 0; }', capture_output=True, text=True)
    except OSError as error:
        return False, str(error)
    if probe.returncode:
        return False, f'{driver} cannot link AddressSanitizer: {probe.stderr[-1000:]}'
    return True, f'{driver} -fsanitize=address'


PLANT_ENV = 'HIRSEL_ASAN_PLANT'
PLANT_SOURCE = f"""#include <stdlib.h>
__attribute__((constructor)) static void hirsel_asan_plant(void) {{
  if (!getenv("{PLANT_ENV}")) return;
  volatile char *block = malloc(16);
  free((void *)block);
  free((void *)block);
}}
"""


def plant_object(cc: Path | None, directory: Path) -> Path:
    directory.mkdir(parents=True, exist_ok=True)
    source = directory / 'asan-plant.c'
    source.write_text(PLANT_SOURCE)
    obj = directory / 'asan-plant.o'
    subprocess.run([str(cc or 'cc'), '-c', '-fPIC', '-O0', str(source), '-o', str(obj)], check=True)
    return obj


def linker_wrapper(cc: Path | None, directory: Path, plant: Path | None = None) -> Path:
    directory.mkdir(parents=True, exist_ok=True)
    wrapper = directory / 'asan-cc'
    extra = f' {shlex.quote(str(plant))}' if plant else ''
    wrapper.write_text(f'#!/bin/sh\nexec {shlex.quote(str(cc or "cc"))} -fsanitize=address "$@"{extra}\n')
    wrapper.chmod(0o755)
    return wrapper


def environment() -> dict:
    return {'ASAN_OPTIONS': OPTIONS}


def instrumented(binary: Path) -> bool:
    probe = subprocess.run([str(binary), '0'], capture_output=True, env=os.environ | {'ASAN_OPTIONS': 'help=1'},
                           timeout=120)
    return b'AddressSanitizer' in probe.stderr


def diagnostic(stderr: str) -> str | None:
    for name in DIAGNOSTICS:
        at = stderr.find(name)
        if at >= 0:
            start = stderr.rfind('\n', 0, at) + 1
            return stderr[start:start + 1200]
    return None
