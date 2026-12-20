#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
mkdir "$src"
extract() {
    local revision=$1
    shift
    git -C "$here/../../.." archive "$revision" "$@" | tar -x -C "$src"
}
extract c05bc86f22dc6bfc2384d89ad00f94a098facc1e runtime/hirsel-core-rt/bare
extract 78a9616b2883be760c495650576b62520261caa5 runtime/hirsel-exec-helper/tests/client.hirsel runtime/hirsel-rt-host/native/linux_amd64.hirsel
extract d05187ba7808afde09199704b2b27efeb3dcfdb0 compiler/{hirsel-code-admission,hirsel-read-source,hirsel-source,hirsel.lock} core/programs/wasm_laws
cp "$here/../../../compiler/hirsel-code-admission/installed/test.sh" "$src/compiler/hirsel-code-admission/installed/"
extract 8aff62d5523502b62baa2f23fd9af9e94232c692 tools/hirsel-precompile/native tools/self-hosting/prepared_link.hirsel
extract 3281b7397100fdb0553f53db7c49404807b368da runtime/hirsel-direct-shells/{tests,bare/sign.hirsel}
extract 05f02496cf0d5978ef2f911aebf947fe5fc39bca runtime/tests/store-net/{abi,datagram}.hirsel runtime/hirsel-crash-model/native runtime/hirsel-direct-adapters/tests/abi.hirsel core/programs/store/corpus/format-25/directory/j-4
cd "$base"
sha256sum -c - <<'PINS'
4779b203171fa0ee508c8c6292ab3405af824217df21043db6fbae6522c55f7c  master-577/archives/libhirsel_rt_linux_x86_64.a
c9ce1d9b50d1c1c314c47e1d033013d47da40845cd7063f0cce5a91f555e2546  master-577/archives/libhirsel_rt_linux_arm64.a
7929842161af424e051f5c1f47890167546aa132cca7018449e37841cdc9d8cd  master-577/archives/libhirsel_pq_linux_arm64.a
0f9559aa0d981e087028c5ba479861785cc9dd10863b3420637fdb5a49fd04b8  master-577/archives/libhirsel_pq_linux_x86_64.a
6f3f172f0073395e6756735cb851afb72d627dc421ac84cd114e8e60dfe4dbec  master-577/rt-build
1a13868f25dfb90c9a31713a3fc3b815f55a922856ec11d2f48ce4694b5587d0  master-577/unpacked/linux-x86_64/compiler/driver
ac09407711f45d76a90dd43125d7007b89f8c265d43c9dba8a829837d8c43650  master-577/unpacked/linux-x86_64/hirsel
ea670dbc784bd1300feb2608acfaf5beb3972ad9dab97aeb2f00cce2ad6b4e23  exec-helper-3target/binaries/linux-x86_64/hirsel-exec-helper
0b362236ca9fe090a8af60f9184bcef575fa310e3943bb0b732f081504ce4ba0  exec-helper-3target/binaries/linux-arm64/hirsel-exec-helper
df346b13a48b9e5026906b8dbd3597505b670572d2c2c7a2817bc2cf302b4bae  exec-helper-3target/qemu-aarch64-static
dc2dba0b9b84273b6852161829131cbcf09e95640f10fd42394e5cfb87c11566  precompile/hirsel-precompile
0ff9dda8bc0edac102da9c6bc5c7058913b25aefdf822159b01c53a01dda9a1d  precompile-3target/live/linux-arm64/libexec/hirsel/hirsel-precompile
ddfefcd5f8aa09fd4127d48f188aa35f852090babd929daee397d942790a8986  zero-687c/core-builder
ad079dcff820c551c6f107de4ff3d99e06bd41e8bca0d582bcfb519f5c6729a3  zero-687c/current/libhirsel_direct_network_v1.a
6cc486c826e44171f3574eb2fcafd6f581d2fdf9eba48a68afd94018a15b6c1c  zero-687c/peer
31bc144537492e1caac6594a8f19af81204f246b31f32a3ea0fceb5ca8561fe3  zero-687c/tls
PINS
