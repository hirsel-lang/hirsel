"""Publish a prepared exact inventory and time public installer verification."""
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import tarfile
from tempfile import TemporaryDirectory
import time
from urllib.request import Request, urlopen

import release_prepare
import release_decision
from hdata import query, verify
from release_queue import DAY, RETENTION, Queue, read_json, sync_directory, sync_files, write_bytes, write_json
from release_record import check, encode, rolling_instant, sha

TOOLS = Path(__file__).resolve().parent
TRUST = TOOLS / "release-trust"
REPOSITORY = "hirsel-lang/hirsel"
RELEASES_API = f"repos/{REPOSITORY}/releases"
LIFETIME = 7 * DAY
RENEW_AFTER = DAY


def invoke(*args, **kwargs):
    return subprocess.run(args, cwd=TOOLS.parents[1], check=True, **kwargs)


def output(*args):
    return invoke(*args, stdout=subprocess.PIPE, text=True).stdout.strip()


def install_payload(checkout, directory, mount, plan, *, public):
    """Transport only the disposable candidate or public worker and the exact smoke plan."""
    for name, body in (("Dockerfile", plan["recipe"]), ("install-command", plan["run"][-1])):
        (directory / name).write_text(body)
    keys = ("--env=SMOKE_TARGET=", "--env=SMOKE_ARCHIVE=", "--env=HIRSEL_VERSION=")
    environment = [arg[6:] for arg in plan["run"] if arg.startswith(keys)]
    check(len(environment) == len(keys) and all("\n" not in line for line in environment),
          "invalid Linux install environment")
    (directory / "host.env").write_text("\n".join(environment) + "\n")
    archive = directory / "install.tar"
    with tarfile.open(archive, "w", dereference=True) as tar:
        tar.add(checkout / release_prepare.DIST / "smoke", "smoke")
        for name in ("Dockerfile", "host.env", "install-command"):
            tar.add(directory / name, name)
        tar.add(mount, "worker" if public else "candidate")
    return archive


def dispatch_install(queue, asset, digest):
    workflow = "release-install.yml"
    job = "Install " + digest
    dispatch = release_prepare.checkout_at(queue, "install-controller", queue.fetch_main())
    release_prepare.run_in(dispatch, "tools/ci-dispatch", workflow, "main",
                           "-f", f"asset={asset}", "-f", f"sha256={digest}")
    deadline = time.monotonic() + 180
    while time.monotonic() < deadline:
        runs = json.loads(output("gh", "run", "list", "--workflow", workflow, "--event", "workflow_dispatch",
                                 "--limit", "3", "--json", "databaseId,url"))
        for run in runs:
            run_id = str(run["databaseId"])
            jobs = json.loads(output("gh", "run", "view", run_id, "--json", "jobs"))["jobs"]
            if any(row["name"] == job for row in jobs):
                print(f"release: native ARM64 install {run['url']}", flush=True)
                invoke("gh", "run", "watch", run_id, "--exit-status", "--interval", "10",
                       stdout=subprocess.DEVNULL, timeout=1200)
                result = json.loads(output("gh", "run", "view", run_id, "--json", "jobs,conclusion,url"))
                check(result["conclusion"] == "success" and any(
                    row["name"] == job and row["conclusion"] == "success" for row in result["jobs"]),
                    f"{run['url']}: native ARM64 install did not run successfully")
                return result
        time.sleep(5)
    raise ValueError(f"no hosted ARM64 install for payload {digest}")


