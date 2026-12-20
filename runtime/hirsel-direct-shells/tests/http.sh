#!/usr/bin/env bash
# Keep the Direct HTTP/1 CI selectors and native harness.
set -euo pipefail
export LC_ALL=C
d=$(realpath "${1:?build directory}")
config=$(realpath "${HIRSEL_CONFIG_PROJECTIONS:?point at the existing configuration projections}")
cmp sim-kit/toolchain/tasks-shell "$d/sim.shell"
report=$d/http.json
env HIRSEL_CONFIG_PROJECTIONS="$config" python3 -B core/tools/std_native.py \
        --compiler "$PWD/sim-kit/hirsel" --backend direct \
        --filter http_request_body_schedules:http_finite_body_schedules \
        --filter http_connection_request:http_buffered_binary_post \
        --filter http_connection_request:http_route_body_limits --filter http_relay --report "$report"
python3 -B - "$report" <<'PY'
import json, sys
with open(sys.argv[1]) as source:
    rows = json.load(source)
assert len(rows) == len({row['test'] for row in rows}) == 22
assert all(row['engine'] == 'direct' and row['ran'] and row['passed']
           and row['source'] == 'executed' for row in rows)
assert {'http_relay:http_relay_tcp_fin', 'http_relay:http_relay_duplex_tcp'} <= {row['test'] for row in rows}
PY
