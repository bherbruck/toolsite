import json
import os
import unittest
from unittest.mock import patch

import contribution_license as cla


class AgreementTest(unittest.TestCase):
    def setUp(self):
        self.checked = cla.CHECKBOX.replace("[ ]", "[x]", 1)
        self.pr = {
            "id": 21, "number": 7, "state": "open", "user": {"id": 10, "login": "alex", "type": "User"},
            "body": self.checked, "created_at": "2026-01-01T12:00:00Z", "updated_at": "2026-01-02T12:00:00Z",
            "head": {"sha": "head-sha"}, "base": {"ref": "main"},
        }
        self.opened = {"action": "opened", "pull_request": self.pr, "sender": {"id": 10}}
        self.comments = []
        self.statuses = []

    def api(self, path, payload=None, **kwargs):
        if path == "pulls/7":
            return self.pr
        if path == "issues/7/comments?per_page=100":
            return self.comments
        if path == "issues/7/comments":
            self.comments.append({"user": {"id": 41898282}, "body": payload["body"],
                                  "created_at": "t1", "updated_at": "t1"})
            return
        self.assertEqual(path, "statuses/head-sha")
        self.statuses.append(payload["state"])

    def verify(self, event):
        with patch.object(cla, "api", self.api):
            return cla.verify(self.pr, event, "terms-sha", "run-url")[0]

    def test_template_and_required_status_match_the_workflow(self):
        version = cla.TERMS.strip().splitlines()[0].strip("*").lower()
        self.assertIn(f"({version})", cla.CHECKBOX)
        rule = json.loads(cla.Path(".github/rulesets/contribution-license.json").read_text())
        checks = rule["rules"][0]["parameters"]["required_status_checks"]
        self.assertEqual(checks, [{"context": cla.CONTEXT, "integration_id": 15368}])
        self.assertEqual(rule["conditions"]["ref_name"]["include"], ["refs/heads/main"])

    def test_checkbox_is_exact_visible_and_versioned(self):
        self.assertTrue(cla.checked(self.checked.replace("[x]", "[X]") + "\r\nmore"))
        for text in (None, cla.CHECKBOX, "    " + self.checked, "text\n" + self.checked,
                     "<!--\n" + self.checked, "```\n" + self.checked, self.checked + " except...",
                     self.checked.replace("version ", "other version ")):
            self.assertFalse(cla.checked(text))

    def test_author_edit_must_actually_check_the_box(self):
        edited = {**self.opened, "action": "edited", "changes": {"body": {"from": cla.CHECKBOX}}}
        self.assertFalse(self.verify({**edited, "sender": {"id": 20}}))
        self.assertFalse(self.verify({**edited, "changes": {"body": {"from": self.checked}}}))
        self.assertFalse(self.verify({**edited, "action": "synchronize"}))
        self.assertFalse(self.verify({**edited, "changes": {}}))
        self.assertTrue(self.verify(edited))
        self.assertIn(self.pr["updated_at"], self.comments[0]["body"])

    def test_receipt_is_bound_to_author_pr_and_terms(self):
        self.assertTrue(self.verify(self.opened))
        receipt = self.comments[0]
        for expected in ("terms-sha/CONTRIBUTING.md", "head-sha", "alex", self.pr["created_at"]):
            self.assertIn(expected, receipt["body"])
        self.pr["head"]["sha"] = "next-head"
        self.assertTrue(self.verify({}))
        self.assertEqual(len(self.comments), 1)
        self.pr["body"] = cla.CHECKBOX
        self.assertFalse(self.verify({}))
        self.pr["body"] = self.checked
        with patch.object(cla, "DIGEST", "changed"):
            self.assertFalse(self.verify({}))
        self.pr["id"] += 1
        self.assertFalse(self.verify({}))
        self.pr["id"] -= 1
        self.pr["user"]["id"] += 1
        self.assertFalse(self.verify({}))

    def test_bot_or_copied_receipt_is_not_assent(self):
        self.pr["user"]["type"] = "Bot"
        self.assertFalse(self.verify(self.opened))
        self.pr["user"]["type"] = "User"
        self.assertTrue(self.verify(self.opened))
        self.comments[0]["user"]["id"] = 10
        self.assertFalse(self.verify({}))
        self.comments[0]["user"]["id"] = 41898282
        self.comments[0]["updated_at"] = "t2"
        self.assertFalse(self.verify({}))

    def test_status_on_current_head_and_manual_recheck(self):
        env = {"GITHUB_SHA": "base", "GITHUB_EVENT_PATH": "event", "GITHUB_RUN_ID": "123"}
        with patch.dict(os.environ, env), patch.object(cla, "api", self.api):
            with patch.object(cla.Path, "read_text", return_value=json.dumps({"inputs": {"pr": "7"}})):
                with self.assertRaises(SystemExit):
                    cla.main()
            with patch.object(cla.Path, "read_text", return_value=json.dumps(dict(self.opened, number=7))):
                cla.main()
        self.assertEqual(self.statuses, ["pending", "failure", "pending", "success"])


if __name__ == "__main__":
    unittest.main()
