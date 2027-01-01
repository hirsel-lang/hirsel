# Inspect an interrupted comparison

Open `report.json` in the viewer only after the comparison succeeds. A normal failure leaves `failure.json` with the first reason and exits nonzero. If the runner itself stops, there may be no failure record. In either case, keep the output directory and choose a new one for the next measurement.

With `--against`, look in `OUTPUT.incomplete/` until the requested `OUTPUT/` directory appears. Check `failure.json` at the top and the progress records below in both `A/` and `B/`. Even if an interruption leaves reports or a summary in the staging directory, the comparison is incomplete. Use only the two matching reports in the final directory.

For example, after a failed comparison with output directory `slope-report`, inspect the last attempt and its validated steps.

```bash
cd slope-report
cat progress/run.json
cat progress/active.json
ls progress/slope-512-release-hirsel-1
cat slope-512-release-hirsel-1/edit.log
```

- `progress/run.json` identifies the machine, CPU, kit digest and path, tool versions, settings and requested workload. Early setup errors may precede this file.
- `progress/active.json` identifies the trial, working directory, step, source digest and current operation. `command` has the program, arguments, input digest, stream and timeout. An absent exit code and signal mean termination was unobserved. When validation proceeds, `measured` keeps the build result alongside any subsequent digest command or probe. Exit zero alone does not establish a validated step.
- `progress/TRIAL/trial.json` holds inputs, edits and expected answers. Each `progress/TRIAL/STEP.json` is one validated sample. `checked.json` appears once the trial has also passed its final input checks. A later cross-trial or tool identity check can still fail.
- `TRIAL/STEP.metrics.json` retains available raw Hirsel metrics, including malformed output. `TRIAL/STEP.log` keeps the selected build stream. A failed child retains up to 64 KiB of that stream. Failed probes and helper commands use `progress/failed.log`. Compare the file size with `captured_bytes` to spot truncation. An abrupt stop may leave the current log or metrics missing.

Each progress record is replaced by rename outside the measured interval. Ignore staging files ending in `.next`. A successful comparison publishes the full report last and discards redundant progress. These files support diagnosis after process interruption, without a power-loss guarantee or automatic resume.
