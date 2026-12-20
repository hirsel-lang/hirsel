#!/usr/bin/env bash
set -euo pipefail
export HIRSEL=${HIRSEL:-/opt/hirsel/bin/hirsel}
export RT_BUILD=${RT_BUILD:-/opt/hirsel/bin/rt-build}
export BOOTSTRAP=${BOOTSTRAP:-/opt/hirsel/bootstrap/hirsel}
export LIBRARIES=${LIBRARIES:-/opt/hirsel/bootstrap/libraries}
if [[ $(uname -s)-$(uname -m) == Linux-x86_64 ]]; then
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
echo "HIRSEL=$HIRSEL" >> "$GITHUB_ENV"