def native_arm_install(checkout, mount, plan, *, public):
    """Run the same installer in a native ARM64 container, before or after publication."""
    state = Path(os.environ["HIRSEL_RELEASE_STATE"])
    queue = Queue(state, checkout)
    with TemporaryDirectory(prefix="native-arm-", dir=state) as work:
        archive = install_payload(checkout, Path(work), mount, plan, public=public)
        digest = sha(archive)
        name = f"install-test-{digest}"
        # A draft provides authenticated, short-lived storage. Never create a tag.
        draft = json.loads(output("gh", "api", "--method", "POST", RELEASES_API,
                                  "-f", f"tag_name={name}", "-f", "target_commitish=main",
                                  "-F", "draft=true", "-F", "prerelease=true", "-f", "make_latest=false"))
        check(draft["draft"] and draft["tag_name"] == name, "unexpected install draft")
        endpoint = f"{RELEASES_API}/{draft['id']}"
        try:
            item = json.loads(output("gh", "api", "--method", "POST",
                                     f"https://uploads.github.com/{endpoint}/assets",
                                     "--header", "Content-Type: application/octet-stream", "-f", "name=install.tar",
                                     "--input", archive))
            check(item["digest"] == "sha256:" + digest, "ARM64 install upload digest differs")
            result = dispatch_install(queue, item["id"], digest)
            receipts = state / "install-receipts"
            receipts.mkdir(mode=0o700, exist_ok=True)
            write_json(receipts / f"{digest}.json", dict(input_sha256=digest, public=public, run=result))
        finally:
            current = json.loads(output("gh", "api", endpoint))
            check(current["draft"] and current["tag_name"] == name, "install draft changed")
            invoke("gh", "api", "--method", "DELETE", endpoint)


def origin_tag(queue, tag):
    """The commit origin's annotated tag peels to, or None when origin has no such tag."""
    ref = f"refs/tags/{tag}^{{}}"
    rows = queue.git("ls-remote", "--tags", "origin", ref).splitlines()
    if not rows:
        return None
    check(len(rows) == 1 and rows[0].endswith("\t" + ref), f"origin lists tag {tag} ambiguously")
    return rows[0].split("\t", 1)[0]


def tag_on_origin(queue, tag):
    check((commit := origin_tag(queue, tag)) is not None, f"origin lacks annotated tag {tag}")
    return commit


def cloudflare_r2_env(path, user_agent):
    values = {}
    for line in Path(path).read_text().splitlines():
        name, sep, value = line.partition("=")
        if sep and not name.startswith("#"):
            values[name.strip().removeprefix("export ")] = value.strip().strip("'\"")
    token = values["CLOUDFLARE_API_TOKEN"]
    account = values["CLOUDFLARE_ACCOUNT_ID"]
    request = Request(f"https://api.cloudflare.com/client/v4/accounts/{account}/tokens/verify",
                      headers={"Authorization": f"Bearer {token}", "User-Agent": user_agent})
    with urlopen(request, timeout=60) as response:
        access = json.load(response)["result"]["id"]
    return dict(os.environ, CLOUDFLARE_ACCOUNT_ID=account, AWS_ACCESS_KEY_ID=access,
                AWS_SECRET_ACCESS_KEY=hashlib.sha256(token.encode()).hexdigest())


def catalog_env():
    if "AWS_ACCESS_KEY_ID" in os.environ:
        return os.environ.copy()
    return cloudflare_r2_env(Path.home() / ".config/hirsel/cloudflare.env", "Hirsel-Release/1")


def resolve_verifier(queue, verifier, message):
    if verifier is None:
        tools = [signer(directory) for directory in queue.candidates.iterdir()]
        verifier = max((path for path in tools if path.is_file()),
                       key=lambda path: path.stat().st_mtime, default=None)
    check(verifier is not None, message)
    return verifier.resolve(strict=True)


def rolling_channels(queue, verifier):
    tool = resolve_verifier(queue, verifier,
                            "pass --verifier or HIRSEL_RELEASE_TOOL to verify the signed rolling version floor")
    return json.loads(output(TOOLS / "catalog", "--tool", tool, "rolling-channels"))


def prepare_darwin(directory, request, run):
    target = directory / "darwin"
    if receipt := read_json(target / "receipt.json"):
        check(receipt["run"] == run, "Darwin assets are already bound to another workflow run")
        return receipt
    check(not (directory / "github-notes.md").exists(), "stage Darwin before creating the GitHub draft")
    with TemporaryDirectory(prefix="darwin-", dir=directory) as work:
        staging = Path(work) / "darwin"
        staging.mkdir()
        receipt = output(TOOLS / "sign-release", "prepare-macos", "--tag", request["tag"],
                         "--commit", request["commit"], "--run", str(run), "--assets", staging / "assets")
        write_bytes(staging / "receipt.json", receipt.encode())
        sync_files(staging)
        staging.replace(target)
        sync_directory(directory)
    return read_json(target / "receipt.json")


