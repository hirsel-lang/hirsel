"""Wake the staged holder through its private loopback listener inside hub-a."""
import http.client
import json
import time


def fetch(path):
    conn = http.client.HTTPConnection('127.0.0.1', 8081, timeout=10)
    try:
        conn.request('GET', path, headers={'Connection': 'close'})
        with conn.getresponse() as reply:
            if reply.status != 200:
                raise RuntimeError(f'{path} returned {reply.status}')
            return json.load(reply)
    finally:
        conn.close()


def wake():
    deadline = time.monotonic() + 30
    while True:
        try:
            status = fetch('/hirsel/status')
            break
        except ConnectionRefusedError:
            if time.monotonic() >= deadline:
                raise
            time.sleep(.05)
    if status['phase'] != 'ready':
        raise RuntimeError('holder is not ready')
    entries = fetch('/hirsel/manifest.json')['entries']
    if (len(entries) != 1 or entries[0]['kind'] != 'transact' or entries[0]['recovery'] != 'recovered'
            or not bytes(entries[0]['identity']).startswith(b'\x03local%2Fholder@1/main/apply_work(')):
        raise RuntimeError('unexpected holder transaction')
    return status['release']


if __name__ == '__main__':
    print(wake())
