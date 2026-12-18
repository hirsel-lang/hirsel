# Private generator samples

The x86-64 Linux launcher and generator must both opt in. Normal builds do
not include these files. The controller owns the server, places the threads
and runs one generator per trial. This directory has no timing driver.

From a prepared checkout, set `compiler` and `runtime` to the release outputs
of `//:hirsel-cli-bin-hirsel` and `//:hirsel-core-rt-archives[x86_64]`. Use a
fresh output directory for each generator. Run the following in the admitted
consumer environment. Set `main` to a standalone generator source or one of
the two probes here.

```sh
llvm=$PWD/tools/buck2/toolchains/llvm-files
export LD_LIBRARY_PATH=$llvm/lib
python3 -B bench/sampling/build.py --private-samples --main "$main" \
    --compiler "$compiler" --runtime "$runtime" --out "$out"
"$compiler" build "$out/generator" --entry hirsel.ai/sampling@1/main/main \
    --grant Foreign=hirsel.ai/sampling@1/samples/Session \
    --libraries "$PWD/core" --source-core --source-std --release --backend llvm \
    --runtime "$out/runtime.a" --cc "$llvm/bin/clang" --set build.workers=1 \
    --set build.root_limit=67108864 -o "$out/probe"
```

The example grants cover the probes. Keep the actual generator's additional
grants and settings. The staging command compiles the checked foreign header,
pins the archive digest in the private package and adds a hidden tick-rate
reader to a copy of the runtime. It leaves the host import lists unchanged.

Import `launch` from this directory in the supervisor. For a live floor trial
call `launch.floor(argv, server=server, port=port, arm=arm)` inside the existing
echo process scope. Pass the child object returned by that scope. The launcher
uses the owner's existing listener and meter checks and pins the generator to
CPU 17. It creates the channels itself. For Wire use `launch.wire(argv, mode="run")`
or `launch.wire(argv, mode="echo")`. Both calls wait for exit, inherit the
controller's streams and raise on failure. Remote floor or unmeasured Wire
modes use their own ordinary build and launch.

The entry takes `s: Foreign[samples.Session]`. Preallocate a mutable
`List[u64]` with the indicated **length**. A return of `1u8` publishes the
sample. A zero leaves the list untouched and invalidates the trial. Use a
single caller. No call takes an identity, descriptor or channel number.

| Call | Length | Values |
|---|---:|---|
| `native.child_cpu(s, mut row)` | 1 | Whole echo process CPU nanoseconds |
| `native.cycles(s, mut row)` | 1 | Raw owner cycles |
| `native.instructions(s, mut row)` | 1 | Raw owner instructions |
| `native.self_ticks(s, mut row)` | 2 | Self user + system ticks, then positive ticks per second |

For floor take child CPU A and B before their respective idle wall stamps.
After warmup take cycles, instructions, then child CPU C. After the last
timestamped and checked echo take child CPU D, cycles, then instructions
before shutdown. Each endpoint consumes one launcher ticket and a fresh
read of the bound task's status. The supervisor must keep the child unreaped.

For Wire run take each CPU sample before its wall stamp. Echo takes wall A
then CPU A and wall B then CPU B. Both self descriptors open in the generator
at launch. Each read obtains current process ticks and calls
`sysconf(_SC_CLK_TCK)`. Divide each sample independently before subtraction.

Build `wire_probe.hirsel` and `floor_probe.hirsel` as above, then run
`tools/nightly-sampling.sh --private-samples "$wire/probe" "$floor/probe"` on a host
with the floor CPU and hardware counter permissions. The probes do not
report or qualify timings.