def prerelease_inventory(directory, ready, *, stage=False, require_darwin=False):
    return query("prerelease", directory=directory, record=ready["candidate"],
                 stage=stage, require_darwin=require_darwin)


def github_stage(queue, directory, request, ready):
    tag, commit = request["tag"], request["commit"]
    check(tag_on_origin(queue, tag) == commit, f"origin tag {tag} points to a different commit")
    inventory = prerelease_inventory(directory, ready, stage=True)
    expected = inventory["expected"]
    marker = f"<!-- hirsel-candidate-sha256 {inventory['record']['sums_sha256']} -->"
    pages = output("gh", "api", "--paginate", "--slurp", RELEASES_API)
    metadata = verify("github-metadata", tag=tag, pages=pages)
    if metadata is None:
        notes = queue.git("show", f"{commit}:docs/releases/{tag}.md")
        check(notes.strip(), f"missing release notes for {tag}")
        notes_path = directory / "github-notes.md"
        write_bytes(notes_path, (notes.rstrip() + "\n\n" + marker + "\n").encode())
        # The create response carries the ID before the paginated list can see the draft.
        metadata = json.loads(output("gh", "api", "--method", "POST", RELEASES_API,
                                     "-f", f"tag_name={tag}", "-f", f"target_commitish={commit}",
                                     "-F", "draft=true", "-F", "prerelease=true", "-f", "make_latest=false",
                                     "-F", f"body=@{notes_path}"))
        print(metadata["html_url"], flush=True)
    plan = verify("github-plan", tag=tag, marker=marker, metadata=metadata, expected=expected)
    if plan["upload"]:
        endpoint = f"{RELEASES_API}/{metadata['id']}"
        for asset_id in plan["delete"]:
            invoke("gh", "api", "--method", "DELETE", f"{RELEASES_API}/assets/{asset_id}")
        with ThreadPoolExecutor(max_workers=2) as pool:
            transfers = [pool.submit(invoke, "gh", "api", "--method", "POST",
                                     f"https://uploads.github.com/{endpoint}/assets",
                                     "--header", "Content-Type: application/octet-stream", "--silent",
                                     "-f", f"name={name}", "--input", directory / inventory["paths"][name])
                         for name in plan["upload"]]
            for transfer in transfers:
                transfer.result()
        metadata = json.loads(output("gh", "api", endpoint))
        verify("github-inventory", tag=tag, marker=marker, metadata=metadata, expected=expected)
    return metadata, expected


def github_publish(queue, directory, request, ready):
    tag, commit = request["tag"], request["commit"]
    metadata, expected = github_stage(queue, directory, request, ready)
    if metadata["draft"]:
        check(tag_on_origin(queue, tag) == commit, f"origin tag {tag} changed before publication")
        release_decision.require_release(tag, commit, directory=directory,
                                         darwin=(directory / "darwin/receipt.json").is_file())
        metadata = json.loads(output("gh", "api", "--method", "PATCH", f"{RELEASES_API}/{metadata['id']}",
                                     "-F", "draft=false", "-f", "make_latest=false"))
        check(metadata["draft"] is False, "GitHub prerelease is still a draft")
        verify("github-inventory", tag=tag, metadata=metadata, expected=expected)
    check(tag_on_origin(queue, tag) == commit, f"origin tag {tag} changed during publication")
    return int(datetime.fromisoformat(metadata["published_at"]).timestamp())


def signer(directory):
    return directory / release_prepare.X86 / "build/hirsel-release"


def catalog(directory, *args):
    invoke(TOOLS / "catalog", "--tool", signer(directory), *args, env=catalog_env())


