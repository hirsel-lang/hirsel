#!/usr/bin/env python3
"""The private Apple trust object may only import fixed CoreFoundation and Security symbols."""
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]

CF_IMPORTS = {
    '_CFArrayCreate',
    '_CFDataCreate',
    '_CFDateCreate',
    '_CFDateGetAbsoluteTime',
    '_CFErrorGetCode',
    '_CFRelease',
    '_CFStringCreateWithBytes',
    '_kCFTypeArrayCallBacks',
}

SEC_IMPORTS = {
    '_SecCertificateCopyNotValidAfterDate',
    '_SecCertificateCopyNotValidBeforeDate',
    '_SecCertificateCreateWithData',
    '_SecPolicyCreateSSL',
    '_SecTrustCreateWithCertificates',
    '_SecTrustEvaluateWithError',
    '_SecTrustSetAnchorCertificates',
    '_SecTrustSetAnchorCertificatesOnly',
    '_SecTrustSetNetworkFetchAllowed',
    '_SecTrustSetVerifyDate',
}

EXPECTED = sorted([[name, 'U'] for name in (CF_IMPORTS | SEC_IMPORTS)] + [['_hs_trust_apple_evaluate', 'T']])


def read_list(path):
    return {line.strip() for line in path.read_text().splitlines() if line.strip() and not line.startswith('#')}


for folder in ('ios', 'darwin'):
    sec = read_list(ROOT / 'tools/native-toolchain' / folder / 'Security.symbols')
    missing = sorted(SEC_IMPORTS - sec)
    if missing:
        raise SystemExit(f'{folder}/Security.symbols missing {missing}')

ios_cf = read_list(ROOT / 'tools/native-toolchain/ios/CoreFoundation.symbols')
missing_cf = sorted(CF_IMPORTS - ios_cf)
if missing_cf:
    raise SystemExit(f'ios/CoreFoundation.symbols missing {missing_cf}')

nm = Path(os.environ['LLVM_SYS_231_PREFIX']) / 'bin/llvm-nm'
for target in ('DARWIN', 'IOS', 'IOS_SIM'):
    archive = os.environ['TRUST_APPLE_' + target]
    rows = subprocess.check_output(
        [nm, '--extern-only', '--print-file-name', '--format=posix', archive], text=True)
    actual = sorted(line.split(']: ', 1)[1].rsplit(' ', 3)[:2] for line in rows.splitlines())
    if actual != EXPECTED:
        raise SystemExit(f'{target}: expected {EXPECTED}, found {actual}')
    print(f'{target} Apple trust imports and definitions checked')
