#!/usr/bin/env python3
"""Write fixtures/crypto.json: fixed public keys, messages and signatures both arms verify.

Run once with the `cryptography` package; the output is committed so every kit carries the
same bytes. ML-DSA-65 comes from the committed Wycheproof vector of core/core/tests."""
import json
from pathlib import Path

from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, ed25519, padding, rsa

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
MSG = bytes((i * 31 + 7) & 0xFF for i in range(64))


def raw_ec(sig, size=32):
    from cryptography.hazmat.primitives.asymmetric.utils import decode_dss_signature
    r, s = decode_dss_signature(sig)
    return r.to_bytes(size, 'big') + s.to_bytes(size, 'big')


def main():
    ed = ed25519.Ed25519PrivateKey.from_private_bytes(bytes(range(32)))
    ed_pub = ed.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
    p = ec.derive_private_key(0x1F2E3D4C5B6A79880102030405060708090A0B0C0D0E0F101112131415161718, ec.SECP256R1())
    p_pub = p.public_key().public_bytes(serialization.Encoding.X962, serialization.PublicFormat.UncompressedPoint)
    r = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    numbers = r.public_key().public_numbers()
    pss = r.sign(MSG, padding.PSS(mgf=padding.MGF1(hashes.SHA256()), salt_length=32), hashes.SHA256())
    vectors = json.loads((ROOT / 'core/core/tests/vectors/mldsa65/mldsa_65_verify_test.json').read_text())
    group = vectors['testGroups'][0]
    test = next(t for t in group['tests'] if t['result'] == 'valid')
    out = {
        'msg': MSG.hex(),
        'ed25519': {'public': ed_pub.hex(), 'sig': ed.sign(MSG).hex()},
        'p256': {'public': p_pub.hex(), 'sig': raw_ec(p.sign(MSG, ec.ECDSA(hashes.SHA256()))).hex()},
        'rsa2048': {'n': numbers.n.to_bytes(256, 'big').hex(), 'e': '010001', 'sig': pss.hex()},
        'mldsa65': {'public': group['publicKey'], 'msg': test['msg'], 'sig': test['sig']},
    }
    (HERE / 'crypto.json').write_text(json.dumps(out, indent=1) + '\n')


if __name__ == '__main__':
    main()