def stranger_gate(directory, record, bootstrap_format_cutover=False):
    receipt = directory / "stranger-staged.json"
    target = f"{platform.machine()}-unknown-linux-gnu"

    def qualified():
        return query("stranger", directory=directory, record=record, target=target,
                     allow_registry_deferral=bootstrap_format_cutover)

    if not qualified():
        invoke(TOOLS / "stranger-cold-start", record["tag"], "--candidate", directory / "candidate",
               "--release", directory / "release", "--qualifier",
               directory / target / "build/fault-worker", "--receipt", receipt,
               *(["--bootstrap-format-cutover"] if bootstrap_format_cutover else []))
        check(qualified(), f"stranger walkthrough did not qualify the sealed inventory: {receipt}")
    return read_json(receipt)["result"]


def stage_assets(queue, directory, request, ready):
    if request["kind"] == "pre":
        stranger_gate(directory, ready["candidate"])
        github_stage(queue, directory, request, ready)
    else:
        catalog(directory, "upload", request["tag"], directory / "release")


def publish(queue, directory, request, ready, key, *, bootstrap_format_cutover=False, hourly_tool=None):
    """Sign and publish the inventory whose staged installer walkthrough qualified."""
    tag = request["tag"]
    tool = hourly_tool or signer(directory)
    if hourly_tool:
        check(request["kind"] == "canary", "hourly publication is for canary only")
        release_decision.hourly(ready["candidate"], "canary")
    walkthrough = None
    if request["kind"] == "pre":
        walkthrough = stranger_gate(directory, ready["candidate"], bootstrap_format_cutover)
    envelope = directory / "record.json"
    expected = ready["candidate"] if request["kind"] == "canary" else prerelease_inventory(directory, ready)["record"]
    if not envelope.is_file():
        with TemporaryDirectory(prefix="record-", dir=directory) as raw:
            pending = Path(raw) / "record.json"
            if request["kind"] == "canary":
                invoke(TOOLS / "sign-release", "canary", "--evidence", directory, "--tool", tool,
                       "--key", key, "--output", pending, *(["--hourly"] if hourly_tool else []))
            else:
                published = github_publish(queue, directory, request, ready)
                fields = dict(expected, published_at=published)
                payload = Path(raw) / "payload.json"
                payload.write_bytes(encode(fields))
                with pending.open("wb") as stream:
                    invoke(signer(directory), "sign-record", TRUST / "root.pub", TRUST / "keys.json",
                           key, tag, payload, stdout=stream)
            write_bytes(envelope, pending.read_bytes())
    # Retry uses the exact verified envelope. Catalog CAS preserves a newer selection.
    verified = output(tool, "inspect-record", TRUST / "root.pub", TRUST / "keys.json", tag, envelope)
    query("signed-candidate", inspection=verified, expected=expected, kind=request["kind"])
    if hourly_tool:
        invoke(TOOLS / "catalog", "--tool", tool, "publish", tag, envelope, "--hourly", "--upload-from",
               directory / "release", "--key", key, "--source-repo", queue.repository, env=catalog_env())
    elif request["kind"] == "canary":
        catalog(directory, "publish", tag, envelope, "--upload-from", directory / "release", "--key", key,
                "--source-repo", queue.repository)
    else:
        catalog(directory, "stage", tag, envelope)
        catalog(directory, "promote", tag, "--key", key, "--verify-served-bytes")
    return walkthrough


