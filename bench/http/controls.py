"""Frozen external Rust peers for the network, QUIC, multicore and Frames benchmarks.

Each crate is the original source at REVISION of UPSTREAM, extracted offline to a
directory that keeps repository-relative paths (see README.md). Every pinned file is
checked before any byte is staged, and only the checked bytes reach Cargo. A crate that
depends on an in-tree crate by relative path sees that crate from this checkout, as the
original build did.
"""

import hashlib
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]

UPSTREAM = "https://github.com/hirsel-lang/hirsel.git"
REVISION = "1163d25ed7fd1151459fc48aa21dac0392a6eb7f"
CRATES = {
    "b1": ("bench/micro/http", {
        "Cargo.toml": "ceb920def1d9cde9cde174d82f11ed92c822a34055b861fe315f868f757e22d2",
        "Cargo.lock": "8a2b653bfdd239f7347792fbf00c4cb15469291921f904f970f1787be78495e1",
        "workload.rs": "ed39d21a747d2768b2aee17230be79b2a804f587681d78a70b1e5f946b8f00fc",
        "hyper/Cargo.toml": "87b8db771ead51bf274259c917757e94377a3afc5558b57fdcb7681eedbeedbf",
        "hyper/src/main.rs": "5aaf736044941cbf1f0a3ef8ceced401fd67b4824841a2418b815b4dce6b504c",
        "tokio/Cargo.toml": "d99cda96ac6f7ed654c1ff96f8a3a1ebc2c0ebd8ffd3fbac4d3227ea2bc84e44",
        "tokio/src/main.rs": "a48006f84454e6ed9cd41322926095bc50666833bc66d638b830bb55d2da422c",
    }),
    "axum": ("bench/http/rust", {
        "Cargo.toml": "a99eb218aea0e5502f6beeeec184b0b9b47b44bf6589368ebb83871a4d41f422",
        "Cargo.lock": "1f098a084296ce6f2c97f0d650f933a506c0a5662a20514f4b076b70f8d62929",
        "src/main.rs": "955327b494c2712d70a7b5c6f7e61e9357ac6d251d322b1ac8ac3452a886e006",
    }),
    "objstore": ("bench/objstore", {
        "Cargo.toml": "45cb4057aef56f8acb4559ef3c62a17aecc6a0334317b59b89413bf79bfabc22",
        "Cargo.lock": "eab01298b3fc0d6f8a9ae917a1961e491d304d691249313030429ecdab24f3c0",
        "src/main.rs": "a31242dcdfb23aa87b34f33782a534e262bf3b6e19b894fa952d31129cfc1a05",
        "src/socket.rs": "05de86f4bff01211b7871a13b0de39e3a1af313577302daf5865b65660a7fb37",
        "src/tls.rs": "d22aec2af2a9b3c03c68a8ecee140a208004913e361d2bb04e44a2b885850a0e",
    }),
    "multicore": ("bench/multicore/rust", {
        "Cargo.toml": "12b892e0bef6a02ec5105770a4da08bea8638e640899388b7f7800619df9be92",
        "Cargo.lock": "59873923eb62f3e7b81f725df43b00f92beb6d063ebbf9d808e8b07ff3d38fe6",
        "rust-toolchain.toml": "da74f15d4ea22066934e0bfe22c80c56f370325f9cbec579de66f080046cca1c",
        "src/bin/regimes.rs": "abe574a0e807bc92272e31ca237749102e9963db41b9896c28bcd2eea68dfbbf",
        "src/bin/runtime.rs": "697fde6a6e0e210067eede4d6fedfbcf2ff94f5b11eae1cd6a241ac2175bcc65",
        "src/bin/s0.rs": "90205de12002baf6de11c701f9e66167f7353afbee2d54fede3f2975f2297047",
    }),
    # quinn's sender and receiver for the QUIC cost target, built against quinn by bench/quic/cost.py.
    "quic": ("bench/quic", {
        "cost_quinn.rs": "a3377e734ded573f658a46fe28f79eb1c2d82b59716b2ebdb72ce84d535e56d3",
    }),
    # The Rust client of the nightly Frames ceiling, built against the kernel and Place
    # bindings `hirsel sdk rust-remote` generates for this checkout (core/tools/client_corpus.py).
    "frames": ("core/programs/runner/tests", {
        "client_corpus_rust.rs": "c2ee716014b299c50a063977b9b8eceae8a0adbf2b5e791ccd9f25df2e2fe7af",
        "client_corpus_rust_json.rs": "7359092a6b18d10de06bede04bd8aa25708e3b3b1ca9a93d8e3cf83bf72ae1f4",
        "client_corpus_rust_live.rs": "77662e1f56547f353372d44975a4305ca1d61763c203233abc1118949c13ee99",
        "client_corpus_rust_roles.rs": "16cb049478f08893c0f3759e63547630d647992d6470a8a90546f1c7fe89426b",
        "client_corpus_rust_room.rs": "407665a236316fbc88de9444a5a74449c0f49bb4028c67182c139497c8a11382",
        "client_tap_rust.rs": "268cf37ad0f4ee3496d78462d01b4a04aa226fba287e59cd6d992293933d73be",
    }),
    # Single-stream Linux echo floor peer and trace probe (bench/units/floor/build.py).
    "floor": ("bench/units/floor", {
        "main.rs": "058947fab381b8df9df6206477009802cf15d7cf3e7080684f56f569cc066dd3",
        "uring.rs": "39f01efa90206eaa8736260c8c3c69d4d31af8460353e4eb8e73d562032c1e60",
        "generator.rs": "a4260c915c1e7fff16aa9142a3d24d84b5deb6a44cfe2c9bca944f4f45c63f7f",
        "trace.rs": "f8b996fd4696083a24a4a16b1ffdfc06ec38d80b38d2c6da38a2ccc9f2d14664",
    }),
    # Matched safe-Rust Structures comparator (bench/structures/structures_bench.py).
    "structures": ("bench/structures/rust", {
        "btree.rs": "b8ab3fcc2ec8a03f5031aecb5503e1d53d5ea43c5b786200c988c2eb4d4115ac",
        "hashmap.rs": "e8046b0750242b9a2b3dda34b2bbdc7bd1ee6f9957b51588d3701c8c986be571",
        "heap.rs": "558ace382916d65e7d1432d63c3d400006847f524f5900e7013351cb32deca2d",
        "radix.rs": "eb2b18c5d1ad1e62a6d6bb1a58feb552aedacfb079b439fdd7b374bbc65fdaf0",
        "structures.rs": "fb91bd9435c8f0476b38132671f60a76be38f57c764fb0470c9374e271bdacf8",
        "unionfind.rs": "24f484862ea112f698f6ce2c58127d2ddb9dab11cc098619a07ac8c938ee7f10",
    }),
    # Frozen AWFY Rust hello probe and matched pool ports (bench/awfy/build.py).
    "awfy": ("bench/awfy", {
        "hello.rs": "c8e0583694bb1e0188dbe28fe0d65ac1130723c55f968b6262b906c147f72549",
        "pool-ports/rust/cd_pool.rs": "76fb134517338427a52003090f803a468b667d7ba171f2dde997d46892b5a4e6",
        "pool-ports/rust/deltablue_pool.rs": "cc6b466f67b8e1b1413844eb439105b11269423b44727db9344f458b9121f0ac",
        "pool-ports/rust/havlak_pool.rs": "71d66716eeb807b12dd40c88e4453616dd9443475089443622faf78b2be483f2",
        "pool-ports/rust/json_pool.rs": "c8e119c90dc585927453b8e055058ca155dce42f578b964ed585a801d8e4c726",
        "pool-ports/rust/linked_small.rs": "2a7fcb05edbc62d4865e9c0b84c5e2400b3e9c0ac460d5808936f56ac41b7544",
        "pool-ports/rust/trees_pool.rs": "315949c0b1b7d52b9041a335843080dbf52855bf3052f4103a6efa1a9b30c71d",
    }),
    # Frozen core-std SOTA Rust comparator crate (bench/perf-canary/board_kits.py core_std_arms).
    "core-std": ("bench/core-std/rust", {
        "Cargo.lock": "67fcb261dc4f5a2f5eb8a667fb04b3a52fed1ed2250660ee4898426fe02b70ae",
        "Cargo.toml": "3de5f05c1f96ab0acb0fe8686c538b55486ec19c3cb5c391f83d5022d683cce6",
        "src/benchzstd.rs": "d7ede80612214691a62145a7afd91c79a6f073fb4ba8c6abc56871cf0b3346d5",
        "src/bytes_codec.rs": "b1d1cb20297a795313095bc757364aa985fd5b800319dcd806257eae9839e579",
        "src/collections.rs": "4fa46f79ba70b29fbc25c59e433ab69172eb983af5e51ab1d8a3884fd99303cd",
        "src/compress.rs": "6764467a6c2f23c91d2e6bb75c98dce85a9e0d9a7c7e734b6c94f161b8d6bb65",
        "src/crc.rs": "93951c2cb7bd2c115e3c51218773d7d32ffb212faf90de529e88f9bf7871dc4b",
        "src/crc/folding.rs": "088c989ae9c817548bdd753e9814c52eff7f2805eeee7e79e5ab5044738e2d8e",
        "src/crc32c.rs": "fbb17be8d862a820f8cbbe7af65edcbfedda1db9af7a6eea4f025fbf566165d8",
        "src/hash_crypto.rs": "b72e20ae1dc678091444eb917333fccb2b1a328e39d899751bbeb54fa45b5a5d",
        "src/main.rs": "6574b9b778eb7f4a342730f1dcbb21d5b88c9a83d4d99f0451a0067e71055201",
        "src/text_parse.rs": "baae79af2af7b30acd431535f047cc82497fd3ef797cb650b2b8b17e5b3ea144",
    }),
}
# Pinned files outside a crate's directory that its sources include by relative path,
# by repository-relative path. The langarena pair is shared with the langarena peers.
INCLUDED = {"multicore": {
    "core/langarena/rust-matched/matmul.rs": "8a8f464ce600faff28f6eb40c8777859696cf78cc5878ebdbd4d0581aa2d31f1",
    "core/langarena/rust-matched/support.rs": "8ac2bd5d91a1953f47f66b412d48521eb7ca5a8953b84e3a28be2f2788d343ca",
}}
# This checkout's paths that a crate's in-tree path dependencies resolve through: the
# dependency and the workspace root it inherits package fields from.
IN_TREE = {"objstore": ("Cargo.toml", "crates")}


