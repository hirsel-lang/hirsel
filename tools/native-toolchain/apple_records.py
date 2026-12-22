"""Read the Apple target records (EMB-2)."""

import json
import re


SOURCE = "tools/native-toolchain/apple-targets.json"
VARIANTS = ("macos", "ios", "ios-simulator")


class AppleRecords:
    def __init__(self, source):
        document = json.loads(source)
        self.rows = document["targets"]
        if self.rows.keys() != set(VARIANTS):
            raise SystemExit(f"{SOURCE}: expected targets {', '.join(VARIANTS)}")
        for name, row in self.rows.items():
            family, floor = row["family"], row["floor"]
            if document["cpu_by_floor"].get(family, {}).get(floor) is None:
                raise SystemExit(f"{SOURCE}: {name}: no cpu_by_floor row for ({family}, {floor})")
            version = re.fullmatch(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", floor)
            if not version:
                raise SystemExit(f"{SOURCE}: {name}: expected a major.minor floor")
            major, minor = map(int, version.groups())
            if major > 65535 or minor > 255:
                raise SystemExit(f"{SOURCE}: {name}: floor is out of Mach-O version range")