def sign_into(directory, request, ready, key, into, now):
    """Sign a canary record and first-use `canary` / `commit:` pointers into `into` without publishing."""
    check(request["kind"] == "canary", "--sign-into is for canary candidates only")
    tag = request["tag"]
    tool = signer(directory)
    into.mkdir(parents=True, exist_ok=True)
    record = into / "record.json"
    record.unlink(missing_ok=True)
    invoke(TOOLS / "sign-release", "canary", "--evidence", directory, "--tool", tool,
           "--key", key, "--output", record)
    verified = output(tool, "inspect-record", TRUST / "root.pub", TRUST / "keys.json", tag, record)
    query("signed-candidate", inspection=verified, expected=ready["candidate"], kind="canary")
    answer = json.loads(verified)
    fields = answer["record"]
    retention = fields["published_at"] + RETENTION
    pointers = []
    for selector in ("canary", "commit:" + fields["commit"]):
        expires = now + LIFETIME if selector == "canary" else min(now + LIFETIME, retention)
        payload = dict(schema=2, sequence=now, valid_from=now, expires=expires, selector=selector,
                       tag=fields["tag"], record_sha256=answer["record_sha256"])
        name = selector.replace(":", "-")
        payload_path = into / f"{name}.payload.json"
        pointer_path = into / f"{name}.json"
        payload_path.write_text(json.dumps(payload, separators=(",", ":")) + "\n")
        try:
            wire = invoke(TOOLS / "sign-release", "pointer", "--tool", tool, "--key", key,
                          "--payload", payload_path, "--record", record, "--selector", selector,
                          "--now", str(now), "--previous", "0", stdout=subprocess.PIPE).stdout
        finally:
            payload_path.unlink(missing_ok=True)
        write_bytes(pointer_path, wire)
        invoke(tool, "inspect-pointer", TRUST / "root.pub", TRUST / "keys.json", selector,
               str(now), "0", pointer_path, stdout=subprocess.DEVNULL)
        pointers.append(pointer_path.name)
    return dict(record=record.name, pointers=pointers)


def maintain(queue, verifier, key, now):
    """Renew the `canary` pointer near expiry and withdraw published canaries past retention."""
    tool = resolve_verifier(queue, verifier,
                            "pass --verifier or HIRSEL_RELEASE_TOOL to maintain the canary catalog")
    env = catalog_env()
    invoke(TOOLS / "catalog", "--tool", tool, "renew", "canary", "--key", key,
           "--lifetime", str(LIFETIME), "--after", str(RENEW_AFTER), "--retention", str(RETENTION), env=env)
    withdrawn, kept = [], []
    for directory in sorted(queue.candidates.iterdir()):
        if not directory.is_dir():
            continue
        request = read_json(directory / "request.json")
        promotion = read_json(directory / "promotion.json")
        if not request or request.get("kind") != "canary" or not promotion or "published_at" not in promotion:
            continue
        if promotion.get("withdrawn_at") is not None:
            continue
        tag = request["tag"]
        if now < rolling_instant(tag) + RETENTION:
            continue
        try:
            invoke(TOOLS / "catalog", "--tool", tool, "withdraw", tag,
                   "--retention", str(RETENTION), env=env)
        except subprocess.CalledProcessError:
            kept.append(tag)
            continue
        withdrawn.append(tag)
        promotion["withdrawn_at"] = now
        write_bytes(directory / "promotion.json", (json.dumps(promotion, sort_keys=True) + "\n").encode())
    return dict(renewed="canary", withdrawn=withdrawn, kept=kept)


def measure_hosts(directory, request, ready, *, public):
    """Run both target installers and return their actual completion times."""
    def install(entry):
        start = time.monotonic()
        target, digest = entry["host"], entry["sha256"]
        if public:
            worker = next(asset for asset in entry["assets"] if asset["role"] == "worker")
            asset = directory / "release" / worker["name"]
            check(sha(asset) == worker["sha256"], f"{target} bootstrap worker differs from the record")
            release_prepare.smoke(TOOLS.parents[1], target, request["tag"], digest, asset, invoke,
                                  public=True, rolling=request["kind"] == "canary")
        else:
            with TemporaryDirectory(prefix="probe-", dir=directory) as raw:
                path = Path(raw)
                (path / target).mkdir()
                (path / target / "fault-worker").hardlink_to(directory / target / "build/fault-worker")
                checkout = TOOLS.parents[1]
                release_prepare.qualify_host(checkout, target, request["tag"], path, directory / "release",
                                             directory / "candidate", digest, invoke)
        return target, dict(finished_at=time.time(), seconds=round(time.monotonic() - start, 3))

    with ThreadPoolExecutor(max_workers=2) as pool:
        return dict(pool.map(install, ready["candidate"]["hosts"]))


def result(request, received_at, hosts):
    finished = max(host["finished_at"] for host in hosts.values())
    return dict(received_at=received_at, installed_at=finished, hosts=hosts,
                request_to_install_seconds=round(finished - received_at, 3),
                commit_to_install_seconds=round(finished - request["commit_at"], 3))