# Frozen external Wasmtime differential reference (pinned outside the repo build
# and Cargo graph; supplied explicitly via `--wasm-reference`).
WASM_REFERENCE_VERSION = "wasmtime 48.0.10"
WASM_REFERENCE_REVISION = "d91a377412a786f9e35f1477c9329ea29980796a"
WASM_REFERENCE = {
    "crates/hirsel-core-contained/Cargo.toml": "dd5a0a91d64d07d90ba85ef52f94f7a98859f20e9261919a51bfc1fab01857a2",
    "crates/hirsel-core-contained/src/compute_run.rs": "e787f7b5e0708da6ff0e6029029ab852c0a35142eea1434a374df2736d4cb448",
    "crates/hirsel-core-driver/examples/wasm_compute.rs": "d11c6ce2b255de896ee1b911c83882261faa0960c970d3fc3b5bdd713b447ed0",
    "crates/hirsel-core-driver/examples/wasm_compute/abi.mjs": "1fd8145647e3da9db44905982c60be7a5f6f8686a59be329869852ceda6677c4",
    "crates/hirsel-core-driver/examples/wasm_compute/bench.mjs": "a77d2cdc1f06c9d0f45655fbabcf4b8a4692dcee6a61168d819b90b80c8dbe0b",
    "crates/hirsel-core-driver/examples/wasm_compute/bounds.rs": "742f3c8bf02712ff456d790cf7966c615bb5e1ab85dcdac926d30878e98337da",
    "crates/hirsel-core-driver/examples/wasm_compute/browser.mjs": "66484a5873013edc6fa18635881130a7ff3ce1696aae54a5d8037f93b701881c",
    "crates/hirsel-core-driver/examples/wasm_compute/consumer.mts": "bc7df1dcfa41cc3f5e382f568930931643cf798652bb0e6144df93f0d1d1675b",
    "crates/hirsel-core-driver/examples/wasm_compute/digests.rs": "651950b3a5d0c43521b476dbcf4ac5ec6b36037ae7fc64e8b341b6ab998256eb",
    "crates/hirsel-core-driver/examples/wasm_compute/doc_law.hirsel": "d0131ad8d880b607b8e423d1a0f599b44c5ec9eb26cc0bd5e5f9737cd74e7163",
    "crates/hirsel-core-driver/examples/wasm_compute/docs.hirsel": "bf7e8344e61c6aa1aa150ba591c8285d7fe4b81b6f05a0228f35271d0be20434",
    "crates/hirsel-core-driver/examples/wasm_compute/fixtures.mjs": "1fbe12892130740f83136acfcc6bd71c2670715c796ece16ebd2436bac34625b",
    "crates/hirsel-core-driver/examples/wasm_compute/frame.hirsel": "187f81ae3d3532b5a816831923b9820971438f7ce748dc6c8c7e503444995c74",
    "crates/hirsel-core-driver/examples/wasm_compute/instance.rs": "05df7ae205d0493176f0b264c345421882849d109d78f69b2878e7c185a7603a",
    "crates/hirsel-core-driver/examples/wasm_compute/machine.mts": "176d6c4ad63d92813641d8205286f29f219d08d0a40802eca91754f464b3b590",
    "crates/hirsel-core-driver/examples/wasm_compute/map-expected.json": "f59898fc931f73e0dc63edefff813d73a289fac3cd287e65f889be9d51e25ed6",
    "crates/hirsel-core-driver/examples/wasm_compute/matrix.mjs": "aae6731f74862136e9810b037b0fe09d32abd4927ebc9018f88f234ba162bacc",
    "crates/hirsel-core-driver/examples/wasm_compute/matrix.rs": "5337c86a2bffe97bdf5c5b922dcac7ee954cd0c7eb3f356e651e8c015c3e3e40",
    "crates/hirsel-core-driver/examples/wasm_compute/numeric.rs": "3001dc80a4f96a8393a068b19ef376917a467f84fc21088dbddf428b8c09031f",
    "crates/hirsel-core-driver/examples/wasm_compute/scale.rs": "12bd62ba31c59719d08896dc2d58245a02cc6a044e8c11991f0f52b2248482b6",
    "crates/hirsel-core-driver/examples/wasm_compute/simd.rs": "e1b8ec92322d77aabb3c46b365068a4ce8f903bfd00aad0c0b771089487f9f82",
    "crates/hirsel-core-driver/examples/wasm_compute/stage-doc-matrix.py": "00de8ed2869920768acc561d3db3241cde8ae601db9fd79de33c509dfb6341b7",
    "crates/hirsel-core-driver/examples/wasm_compute/steps.rs": "f2aeb5532f620173ddbd46690969333c117b70694acad06c4ae12322600a31df",
    "crates/hirsel-core-driver/examples/wasm_packet.rs": "6787bb0e4ac0304796305887e693e98880101cfdb9cbf387062e48b8aa3499eb",
    "crates/hirsel-core-driver/examples/wasm_packet/lifecycle.rs": "864d9d8a5ab6139dadc33e89f65fbeb20ecf676a689a252e837bc9b44a31b400",
    "crates/hirsel-core-driver/examples/wasm_packet/native.rs": "1275a608396584cace6aaf5118d8de02acd1091b88d5017f8e1728ebee2fd9f7",
    "crates/hirsel-core-driver/examples/wasm_packet/payer.rs": "7338bdfac068f024cb14f8552e00061cd3972ebf15f6075967e8e68e3dd81f85",
    "crates/hirsel-core-driver/examples/wasm_packet/vectors.py": "ccd4838302ddb7bfcfb80ce40a8f426b2c1aeb23d452f5ce0a3031b010b9d5aa",
    "crates/hirsel-core-driver/examples/wasm_packet/vectors.rs": "9c7052e83f728b94b029753fc3d174a3986e3922f2ddfb76b5c9f90533fc797a",
    "crates/hirsel-core-driver/examples/wasm_parity.rs": "2841fee9264aa70e97ee4085f4a033d66e9094d9f51d5e0bfdcd884529153d8e",
    "crates/hirsel-core-driver/examples/wasm_parity/classify.rs": "8dd21b0d04efb8e1a272c597e68fd35df818d568a3c1068c1fea3f3d3b535c90",
    "crates/hirsel-core-driver/examples/wasm_parity/corpora.rs": "c61079b7cd6bbff18e75f79ee9a5cd4699988f069ac67bf3c70defaca3488695",
    "crates/hirsel-core-driver/examples/wasm_parity/exclusions.json": "85e2fa26428e631e18e9155d32156f8ce0a322ed82d5ddd351de4648922bea52",
    "crates/hirsel-core-driver/examples/wasm_parity/exec.rs": "0434af4d07c409fce28fcae3f350d555714a6328b2ed3d5703c07c0eab3d2729",
    "crates/hirsel-core-driver/examples/wasm_parity/packets.rs": "2455062aff2008a4f38a551fc88a365b4cdcdc87349135fe08d20dd1d9164699",
    "crates/hirsel-core-driver/examples/wasm_parity/programs.rs": "2a99676d83a21cb707c9b551b6c7ed1d4ddac7842a20a26f1ebac8c2c872ffa7",
    "crates/hirsel-core-driver/examples/wasm_parity/wasm.rs": "48b588748ca09b6d6355f5049329bb68ed5c3bbc842ff054568d1e5b13aeebfd",
    "crates/hirsel-core-program-tests-wasm/Cargo.toml": "213a4d2fd390062f61f3c83bad30c366fddbadd2225c899be8ab82fd397d8a72",
    "crates/hirsel-core-program-tests-wasm/tests/differential.rs": "da384d367a3ab25245130a447df1d84a0afa38e0b06ed4a6a57307e0fa5f8a85",
}


