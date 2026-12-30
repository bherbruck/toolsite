# Require contribution acceptance on main

GitHub reads the workflow automatically. It applies the branch rule only after a repository administrator enables it.

1. Download [contribution-license.json](contribution-license.json). In [Settings → Rules → Rulesets](https://github.com/bherbruck/toolsite/settings/rules), choose **New ruleset → Import a ruleset**.
2. Verify that the target is `main`, enforcement is **Active**, and **Toolsite contribution license** is a required status check from **GitHub Actions**.
3. Confirm **Repository admin** is in the bypass list with **Always allow**. Add it if the import omits it. Save the rule.

The bypass also permits administrators to merge a PR with a failed check. Review the receipt before merging human contributions. Automated dependency updates require a separate licensing review.

To recheck an older pull request after enabling the workflow, open [Contribution license](https://github.com/bherbruck/toolsite/actions/workflows/contribution-license.yml), select **Run workflow** on `main` and enter the pull request number. A manual run can verify a receipt but cannot grant consent.

When revising the terms, increment the version in [CONTRIBUTING.md](../../CONTRIBUTING.md) and in the first line of the [pull request template](../pull_request_template.md). Run `python3 -B .github/scripts/test_contribution_license.py` from the repository root. Recheck open PRs after publishing the change. Keep the public receipts with the PRs and archive them separately if you need independent retention.
