"""Original single-stream Linux comparison sources, supplied offline."""
import hashlib

REVISION = '1163d25ed7fd1151459fc48aa21dac0392a6eb7f'
PINS = {
    'bench/units/floor/main.rs': '058947fab381b8df9df6206477009802cf15d7cf3e7080684f56f569cc066dd3',
    'bench/units/floor/uring.rs': '39f01efa90206eaa8736260c8c3c69d4d31af8460353e4eb8e73d562032c1e60',
}


def control(root):
    sources = {}
    for name, digest in PINS.items():
        path = root / name
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f'{name}: expected SHA-256 {digest} at {REVISION}')
        sources[path.name] = data
    return sources
