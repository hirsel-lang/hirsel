"""Load the pinned Wycheproof P-256 cases."""

from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

from signature_vectors import read_groups, table, validity


def wycheproof(name):
    return [
        (test['tcId'], bytes.fromhex(group['publicKey']['uncompressed']),
         bytes.fromhex(test['msg']), bytes.fromhex(test['sig']), validity(test))
        for group in read_groups(HERE / name)
        for test in group['tests']
    ]


def main():
    table('wycheproof_fixed', wycheproof('ecdsa_secp256r1_sha256_p1363_test.json'))
    table('wycheproof_der', wycheproof('ecdsa_secp256r1_sha256_test.json'))


if __name__ == '__main__':
    main()
