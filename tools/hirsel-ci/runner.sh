#!/usr/bin/env bash
set -euo pipefail
if [[ $(uname -s)-$(uname -m) == Linux-x86_64 ]]; then
    # shellcheck source=tools/hirsel-ci/toolchain.sh
    source tools/hirsel-ci/toolchain.sh
    tools/hirsel-ci/build.sh linux-x86_64
    HIRSEL_CI_DIR="$GITHUB_WORKSPACE/target/hirsel-ci/linux-x86_64"
fi
test -x "${HIRSEL_CI_DIR:?provide the native runner directory}/native-ci"
test -f "$HIRSEL_CI_DIR/exec.hcfg"
echo "HIRSEL_CI_DIR=$HIRSEL_CI_DIR" >> "$GITHUB_ENV"
cat > "$RUNNER_TEMP/hirsel-ci" <<'RUN'
#!/usr/bin/env bash
set -eu
d="$HIRSEL_CI_DIR"
exec "$d/native-ci" "--hirsel-exec=$d/exec.hcfg git,hirsel,rt-build" "$@"
RUN
chmod +x "$RUNNER_TEMP/hirsel-ci"
echo "$RUNNER_TEMP" >> "$GITHUB_PATH"
echo "HIRSEL=${HIRSEL:?set HIRSEL to the host CLI}" >> "$GITHUB_ENV"
