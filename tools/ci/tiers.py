#!/usr/bin/env python3
"""Post the Linux CI `ci/main`, `ci/nightly` and `ci/watchdog` commit statuses.

    tiers.py tested REPO HEAD            # newest first-parent ancestor with a completed ci/main
    tiers.py watchdog REPO HEAD          # post ci/watchdog on HEAD (RUN_URL from the environment)
    tiers.py status CONTEXT REPORTS OUT  # read NEEDS/WINDOW (LAW_PARTS, STRICT) from the environment

`tested` searches the whole first-parent history; a HEAD with no tested ancestor at all fails the
plan job, so its ci/main is red (job:plan).

`ci/watchdog` is red when the newest `ci/nightly` on main is older than NIGHTLY_HOURS (or there is
none), or when a first-parent main commit older than CADENCE_HOURS has no tested descendant-or-self,
that is, it is newer than the newest commit carrying a completed `ci/main` or a successful
`ci/sentinel`. A commit's age is its committer date, which `land-main.sh`'s rebase sets at landing.
It is posted by every tier-M main run and by watchdog.yml from GitHub's schedule.

A status is green iff every failing label is in `tools/ci/known-reds.toml`. The summary separates
failures, explicit passes and baseline entries with no verdict. A new failure turns the status red
and names the label, window and owner area.
With STRICT (a release call) the baseline is empty: every red fails.

Tier N's law-board job runs the workspace members in LAW_PARTS parts (one member per part would
not fit: the runner member alone takes two hours on a hosted runner). Each part names each red law
with its own label (`law:<package>@<major>/<module>/<law>`, or `law:<package>@<major>:infra` for a
member that failed with no red law to name; see core/tools/law_board.py) in its LAW_LABELS list and
counts the members that completed a test body in LAW_BODIES. The board is red as `law:board:infra`
when any part's list is missing or unreadable, when no part counts a completed body, or when the job
failed with no label at all.
"""

from datetime import datetime, timezone
import json
import os
import re
from pathlib import Path
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]
BASELINE = ROOT / "tools/ci/known-reds.toml"
CONTEXT = "ci/main"
# The law-board job's parts write their labels list and body count under the tier's reports
# directory as LAW_PART-<part>/{LAW_LABELS,LAW_BODIES}.
LAW_BOARD = "law-board"
LAW_PART = "tier-n-law-board"
LAW_LABELS = "labels.json"
LAW_BODIES = "bodies.json"
BOARD_INFRA = "law:board:infra"
COMPLETED = {"success", "failure", "error"}
# The statuses that make a commit tested, with the states that count: tier M's base needs ci/main;
# the watchdog also counts a successful ci/sentinel.
TIER_M = {CONTEXT: COMPLETED}
COVERED = {CONTEXT: COMPLETED, "ci/sentinel": {"success"}}
# Commits per GraphQL status lookup.
BATCH = 100
NIGHTLY_HOURS = 30
CADENCE_HOURS = 2
DESCRIPTION = 140


def run(*command):
    return subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def completed(repo, shas, contexts):
    """The SHAs among SHAS carrying any of CONTEXTS ({context: states}) in a counted state, in one
    GraphQL request."""
    owner, name = repo.split("/")
    aliases = dict(zip((f"s{index}" for index in range(len(contexts))), contexts))
    wanted = " ".join(f'{alias}: context(name: "{context}") {{ state }}' for alias, context in aliases.items())
    fields = " ".join(f'c{i}: object(oid: "{sha}") {{ ... on Commit {{ oid status {{ {wanted} }} }} }}'
                      for i, sha in enumerate(shas))
    query = f'query {{ repository(owner: "{owner}", name: "{name}") {{ {fields} }} }}'
    found = json.loads(run("gh", "api", "graphql", "-f", f"query={query}"))["data"]["repository"]
    return {commit["oid"] for commit in found.values() if commit and any(
        (((commit.get("status") or {}).get(alias) or {}).get("state") or "").lower() in contexts[context]
        for alias, context in aliases.items())}


def tested(repo, head, contexts=TIER_M):
    """The newest first-parent ancestor-or-self of HEAD that CONTEXTS count as tested, or None."""
    shas = run("git", "rev-list", "--first-parent", head).split()
    for start in range(0, len(shas), BATCH):
        batch = shas[start:start + BATCH]
        done = completed(repo, batch, contexts)
        for sha in batch:
            if sha in done:
                return sha
    return None


