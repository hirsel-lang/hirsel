# hirsel-core-layout

Core IR and runtime layout rules for native values, compact storage, cleanup,
and logical storage charges (`charge-v1`). The crate also defines the ABI
records and readers shared by admission, launchers, and the runtime.

`compute` and `compute_budgeted` resolve inline dependencies before their
holders and return recipes in declaration order. The budgeted entry point
charges the table and each recipe and propagates the first refusal.
