# Typed-body audit

This checkout tool runs the compiler's ordinary typed lowering once for every
concrete function body in a checked member. It includes instantiated generic
functions, anonymous closures, and record finalizers. A refusal keeps its
underlying lowering cause and includes the qualified identity, body number, and
source location. Output order follows checked body order and ends with checked
and refused counts. The process exits `0` when every body lowers, `1` when one
or more bodies are refused, and `65` when the member cannot be checked.

Build it directly from the checkout. No compiler kit staging is required.

```sh
hirsel build compiler/hirsel-typed-bodies --frozen --package-store core/vendor \
  --grant Stdout --grant Stderr --dir core/programs --dir core/vendor --dir . \
  --compile-timeout 900s -o audit
./audit fleet hirsel.ai/fleet@1/fleet_link/main
```

The first argument is the checked member name. The optional second argument is
an entry path selected before checking. The audit uses the production
`plan_program` and `plan_results` decisions and shares the normal lowering
input path, so normal builds do not perform an extra audit sweep.