def newest_nightly(repo):
    """(sha, posted) of the newest ci/nightly status on a linux-full main run, or None."""
    shas = run("gh", "api", f"repos/{repo}/actions/workflows/linux-full.yml/runs?branch=main&per_page=30",
               "--jq", ".workflow_runs[].head_sha").split()
    for sha in dict.fromkeys(shas):
        statuses = json.loads(run("gh", "api", f"repos/{repo}/commits/{sha}/statuses?per_page=100"))
        posted = [s["created_at"] for s in statuses if s["context"] == "ci/nightly"]
        if posted:
            return sha, datetime.fromisoformat(max(posted).replace("Z", "+00:00"))
    return None


def cadence_problems(repo, head, now):
    problems = []
    nightly = newest_nightly(repo)
    if nightly is None:
        problems.append("no ci/nightly on any Linux full main run")
    elif (hours := (now - nightly[1]).total_seconds() / 3600) > NIGHTLY_HOURS:
        problems.append(f"newest ci/nightly ({nightly[0][:12]}) is {hours:.0f} h old, over {NIGHTLY_HOURS} h")
    base = tested(repo, head, COVERED)
    if base is None:
        problems.append(f"no first-parent ancestor of {head[:12]} carries a completed {CONTEXT} or successful ci/sentinel")
        return problems
    untested = run("git", "rev-list", "--first-parent", "--reverse", f"{base}..{head}").split()
    if untested:
        landed = datetime.fromtimestamp(int(run("git", "show", "-s", "--format=%ct", untested[0])), timezone.utc)
        if (hours := (now - landed).total_seconds() / 3600) > CADENCE_HOURS:
            problems.append(f"{untested[0][:12]} landed {hours:.1f} h ago untested, as is every descendant "
                            f"(newest tested {base[:12]}, {len(untested)} untested)")
    return problems


def watchdog(repo, head):
    """Post ci/watchdog on HEAD: red when tier N or tier M has stopped covering main."""
    try:
        problems = cadence_problems(repo, head, datetime.now(timezone.utc))
        state = "failure" if problems else "success"
        description = "; ".join(problems) if problems else \
            f"ci/nightly within {NIGHTLY_HOURS} h; every main commit over {CADENCE_HOURS} h old is tested"
    except (subprocess.CalledProcessError, KeyError, ValueError) as error:
        problems = [f"could not read the statuses: {error}"]
        state, description = "error", problems[0]
    print("\n".join(["## ci/watchdog", ""] + [f"- {line}" for line in problems or [description]]))
    if len(description) > DESCRIPTION:
        description = description[:DESCRIPTION - 1] + "…"
    run("gh", "api", f"repos/{repo}/statuses/{head}", "-f", "context=ci/watchdog", "-f", f"state={state}",
        "-f", f"description={description}", "-f", f"target_url={os.environ['RUN_URL']}")


def load_baseline(path=BASELINE):
    data = tomllib.loads(Path(path).read_text())
    reds = data["reds"]
    for label, entry in reds.items():
        missing = {"ticket", "owner", "first_red"} - entry.keys()
        if missing or not all(isinstance(entry[key], str) and entry[key] for key in ("ticket", "owner", "first_red")):
            raise ValueError(f"known red {label} needs a ticket, owner and first_red")
    return reds, data["areas"]


def owner_area(label, areas):
    matches = [prefix for prefix in areas if label.startswith(prefix)]
    return areas[max(matches, key=len)] if matches else "unowned (Verification triage)"


