#!/usr/bin/env python3
"""Exercise source review through the installed command with an independent consumer."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

HIRSEL = Path(os.environ["HIRSEL_PREPARED_INSTALL"]).absolute() / "hirsel"


def snapshot(path):
    return {f.relative_to(path): (f.read_bytes(), f.stat().st_mode, f.stat().st_mtime_ns)
            for f in path.rglob("*") if f.is_file() and ".git" not in f.parts}


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def package(path, name="example.test/render", version="1.0.0", value=1, bonus=0):
    write(path / "hirsel.hcfg", f'''pkg_v1.Package(
    name: "{name}", version: "{version}", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("render.hirsel", "render"), ("bonus.hirsel", "render")],
    dependencies: [],
)
''')
    write(path / "render.hirsel", f"pub fn display(i: u64) -> u64 {{ i + {value}u64 + bonus() }}\n")
    write(path / "bonus.hirsel", f"fn bonus() -> u64 {{ {bonus}u64 }}\n")
    return path


def checks(path, predicate):
    write(path / "hirsel.hcfg", '''pkg_v1.Package(
    name: "local/consumer", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("main.hirsel", "main")], dependencies: [],
    tests: Some(Tests(sources: [("laws.hirsel", "main")], root_limit: None, grants: [], runs: [])),
)
''')
    write(path / "main.hirsel", "pub fn main() -> Result[(), Exit] { Ok(()) }\n")
    write(path / "laws.hirsel", f"@test\nfn required() -> Result[(), ()] {{ assert({predicate}); Ok(()) }}\n")
    return path


class SourceUpdates(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.env = dict(os.environ, HIRSEL_CACHE_DIR=str(self.root / "cache"), HIRSEL_NO_RESIDENT="1")
        self.before = package(self.root / "before")
        self.after = package(self.root / "after", version="1.1.0", bonus=1)
        self.consumer = checks(self.root / "checks", "subject.display(2u64) == 4u64")
        self.owner = self.root / "owner"

    def run_cli(self, cwd, *args, exit_code=0):
        proc = subprocess.run([HIRSEL, *args, "--json"], cwd=cwd, env=self.env,
                              capture_output=True, text=True)
        self.assertEqual(proc.returncode, exit_code, (args, proc.stderr, proc.stdout[:3000]))
        doc = json.loads(proc.stdout)
        self.assertEqual(doc["v"], 2)
        self.assertEqual(doc["exit"], exit_code)
        return doc["result"] if exit_code == 0 else doc["error"]["message"]

    def update(self, cwd, *args, **kwargs):
        result = self.run_cli(cwd, "update", *args, "--offline", **kwargs)
        if isinstance(result, dict) and "state" in result:
            self.assertEqual(result["schema"], "source-review-v1")
            self.assertIn(result["state"], ("plan", "editable", "checked", "unchecked", "accepted", "discarded"))
        return result

    def start(self):
        return self.update(self.root, "--customize", self.before, "--checks", self.consumer, "-o", self.owner)

    def trial(self, label, *extra, owner=None, incoming=None):
        directory = self.root / label
        report = self.update(owner or self.owner, "--incoming", incoming or self.after,
                             "--try", "-o", directory, *extra)
        rows = report["trials"]
        passed = sum(row["passed"] for row in rows)
        print(f"{label}  {passed}/{len(rows)} trial rows passed  {report['state']}")
        self.assertEqual(self.update(self.root, "--review", directory), report)
        return report

    def accept(self, report, *extra, exit_code=0, owner=None, incoming=None):
        return self.update(owner or self.owner, "--incoming", incoming or self.after,
                           "--draft", report["location"], "--accept", report["digest"],
                           *extra, exit_code=exit_code)

    def assert_checked(self, report):
        self.assertEqual(report["state"], "checked", str(report["trials"])[:5000])
        trial = report["trials"][report["proposed_trial"]]
        self.assertTrue(trial["passed"])
        self.assertEqual(trial["tests"]["result"]["result"]["tests"][0]["source"], "executed")

    def test_local_app_and_unmanaged_project(self):
        package(self.before, name="local/render")
        checks(self.consumer, "subject.main.display(2u64) == 4u64")
        write(self.before / "render.hirsel", (self.before / "render.hirsel").read_text()
              + "pub fn main() -> Result[(), Exit] { Ok(()) }\n")
        write(self.before / "hirsel.hcfg", (self.before / "hirsel.hcfg").read_text()
              .replace('"render")', '"main")'))
        initial = snapshot(self.before)
        self.update(self.before, "--plan")
        self.assertEqual(snapshot(self.before), initial)
        self.update(self.before)
        self.start()
        source = self.owner / "source"
        write(source / "bonus.hirsel", "fn bonus() -> u64 { 1u64 }\n")
        self.run_cli(self.owner, "test", "--all", "consumer", "--offline", "--rerun", "--backend", "direct")
        subprocess.run([HIRSEL, "build", "source", "--offline", "-o", self.root / "app"],
                       env=self.env, cwd=self.owner, check=True)
        self.assertTrue((self.root / "app").is_file())
        self.assertIn("identity", self.update(self.owner, "--incoming", self.after, "--plan", exit_code=2))

    def test_grants_missing_checks_and_stale_material(self):
        self.start()
        original = snapshot(self.owner)
        self.update(self.owner, "--incoming", self.root / "missing", "--plan", exit_code=2)
        link = self.after / "link"
        link.symlink_to(self.consumer / "laws.hirsel")
        self.update(self.owner, "--incoming", self.after, "--plan", exit_code=2)
        link.unlink()
        self.assertEqual(original, snapshot(self.owner))
        manifest = self.owner / "consumer/hirsel.hcfg"
        saved = manifest.read_text()
        write(manifest, saved.replace("grants: []", "grants: [Clock]"))
        self.assertIn("grant", self.update(self.owner, "--incoming", self.after, "--plan", exit_code=2))
        write(manifest, saved)
        write(self.owner / "consumer/laws.hirsel", "")
        empty = self.trial("empty")
        self.assertEqual(empty["state"], "unchecked")
        self.accept(empty, "-o", self.root / "denied", exit_code=2)
        self.assertFalse((self.root / "denied").exists())
        partial = self.trial("cancelled", "--budget", "1,0,0,1048576")
        self.assertTrue(partial["search_unfinished"])
        self.assertFalse(partial["checks_ran"])

    def test_two_individually_redundant_edits_cannot_both_retire(self):
        package(self.after, version="1.1.0")
        checks(self.consumer, "subject.display(0u64) >= 2u64")
        self.start()
        package(self.owner / "source", value=2, bonus=1)
        for file in ("bonus.hirsel", "render.hirsel"):
            draft = shutil.copytree(self.owner / "source", self.root / file)
            for name in (file, "hirsel.hcfg"):
                shutil.copyfile(self.after / name, draft / name)
            one = self.trial("without-" + file, "--draft", draft)
            self.assert_checked(one)
            self.assertEqual(one["removals"], [file])
        both = self.trial("both", "--draft", self.after)
        self.assertEqual(both["state"], "unchecked")
        self.accept(both, "--approve-removals", "-o", self.root / "neither", exit_code=2)
        self.assertFalse((self.root / "neither").exists())

    def test_one_sided_change_and_missing_observation(self):
        checks(self.consumer, "subject.display(2u64) > 0u64")
        write(self.consumer / "cases.json", '["subject.display(2u64)"]')
        self.start()
        package(self.owner / "source", value=2)
        package(self.after, version="1.1.0", value=1)
        original = (self.after / "render.hirsel").read_text()
        write(self.after / "render.hirsel", original.replace("1u64", "(1u64)"))
        local = self.trial("preserve")
        self.assert_checked(local)
        self.assertIsNone(local["example"])
        self.assertEqual(local["observations"][0]["policy"], "preserve_local")
        self.assertEqual(local["observations"][0]["proposed"], "4")
        package(self.owner / "source", value=1)
        package(self.after, version="1.1.0", value=3)
        supplier = self.trial("take-supplier")
        self.assert_checked(supplier)
        self.assertIsNone(supplier["example"])
        self.assertEqual(supplier["observations"][0]["policy"], "take_supplier")
        self.assertEqual(supplier["observations"][0]["proposed"], "5")
        write(self.owner / "consumer/cases.json", '["subject.unknown(2u64)"]')
        unavailable = self.trial("unknown", "--budget", "1,4,30,1048576")
        self.assertEqual(unavailable["example"]["policy"], "unknown")
        self.assertEqual(unavailable["state"], "unchecked")
        self.assertTrue(unavailable["trials"][0]["unavailable_observations"])

    def test_generated_inputs_deletion_and_exact_repair(self):
        write(self.before / "retired.txt", "unused")
        write(self.after / "retired.txt", "unused")
        self.start()
        (self.owner / "source/retired.txt").unlink()
        write(self.owner / "packages/notes", "owner bytes")
        self.assertIn("Generated", self.update(self.owner, "--incoming", self.after, "--plan", exit_code=2))
        (self.owner / "packages/notes").unlink()
        plan = self.update(self.owner, "--incoming", self.after, "--plan")
        self.assertIsNone(plan["local_changes"][0]["after"])
        draft = shutil.copytree(self.after, self.root / "agent")
        (draft / "retired.txt").unlink()
        write(draft / "customer.txt", "independent draft")
        report = self.trial("fixed", "--draft", draft, "--repair")
        self.assert_checked(report)
        self.assertEqual(report["changes"][0]["disposition"], "carried")
        self.assertFalse((Path(report["location"]) / "retired.txt").exists())
        write(self.after / "moved.txt", "concurrent edit")
        self.assertIn("stale", self.accept(report, "-o", self.root / "never", exit_code=2))
        (self.after / "moved.txt").unlink()
        proposal = self.root / "fixed/proposal.json"
        write(proposal, proposal.read_text() + " ")
        self.assertIn("stale", self.accept(report, "-o", self.root / "never", exit_code=2))
        self.assertFalse((self.root / "never").exists())

    def test_guest_free_plan_and_complete_inventory(self):
        self.start()
        source = self.owner / "source"
        (source / "render.hirsel").rename(source / "old.hirsel")
        write(source / "render.hirsel", "this source cannot compile\n")
        write(source / "logo.svg", "blue")
        (source / "bonus.hirsel").chmod(0o755)
        write(self.owner / "consumer/laws.hirsel", "not a valid test\n")
        before = snapshot(self.root)
        plan = self.update(self.owner, "--incoming", self.after, "--plan")
        self.assertFalse(plan["checks_ran"])
        self.assertEqual({row["path"] for row in plan["local_changes"]},
                         {"render.hirsel", "old.hirsel", "logo.svg", "bonus.hirsel"})
        self.assertEqual(plan["graphs"]["incoming"]["binding"]["kind"], "published")
        self.assertIn("retains private checks", self.update(self.owner, exit_code=2))
        self.assertEqual(snapshot(self.root), before)
        write(self.owner / "base/unknown", "changed")
        self.assertIn("incomplete", self.update(self.owner, "--plan", exit_code=2))

    def test_stock_first_harmful_carry_and_distribution(self):
        with (self.consumer / "laws.hirsel").open("a") as f:
            for n in (0, 1):
                f.write(f"@test\nfn offset_{n}() -> Result[(), ()] {{ assert(subject.display({n}u64) == {n+2}u64); Ok(()) }}\n")
        self.start()
        source = self.owner / "source"
        write(source / "render.hirsel", "pub fn display(i: u64) -> u64 { i + 2u64 + bonus() }\n")
        write(source / "logo.bin", "keep branding")
        write(source / "support.txt", "keep wording")
        write(self.owner / "consumer/private.txt", "private distributor fixture")
        original = snapshot(self.owner)
        report = self.trial("proposal")
        self.assert_checked(report)
        self.assertEqual(report["trials"][0]["roles"][0], "incoming")
        self.assertEqual([t["passed"] for t in report["trials"][:4]], [True, False, True, False])
        self.assertEqual(report["trials"][3]["tests"]["result"]["result"]["summary"]["failed"], 3)
        self.assertEqual(report["removals"], ["render.hirsel"])
        self.assertEqual({row["path"] for row in report["changes"] if row["disposition"] == "carried"},
                         {"logo.bin", "support.txt"})
        target = self.root / "accepted"
        self.assertIn("approve", self.accept(report, "-o", target, exit_code=2))
        self.assertFalse(target.exists())
        self.accept(report, "-o", target, "--approve-removals")
        self.assertEqual(snapshot(self.owner), original)
        self.assertEqual((target / "source/logo.bin").read_text(), "keep branding")
        self.assertEqual((target / "source/support.txt").read_text(), "keep wording")
        self.assertEqual((target / "source/bonus.hirsel").read_bytes(), (self.after / "bonus.hirsel").read_bytes())
        self.assertEqual(self.update(target, "--plan")["supplier"]["root"], report["incoming"]["root"])
        for release, directory in [(source, "dealer1"), (target / "source", "dealer2")]:
            tree = shutil.copytree(release, self.root / directory)
            manifest = tree / "hirsel.hcfg"
            write(manifest, manifest.read_text().replace("example.test/render", "dealer.test/render"))
            self.assertNotIn(b"private distributor fixture", b"".join(row[0] for row in snapshot(tree).values()))
        self.before, self.after = self.root / "dealer1", self.root / "dealer2"
        self.owner = self.root / "customer"
        write(self.consumer / "private.txt", "customer only")
        self.start()
        write(self.owner / "source/logo.bin", "customer branding")
        customer = self.trial("customer-review")
        self.assert_checked(customer)
        self.assertEqual(customer["supplier"]["id"], "dealer.test/render@1")
        self.assertEqual(customer["incoming"]["id"], "dealer.test/render@1")
        self.assertEqual((self.root / "customer-review/source/logo.bin").read_text(), "customer branding")
        self.accept(customer, "-o", self.root / "customer-next")
        self.assertEqual((self.root / "customer-next/consumer/private.txt").read_text(), "customer only")

    def test_choice_retained_example_and_later_unrelated_release(self):
        checks(self.consumer, "subject.display(2u64) > 0u64")
        with (self.consumer / "laws.hirsel").open("a") as f:
            f.write("@test\nfn shared() -> Result[(), ()] {\n"
                    "    let mut i = 0u64\n"
                    "    while i < 512u64 { assert(subject.display(i) > i); i = i + 1u64 }\n"
                    "    Ok(())\n}\n")
        write(self.consumer / "cases.json", json.dumps(["subject.display(200u64)", "subject.display(2u64)"]))
        self.start()
        package(self.owner / "source", value=2)
        package(self.after, version="1.1.0", value=3)
        choice = self.trial("choice")
        self.assert_checked(choice)
        example = choice["example"]
        self.assertEqual(example["input"], "subject.display(2u64)")
        self.assertEqual([example[k] for k in ("previous", "local", "incoming", "carry")], ["3", "4", "5", "4"])
        self.assertEqual(example["policy"], "choose")
        human = subprocess.check_output([HIRSEL, "update", "--review", self.root / "choice"],
                                        env=self.env, cwd=self.owner, text=True)
        for expected in [example["input"], choice["digest"], "Which answer", choice["candidate"]]:
            self.assertIn(expected, human)
        self.accept(choice, "-o", self.root / "chosen")
        self.assertEqual((self.root / "chosen/consumer/laws.hirsel").read_bytes(),
                         (self.owner / "consumer/laws.hirsel").read_bytes())
        write(self.owner / "consumer/laws.hirsel", (self.owner / "consumer/laws.hirsel").read_text()
              + "@test\nfn retained() -> Result[(), ()] { assert(subject.display(2u64) == 4u64); Ok(()) }\n")
        self.assertIn("stale", self.accept(choice, "-o", self.root / "stale", exit_code=2))
        saved = self.trial("saved")
        self.assert_checked(saved)
        self.assertFalse(saved["trials"][0]["passed"])
        self.assertIsNone(saved["example"])
        package(self.after, version="1.2.0", value=2)
        stock = self.trial("stock")
        self.assert_checked(stock)
        target = self.root / "back"
        self.accept(stock, "--approve-removals", "-o", target)
        self.assertIn("Published(", (target / "consumer/hirsel.hcfg").read_text())
        independent = self.root / "independent.hpkg"
        subprocess.run([HIRSEL, "pack", self.after, "-o", independent, "--offline"],
                       cwd=self.root, env=self.env, check=True)
        self.assertEqual(independent.read_bytes(), (target / "stock.hpkg").read_bytes())
        for excluded in [b"laws.hirsel", b"proposal.json", b".hirsel-origin.json", b"cases.json"]:
            self.assertNotIn(excluded, independent.read_bytes())
        self.assertEqual(self.update(target, "--plan")["local_changes"], [])
        self.run_cli(target, "test", "--all", "consumer", "--backend", "direct", "--frozen", "--rerun",
                     "--no-cache-write", "--package-store", target / "packages")
        package(self.after, version="1.3.0", value=1)
        regression = self.trial("regression", owner=target)
        self.assertEqual(regression["state"], "unchecked")
        self.assertEqual(regression["local_changes"], [])
        self.assertIn("unchecked", self.accept(regression, "-o", self.root / "blocked", owner=target, exit_code=2))
        package(self.after, version="1.4.0", value=2)
        benign = self.trial("unrelated", owner=target)
        self.assert_checked(benign)
        self.assertEqual(benign["candidate"], benign["incoming"]["root"])
        self.accept(benign, "-o", self.root / "next", owner=target)

    def test_partial_search_repair_tamper_and_discard(self):
        self.start()
        partial = self.trial("partial", "--budget", "1,4,30,1048576")
        self.assert_checked(partial)
        self.assertTrue(partial["search_unfinished"])
        write(self.root / "partial/source/extra", "agent change")
        self.assertIn("stale", self.accept(partial, "-o", self.root / "no", exit_code=2))
        repaired = self.trial("repaired", "--draft", self.root / "partial/source")
        self.assert_checked(repaired)
        self.assertNotEqual(partial["digest"], repaired["digest"])
        occupied = self.root / "busy"
        write(occupied / "keep", "owner")
        self.accept(repaired, "-o", occupied, exit_code=2)
        self.assertEqual((occupied / "keep").read_text(), "owner")
        self.accept(repaired, "-o", self.root / "retry")
        marker = self.root / "repaired/owner.txt"
        write(marker, "keep")
        self.update(self.root, "--review", self.root / "repaired", "--discard", repaired["digest"], exit_code=2)
        self.assertEqual(marker.read_text(), "keep")
        marker.unlink()
        discarded = self.update(self.root, "--review", self.root / "repaired", "--discard", repaired["digest"])
        self.assertEqual(discarded["state"], "discarded")
        self.assertFalse((self.root / "repaired").exists())
        self.assertTrue((self.root / "partial/source/extra").exists())


if __name__ == "__main__":
    unittest.main(verbosity=2)