def verified_wasm_reference(control):
    """Read every pinned file of the frozen Wasmtime reference from CONTROL."""
    if control is None:
        raise ValueError("--wasm-reference is required for the frozen Wasmtime parity control")
    root = Path(control).resolve()
    if root.is_relative_to(ROOT):
        raise ValueError("--wasm-reference must point outside this checkout")
    sources = {}
    for name, digest in WASM_REFERENCE.items():
        path = root / name
        sources[name] = path.read_bytes()
        if hashlib.sha256(sources[name]).hexdigest() != digest:
            raise ValueError(f"{path}: expected SHA-256 {digest} at {WASM_REFERENCE_REVISION}")
    return sources


def stage_wasm_reference(control, destination):
    """Copy the verified Wasmtime reference files into a new external DESTINATION."""
    destination = Path(destination).resolve()
    if destination.is_relative_to(ROOT):
        raise ValueError("wasm-reference destination must point outside this checkout")
    sources = verified_wasm_reference(control)
    destination.mkdir(parents=True)
    for name, data in sources.items():
        (destination / name).parent.mkdir(parents=True, exist_ok=True)
        (destination / name).write_bytes(data)
    return destination


def pins(crate):
    """Every pinned file of CRATE as {repository-relative path: SHA-256}."""
    base, files = CRATES[crate]
    return {f"{base}/{name}": digest for name, digest in files.items()} | INCLUDED.get(crate, {})


