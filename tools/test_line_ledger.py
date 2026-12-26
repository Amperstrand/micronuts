"""The line ledger's judgements, on fixtures: no GitHub, no files to read.

Ported from Amperstrand/specter-diy, test/tests_native/test_line_ledger.py at
3767a1f (2026-12-26). Run: python3 tools/test_line_ledger.py
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import line_ledger  # noqa: E402


def line(branch, role, **more):
    entry = {"branch": branch, "role": role, "note": ""}
    entry.update(more)
    return entry


def registry(*lines, **more):
    return dict({"repo": "owner/repo", "lines": list(lines), "decisions": []}, **more)


def pr(number, head, base, **more):
    return dict({"number": number, "headRefName": head, "baseRefName": base,
                 "title": "pull request %d" % number, "statusCheckRollup": []}, **more)


def tip(sha="0123456789"):
    return {"sha": sha, "date": "2026-12-25T10:00:00Z"}


def check(status, conclusion=None):
    return {"name": "tests", "status": status, "conclusion": conclusion}


class ResolveLine(unittest.TestCase):
    def setUp(self):
        self.by_branch = {"main": line("main", "base")}
        self.head_to_pr = {"topic/a": pr(1, "topic/a", "main"),
                           "topic/b": pr(2, "topic/b", "topic/a"),
                           "topic/c": pr(3, "topic/c", "topic/b")}

    def test_the_base_branch_is_a_line(self):
        self.assertEqual(line_ledger.resolve_line("main", self.by_branch, self.head_to_pr), "main")

    def test_follows_the_pull_requests_whose_heads_are_the_bases(self):
        self.assertEqual(line_ledger.resolve_line("topic/c", self.by_branch, self.head_to_pr), "main")

    def test_a_chain_that_ends_nowhere_is_no_line(self):
        self.assertIsNone(line_ledger.resolve_line("elsewhere", self.by_branch, self.head_to_pr))

    def test_a_cycle_is_no_line(self):
        head_to_pr = {"x": pr(1, "x", "y"), "y": pr(2, "y", "x")}
        self.assertIsNone(line_ledger.resolve_line("x", self.by_branch, head_to_pr))


class RegistryProblems(unittest.TestCase):
    def test_a_right_registry_has_none(self):
        reg = registry(line("main", "base"), line("old", "superseded", superseded_by="main"),
                       line("older", "frozen"),
                       decisions=[{"id": "D1", "state": "decided", "decided": "2026-12-25",
                                   "question": "which?", "answer": "main"}])
        self.assertEqual(line_ledger.registry_problems(reg, {"topic/a": {"role": "topic", "about": "x"}}), [])

    def test_exactly_one_base(self):
        self.assertTrue(line_ledger.registry_problems(registry(), {}))
        self.assertTrue(line_ledger.registry_problems(registry(line("a", "base"), line("b", "base")), {}))

    def test_a_line_is_named_once(self):
        problems = line_ledger.registry_problems(registry(line("a", "base"), line("a", "legacy")), {})
        self.assertEqual(len([p for p in problems if "twice" in p]), 1)

    def test_roles_are_spelled(self):
        problems = line_ledger.registry_problems(registry(line("a", "base"), line("b", "side")), {})
        self.assertTrue(any("role 'side'" in p for p in problems))
        problems = line_ledger.registry_problems(registry(line("a", "base")),
                                                 {"topic/a": {"role": "thing", "about": "x"}})
        self.assertTrue(any("role 'thing'" in p for p in problems))

    def test_a_superseded_line_says_by_what(self):
        problems = line_ledger.registry_problems(
            registry(line("a", "base"), line("b", "superseded", superseded_by="nowhere")), {})
        self.assertTrue(any("superseded_by" in p for p in problems))

    def test_a_registration_needs_an_about_and_a_registered_line(self):
        problems = line_ledger.registry_problems(
            registry(line("a", "base")),
            {"topic/a": {"role": "topic"}, "topic/b": {"role": "topic", "about": "x", "line": "ghost"}})
        self.assertTrue(any("topic/a.json has no about" in p for p in problems))
        self.assertTrue(any("names a line that is not registered: ghost" in p for p in problems))

    def test_a_decision_needs_a_question_and_a_state(self):
        problems = line_ledger.registry_problems(
            registry(line("a", "base"), decisions=[{"id": "D1", "state": "maybe", "question": "q"},
                                                  {"id": "D2", "state": "decided"},
                                                  {"id": "D3", "state": "decided", "question": "q"}]), {})
        self.assertTrue(any("D1" in p and "neither open nor decided" in p for p in problems))
        self.assertTrue(any("D2 has no question" in p for p in problems))
        self.assertTrue(any("D3 is decided without an answer" in p for p in problems))


class Collect(unittest.TestCase):
    def setUp(self):
        self.reg = registry(line("main", "base"), line("old", "frozen"), line("gone", "superseded", superseded_by="main"),
                            line("older", "legacy"))
        self.tips = {"main": tip(), "old": tip(), "gone": tip(), "older": None}
        self.registrations = {"topic/a": {"role": "topic", "about": "a"},
                              "topic/c": {"role": "fix", "about": "c"},
                              "promote/old": {"role": "promotion", "about": "p", "line": "old"},
                              "old": {"role": "legacy", "about": "l"}}

    def test_every_open_pull_request_gets_a_row_with_its_line(self):
        prs = [pr(1, "topic/a", "main"), pr(2, "topic/b", "topic/a"), pr(3, "topic/c", "gone"),
               pr(4, "promote/old", "target"), pr(5, "old", "older")]
        snap = line_ledger.collect(self.reg, self.registrations, prs, self.tips)
        rows = {r["number"]: r for r in snap["prs"]}
        self.assertEqual([r["number"] for r in snap["prs"]], [1, 2, 3, 4, 5])
        self.assertEqual((rows[1]["line"], rows[1]["role"]), ("main", "topic"))
        self.assertEqual((rows[2]["line"], rows[2]["registered"]), ("main", False))
        self.assertEqual((rows[3]["line"], rows[3]["line_role"]), ("gone", "superseded"))
        self.assertEqual((rows[4]["line"], rows[4]["role"]), ("old", "promotion"))
        self.assertEqual((rows[5]["line"], rows[5]["line_role"]), ("older", "legacy"))

    def test_the_flags(self):
        prs = [pr(1, "topic/a", "main"), pr(2, "topic/b", "topic/a"), pr(3, "topic/c", "gone"),
               pr(4, "promote/old", "target"), pr(5, "old", "older"), pr(6, "x", "nowhere")]
        flags = line_ledger.collect(self.reg, self.registrations, prs, self.tips)["flags"]
        self.assertEqual(flags["unregistered"], [2, 6])
        self.assertEqual(flags["no_line"], [6])
        self.assertEqual(flags["superseded_line"], [3])
        self.assertEqual(flags["parked"], [4, 5])
        self.assertEqual(flags["branch_missing"], ["older"])

    def test_a_registration_whose_pull_request_is_gone_is_stale(self):
        flags = line_ledger.collect(self.reg, self.registrations, [pr(1, "topic/a", "main")], self.tips)["flags"]
        self.assertEqual(flags["stale_registration"], ["old", "promote/old", "topic/c"])

    def test_each_line_counts_its_pull_requests_and_shows_its_tip(self):
        prs = [pr(1, "topic/a", "main"), pr(2, "topic/b", "topic/a"), pr(3, "topic/c", "gone")]
        lines = {l["branch"]: l for l in line_ledger.collect(self.reg, self.registrations, prs, self.tips)["lines"]}
        self.assertEqual(lines["main"]["open_prs"], 2)
        self.assertEqual(lines["gone"]["open_prs"], 1)
        self.assertEqual((lines["main"]["tip"], lines["main"]["tip_at"]), ("0123456", "2026-12-25"))
        self.assertEqual((lines["older"]["tip"], lines["older"]["tip_at"]), ("", ""))


class ChecksState(unittest.TestCase):
    def test_the_worst_check_says_the_state(self):
        self.assertEqual(line_ledger.checks_state([]), "none")
        self.assertEqual(line_ledger.checks_state([check("completed", "SUCCESS"), check("completed", "SKIPPED")]), "green")
        self.assertEqual(line_ledger.checks_state([check("completed", "SUCCESS"), check("in_progress")]), "pending")
        self.assertEqual(line_ledger.checks_state([check("completed", "SUCCESS"), check("completed", "FAILURE")]), "red")
        context = {"context": "ci/old", "state": "success"}
        self.assertEqual(line_ledger.checks_state([context]), "green")


class JudgeAndRender(unittest.TestCase):
    def setUp(self):
        reg = registry(line("main", "base"), line("gone", "superseded", superseded_by="main"),
                       decisions=[{"id": "D1", "state": "open", "question": "which?"}])
        self.registrations = {"topic/a": {"role": "topic", "about": "a"}, "topic/g": {"role": "topic", "about": "g"}}
        prs = [pr(1, "topic/a", "main"), pr(2, "topic/b", "main"), pr(3, "topic/g", "gone")]
        self.snap = line_ledger.collect(reg, self.registrations, prs, {"main": tip(), "gone": None})
        self.snap["read_at"] = "2026-12-25 10:00 UTC"

    def test_a_registered_pull_request_on_the_base_line_passes(self):
        self.assertEqual(line_ledger.judge(self.snap, None, None, "topic/a"), [])

    def test_an_unregistered_pull_request_is_told_what_to_add(self):
        problems = line_ledger.judge(self.snap, None, None, "topic/b")
        self.assertEqual(len(problems), 1)
        self.assertTrue("docs/coordination/prs/" in problems[0] and "#2" in problems[0])

    def test_a_pull_request_on_a_superseded_line_fails(self):
        problems = line_ledger.judge(self.snap, None, None, "topic/g")
        self.assertEqual(len(problems), 1)
        self.assertTrue("superseded line gone" in problems[0])

    def test_a_head_no_pull_request_has(self):
        self.assertTrue(line_ledger.judge(self.snap, None, None, "nothing/here"))

    def test_the_rendering_names_the_base_and_every_pull_request(self):
        text = line_ledger.render(self.snap)
        self.assertIn("The base line is `main`.", text)
        self.assertIn("| #2 | `topic/b` | `main` | `main` (base) | unregistered | none | pull request 2 |", text)
        self.assertIn("| D1 | open | which? |  |", text)
        self.assertIn("- **unregistered** (1): #2", text)
        self.assertIn("- **branch_missing** (1): `gone`", text)
        self.assertNotIn("stale_registration", text)


class LedgerOnly(unittest.TestCase):
    """A pull request that changes the ledger alone is registered by what it is."""

    def setUp(self):
        reg = registry(line("main", "base"), line("gone", "superseded", superseded_by="main"))
        prs = [
            pr(4, "topic/ledger-only", "main", files=[{"path": "docs/coordination/LEDGER.md"},
                                                      {"path": "docs/coordination/prs/x.json"}]),
            pr(5, "topic/ledger-and-code", "main", files=[{"path": "docs/coordination/LEDGER.md"},
                                                          {"path": "src/main.py"}]),
            pr(6, "topic/unknown-files", "main"),
            pr(7, "topic/ledger-on-gone", "gone", files=[{"path": "docs/coordination/README.md"}]),
        ]
        self.snap = line_ledger.collect(reg, {}, prs, {"main": tip(), "gone": None})
        self.snap["read_at"] = "2026-12-25 10:00 UTC"

    def test_it_needs_no_registration_file(self):
        self.assertEqual(line_ledger.judge(self.snap, None, None, "topic/ledger-only"), [])

    def test_a_pull_request_that_changes_anything_else_still_needs_one(self):
        problems = line_ledger.judge(self.snap, None, None, "topic/ledger-and-code")
        self.assertEqual(len(problems), 1)
        self.assertIn("#5", problems[0])
        self.assertIn("docs/coordination/prs/", problems[0])

    def test_files_unknown_is_not_a_pass(self):
        problems = line_ledger.judge(self.snap, None, None, "topic/unknown-files")
        self.assertEqual(len(problems), 1)
        self.assertIn("#6", problems[0])

    def test_the_line_it_stands_on_is_still_judged(self):
        problems = line_ledger.judge(self.snap, None, None, "topic/ledger-on-gone")
        self.assertEqual(len(problems), 1)
        self.assertIn("superseded line gone", problems[0])

    def test_the_rendering_says_what_it_is_and_flags_the_others(self):
        text = line_ledger.render(self.snap)
        self.assertIn("| #4 | `topic/ledger-only` | `main` | `main` (base) | ledger | none | "
                      "pull request 4 |", text)
        self.assertIn("- **unregistered** (2): #5, #6", text)

    def test_rendered_for_the_pull_request_itself_it_is_not_listed(self):
        after = line_ledger.after_landing(self.snap, "topic/ledger-only")
        self.assertEqual([r["number"] for r in after["prs"]], [5, 6, 7])
        self.assertEqual([(l["branch"], l["open_prs"]) for l in after["lines"]], [("main", 2), ("gone", 1)])
        self.assertEqual(line_ledger.render(after).count("| #4 |"), 0)
        self.assertIn("## Open pull requests (3)", line_ledger.render(after))
        self.assertEqual(line_ledger.render(self.snap).count("| #4 |"), 1, "the reading is not changed")

    def test_a_head_no_pull_request_has_changes_nothing(self):
        self.assertIs(line_ledger.after_landing(self.snap, "nothing/here"), self.snap)

    def test_a_flag_of_the_pull_request_goes_with_it(self):
        after = line_ledger.after_landing(self.snap, "topic/unknown-files")
        self.assertEqual(after["flags"]["unregistered"], [5])
        self.assertEqual(self.snap["flags"]["unregistered"], [5, 6])


if __name__ == "__main__":
    unittest.main()
