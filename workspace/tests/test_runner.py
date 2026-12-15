"""Runner regression tests. Build ck3-tiger in release mode before running this file."""

import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import run


class RunnerTests(unittest.TestCase):
    def test_missing_pod_parent(self):
        with tempfile.TemporaryDirectory() as folder:
            mod = Path(folder)
            descriptor = mod / "descriptor.mod"
            descriptor.write_text('name="Princes of Darkness"\n# dependencies={"Princes of Darkness"}')
            self.assertIsNone(run.missing_pod_parent(mod, []))
            descriptor.write_text('dependencies={\n "Development Princes of Darkness"\n}')
            self.assertIn("descriptor.mod", run.missing_pod_parent(mod, []))
            self.assertIsNone(run.missing_pod_parent(mod, [mod / "parent"]))
            descriptor.unlink()
            event = mod / "events/nested/test.txt"
            event.parent.mkdir(parents=True)
            event.write_text("# content_source = dlc_POD\n", encoding="utf-8-sig")
            self.assertIsNone(run.missing_pod_parent(mod, []))
            event.write_text("  content_source = dlc_POD\n", encoding="utf-8-sig")
            self.assertIn("dlc_POD", run.missing_pod_parent(mod, []))
            (mod / "dlc_metadata").mkdir()
            (mod / "dlc_metadata/pod.txt").write_text("dlc_POD = { }", encoding="utf-8-sig")
            self.assertIsNone(run.missing_pod_parent(mod, []))

    def test_copied_caller(self):
        origin = dict(path="events/test.txt", line="trigger_event = test.1", **{"from": "parent-0"})
        caller = dict(path="common/on_action/test.txt", line="100 = test.1", tag="triggered from here",
                      **{"from": "parent-0"})

        def identity(first, second):
            return run.report_identity(dict(severity="warning", confidence="strong", key="strict-scopes",
                                            message="scope missing", locations=[first, second]))

        original = identity(origin, caller)
        copied = {**caller, "from": "MOD"}
        self.assertEqual(original, identity(origin, copied))
        for change in ({"line": "50 = test.1"}, {"path": "other.txt"}, {"from": "CK3"}):
            self.assertNotEqual(original, identity(origin, {**copied, **change}))
        self.assertNotEqual(original, identity({**origin, "from": "MOD"}, copied))
        self.assertNotEqual(identity(origin, dict(caller, tag="here")), identity(origin, dict(copied, tag="here")))

    def test_json_boundaries(self):
        row = {"severity": "error", "confidence": "strong", "key": "if-else",
               "message": "x" * 80000, "locations": []}
        self.assertEqual(list(run.json_rows(io.StringIO(json.dumps([row, row])))), [row, row])
        for text in ("", "{}", "[", "[{},]", "[]{}", "[null]", '[{"severity":"typo"}]'):
            with self.subTest(text=text), self.assertRaises(ValueError):
                list(run.json_rows(io.StringIO(text)))

    def test_baseline(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            game = root / "CK3"
            shutil.copytree(run.ROOT / "tests/files/ck3", game)
            (game / "launcher").mkdir()
            (game / "launcher/launcher-settings.json").write_text('{"rawVersion":"1.21.0.3"}')
            (game / "game/events/witch_events.txt").write_text("", encoding="utf-8-sig")
            baseline = root / "original"
            mod = root / "edited"
            parent = root / "parent"
            parent.mkdir()
            baseline.mkdir()
            mod.mkdir()
            cache = root / "cache"
            command = [sys.executable, "-B", str(run.ROOT / "workspace/run.py"), "--game", str(game),
                       "--parent", str(parent), "--mod", str(mod), "--baseline", str(baseline),
                       "--cache-dir", str(cache), "--json"]

            def scan(*extra):
                result = subprocess.run([*command, *extra], capture_output=True, encoding="utf-8")
                self.assertIn(result.returncode, (0, 1), result.stderr)
                return result.returncode, json.loads(result.stdout)

            code, first = scan()
            self.assertEqual((code, first["metadata"]["cache"], first["reports"]), (0, "miss", []))
            self.assertEqual([entry["label"] for entry in first["metadata"]["input_revisions"]],
                             ["Clausewitz", "Jomini", "CK3", "parent-0", "MOD", "baseline"])
            relative = Path("common/on_action/test-trigger-chains.txt")
            (mod / relative).parent.mkdir(parents=True)
            shutil.copyfile(run.ROOT / "tests/files/mod1" / relative, mod / relative)
            code, edited = scan()
            self.assertEqual((code, edited["metadata"]["cache"]), (1, "hit"))
            self.assertEqual(sum(r["key"] == "if-else" for r in edited["reports"]), 2)
            (baseline / relative).parent.mkdir(parents=True)
            shutil.copyfile(mod / relative, baseline / relative)
            code, updated = scan()
            self.assertEqual((code, updated["metadata"]["cache"], updated["reports"]), (0, "miss", []))
            (parent / "descriptor.mod").write_text('name="Parent"')
            self.assertEqual(scan()[1]["metadata"]["cache"], "miss")
            # Removing a trigger in the candidate breaks a caller in the unchanged parent.
            parent_caller = parent / "common/on_action/parent.txt"
            parent_caller.parent.mkdir(parents=True)
            parent_caller.write_text("on_death = { trigger = { tiger_available = yes } }",
                                     encoding="utf-8-sig")
            definition = baseline / "common/scripted_triggers/test.txt"
            definition.parent.mkdir(parents=True)
            definition.write_text("tiger_available = { always = yes }", encoding="utf-8-sig")
            code, full = scan()
            self.assertEqual(code, 1)
            self.assertTrue(any(r["locations"][0]["from"] == "parent-0" and "tiger_available" in r["message"]
                                for r in full["reports"]), full["reports"])
            code, focused = scan("--mod-only")
            self.assertFalse(focused["metadata"]["show_parents"])
            self.assertEqual((code, focused["reports"]), (0, []))
            self.assertEqual(scan("--show-parents")[1]["reports"], full["reports"])
            (game / "game/events/witch_events.txt").unlink()
            self.assertEqual(subprocess.run(command, capture_output=True).returncode, 2)


if __name__ == "__main__":
    unittest.main()
