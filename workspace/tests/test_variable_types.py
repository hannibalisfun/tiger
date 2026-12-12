"""Persistent variable writes and comparisons through the shared CK3 runner."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from test_lookup import run, script


class VariableTypeTests(unittest.TestCase):
    def test_write_order(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            game, mod = root / "ck3", root / "mod"
            shutil.copytree(run.ROOT / "tests/files/ck3", game)
            (game / "launcher").mkdir()
            (game / "launcher/launcher-settings.json").write_text('{"rawVersion":"1.21.1.1"}')
            script(game, "game/events/witch_events.txt", "")
            script(mod, "common/scripted_effects/writes.txt", """
tiger_suppression = {
    if = {
        limit = { always = no }
        primary_spouse = { set_variable = $VAR$ }
    }
}
tiger_set = { set_variable = { name = $VAR$ value = flag:$VALUE$ } }
""")
            script(mod, "common/scripted_triggers/cases.txt", """
tiger_cases = {
    switch = {
        trigger = $PREDICATE$
        flag:first = { always = yes }
        flag:second = { always = no }
    }
}
""")
            for reverse, deterministic in ((False, False), (True, False), (False, True), (True, True)):
                with self.subTest(reverse=reverse, deterministic=deterministic):
                    writes = [
                        "set_variable = mixed",
                        "set_variable = { name = mixed value = flag:first }",
                        "tiger_suppression = { VAR = condition }",
                        "tiger_set = { VAR = condition VALUE = first }",
                    ]
                    reads = """
    if = {
        limit = {
            tiger_cases = { PREDICATE = var:mixed }
            tiger_cases = { PREDICATE = var:condition }
            switch = {
                trigger = global_var:condition
                flag:first = { always = yes } # bad switch case
            }
            var:mixed = flag:second
            var:count = var:mixed
            var:condition = flag:first
            var:condition = yes # bad bool read
            var:condition > 0 # bad numeric comparison
            var:condition = global_var:condition # bad cross-namespace comparison
            global_var:condition = flag:first # bad flag read
            var:copied = yes # bad copy read
            var:condition = var:copied
            var:random_location = 5
        }
        add_prestige = 1
    }
"""
                    if reverse:
                        writes.reverse()
                    writes.insert(1, reads)
                    writes.extend(["set_global_variable = condition",
                                   "set_variable = { name = count value = 5 }",
                                   "set_variable = { name = copied value = var:intermediate }",
                                   "set_variable = { name = intermediate value = var:condition }",
                                   "set_variable = { name = intermediate value = var:copied }"])
                    body = "on_death = { effect = {\n" + "\n".join(writes) + "\n} }\n"
                    script(mod, "common/on_action/test.txt", body)
                    command = [sys.executable, "-B", str(run.ROOT / "workspace/run.py"),
                               "--game", str(game), "--mod", str(mod), "--json"]
                    if deterministic:
                        command.append("--deterministic")
                    result = subprocess.run(command, capture_output=True, encoding="utf-8")
                    self.assertIn(result.returncode, (0, 1), result.stderr)
                    reports = [r for r in json.loads(result.stdout)["reports"] if r["key"] == "scopes"]
                    conflicts = [r for r in reports if "conflicting writes" in r["message"]]
                    self.assertEqual(len(conflicts), 1, reports)
                    conflict = conflicts[0]
                    self.assertIn("var:mixed", conflict["message"])
                    self.assertCountEqual(
                        [p["line"].strip() for p in conflict["locations"]],
                        [line for line in writes if line.startswith("set_variable = ") and "mixed" in line],
                    )
                    self.assertCountEqual(
                        [r["locations"][0]["line"].strip() for r in reports if r != conflict],
                        [line.strip() for line in reads.splitlines() if "# bad" in line],
                    )


if __name__ == "__main__":
    unittest.main()