def verified(control, crate):
    """Read every pinned file of CRATE from the extraction root CONTROL, checking each."""
    if control is None:
        raise ValueError(f"--rust-control is required to build the {crate} Rust peer")
    sources = {}
    for name, digest in pins(crate).items():
        path = Path(control) / name
        sources[name] = path.read_bytes()
        if hashlib.sha256(sources[name]).hexdigest() != digest:
            raise ValueError(f"{path}: expected SHA-256 {digest} at {REVISION}")
    return sources


def stage(control, crate, destination):
    """Copy the verified crate from the extraction root CONTROL into a new DESTINATION.

    Files land at their repository-relative paths under DESTINATION. Returns the crate root.
    """
    sources = verified(control, crate)
    destination = Path(destination)
    destination.mkdir(parents=True)
    for name, data in sources.items():
        (destination / name).parent.mkdir(parents=True, exist_ok=True)
        (destination / name).write_bytes(data)
    for path in IN_TREE.get(crate, ()):
        (destination / path).parent.mkdir(parents=True, exist_ok=True)
        (destination / path).symlink_to(ROOT / path, target_is_directory=(ROOT / path).is_dir())
    return destination / CRATES[crate][0]


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--wasm-reference":
        print(stage_wasm_reference(sys.argv[2], sys.argv[3]))
    elif len(sys.argv) == 3 and sys.argv[1] == "--wasm-reference":
        count = len(verified_wasm_reference(sys.argv[2]))
        print(f"{count} files verified for {WASM_REFERENCE_VERSION} at {WASM_REFERENCE_REVISION}")
    elif len(sys.argv) == 4 and sys.argv[1] in CRATES:
        print(stage(sys.argv[2], sys.argv[1], sys.argv[3]))
    else:
        sys.exit(f"usage: controls.py {{{','.join(CRATES)} | --wasm-reference}} CONTROL [DESTINATION]")
