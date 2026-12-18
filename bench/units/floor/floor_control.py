"""Original single-stream Linux comparison sources, supplied offline."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[3]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from bench.http import controls

REVISION = controls.REVISION
PINS = controls.pins('floor')


def control(root):
    return {Path(name).name: data for name, data in controls.verified(root, 'floor').items()}