def evaluate(failing, baseline, areas, window, context=CONTEXT):
    """(state, description, summary lines) for the failing labels."""
    reds = sorted(failing)
    new = [label for label in reds if label not in baseline]
    known = [label for label in reds if label in baseline]
    if new:
        first = new[0]
        description = (f"{len(new)} new red: {first} ({owner_area(first, areas)}) in {window}"
                       + (f" +{len(new) - 1} more" if len(new) > 1 else ""))
        state = "failure"
    else:
        description = f"green, {len(known)} of {len(baseline)} known failures observed" if baseline else "green"
        state = "success"
    lines = [f"## {context}: {state} ({window})", ""]
    if new:
        lines += ["### New reds", "", "| label | owner area |", "|---|---|"]
        lines += [f"| `{label}` | {owner_area(label, areas)} |" for label in new] + [""]
    lines += [f"### Known reds that ran red ({len(known)})", "", "| label | owner | ticket | first red |", "|---|---|---|---|"]
    lines += [f"| `{label}` | {baseline[label]['owner']} | {baseline[label]['ticket']} | `{baseline[label]['first_red'][:12]}` |"
              for label in known]
    return state, description[:DESCRIPTION], lines


def read_law_labels(path):
    """The law board's red labels in its `--labels` list at PATH, or None when it is missing or malformed."""
    try:
        labels = json.loads(Path(path).read_text())
    except (OSError, ValueError):
        return None
    if isinstance(labels, list) and all(isinstance(label, str) and label.startswith("law:") for label in labels):
        return set(labels)
    return None


def read_law_board(reports, parts):
    """The union of the law board's PARTS label lists under REPORTS, with BOARD_INFRA when a part's list
    is missing or malformed or when no part completed a test body; None when the tier has no board."""
    if not parts:
        return None
    labels, bodies = set(), 0
    for part in range(1, parts + 1):
        directory = Path(reports) / f"{LAW_PART}-{part}"
        found = read_law_labels(directory / LAW_LABELS)
        if found is None:
            labels.add(BOARD_INFRA)
            continue
        labels |= found
        try:
            count = json.loads((directory / LAW_BODIES).read_text())
        except (OSError, ValueError):
            count = None
        if not isinstance(count, int) or isinstance(count, bool) or count < 0:
            labels.add(BOARD_INFRA)
            continue
        bodies += count
    if not bodies:
        labels.add(BOARD_INFRA)
    return labels


def outcomes(needs, laws=None):
    """Failing labels and explicit job/gate passes. The law board reports failures only."""
    failing, passed = set(), set()
    for job, need in needs.items():
        if job == LAW_BOARD:
            failing |= {BOARD_INFRA} if laws is None or (need["result"] != "success" and not laws) else laws
            continue
        if need["result"] == "success":
            passed.add(f"job:{job}")
        if job == "plan":
            if need["result"] != "success":
                failing.add("job:plan")
            continue
        gates = json.loads(need.get("outputs", {}).get("gates") or "{}")
        passed.update(f"gate:{gate}" for gate, outcome in gates.items() if outcome == "success")
        failed = {f"gate:{gate}" for gate, outcome in gates.items() if outcome in ("failure", "cancelled")}
        failing |= failed
        if need["result"] in ("failure", "cancelled") and not failed:
            failing.add(f"job:{job}")
    return failing, passed


def status(context, reports, out):
    needs = json.loads(os.environ["NEEDS"])
    baseline, areas = load_baseline()
    if os.environ.get("STRICT") == "true":
        baseline = {}
    laws = read_law_board(reports, int(os.environ.get("LAW_PARTS") or 0))
    failing, passed_jobs = outcomes(needs, laws)
    window = re.sub(r"\b([0-9a-f]{12})[0-9a-f]{28}\b", r"\1", os.environ["WINDOW"])
    state, description, lines = evaluate(failing, baseline, areas, window, context)
    remaining = baseline.keys() - failing
    passed = remaining & passed_jobs
    for title, labels in (("Explicit passes", passed), ("No verdict", remaining - passed)):
        if labels:
            lines += ["", f"### Known reds · {title} ({len(labels)})", ""]
            lines += [f"- `{label}`" for label in sorted(labels)]
    Path(out).write_text(json.dumps({"state": state, "description": description}) + "\n")
    print("\n".join(lines))


def main(argv):
    command, *rest = argv
    if command == "tested":
        base = tested(*rest)
        if base is None:
            raise SystemExit(f"tier-m: no first-parent ancestor of {rest[1][:12]} carries a completed {CONTEXT}")
        print(base)
    elif command == "watchdog":
        watchdog(*rest)
    elif command == "status":
        status(*rest)
    else:
        raise SystemExit(f"tiers: unknown command {command}")


if __name__ == "__main__":
    main(sys.argv[1:])
