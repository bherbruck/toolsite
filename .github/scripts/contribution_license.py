"""Check the PR author's assent using trusted base files and GitHub event data."""
import hashlib
import json
import os
from pathlib import Path
import subprocess

REPO = "bherbruck/toolsite"
CONTEXT = "Toolsite contribution license"
CHECKBOX = Path(".github/pull_request_template.md").read_text().splitlines()[0]
TERMS = Path("CONTRIBUTING.md").read_text().split("## Contribution licensing\n", 1)[1].split("\n## ", 1)[0]
DIGEST = hashlib.sha256(TERMS.strip().encode()).hexdigest()


def api(path, payload=None, *, pages=False):
    cmd = ["gh", "api", f"repos/{REPO}/{path}"]
    if pages:
        cmd += ["--paginate", "--jq", ".[] | @json"]
    if payload:
        cmd += ["--method", "POST", "--input", "-"]
    raw = subprocess.check_output(cmd, input=json.dumps(payload).encode() if payload else None)
    if pages:
        return [json.loads(line) for line in raw.splitlines()]
    return json.loads(raw)


def checked(body):
    # Only accept the visible first line, never a quote, example or HTML comment.
    first = (body or "").lstrip("\r\n").partition("\n")[0].rstrip()
    return first in (CHECKBOX.replace("[ ]", "[x]", 1), CHECKBOX.replace("[ ]", "[X]", 1))


def author_accepted(event, pr):
    snapshot = event.get("pull_request", {})
    if (event.get("sender", {}).get("id") != pr["user"]["id"]
            or snapshot.get("id") != pr["id"] or not checked(snapshot.get("body"))):
        return False
    if event.get("action") == "opened":
        return True
    change = event.get("changes", {}).get("body", {})
    return event.get("action") == "edited" and "from" in change and not checked(change["from"])


def verify(pr, event, base, run):
    user = pr["user"]
    if user["type"] != "User":
        return False, "Automated PRs cannot grant rights. A maintainer must review the licensing."
    if not checked(pr["body"]):
        return False, "Check the contribution license box at the top of the PR description."

    marker = f"<!-- toolsite-cla {pr['id']} {user['id']} {DIGEST} -->"
    comments = f"issues/{pr['number']}/comments"
    for comment in api(f"{comments}?per_page=100", pages=True):
        if (comment["user"]["id"] == 41898282  # github-actions[bot]
                and comment["body"].startswith(marker + "\n")
                and comment["created_at"] == comment["updated_at"]):
            break
    else:
        if not author_accepted(event, pr):
            return False, "PR author must uncheck, save, then check the contribution license box."
        snapshot = event["pull_request"]
        terms = f"https://github.com/{REPO}/blob/{base}/CONTRIBUTING.md#contribution-licensing"
        when = snapshot["created_at"] if event["action"] == "opened" else snapshot["updated_at"]
        api(comments, {"body": (
            f"{marker}\n**Contribution license accepted**\n\n"
            f"GitHub user `{user['login']}` (account {user['id']}) checked the box on "
            f"PR #{pr['number']} at {when}.\n\n"
            f"> {CHECKBOX[6:]}\n\n"
            f"[Terms at acceptance]({terms}) · Commit `{snapshot['head']['sha']}` · "
            f"[Verification run]({run})"
        )})
    return True, "The PR author accepted the contribution licensing terms."


def main():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    number = int(event.get("number") or event["inputs"]["pr"])
    pr = api(f"pulls/{number}")
    if pr["state"] != "open" or pr["base"]["ref"] != "main":
        raise SystemExit("Only open PRs targeting main can be checked.")
    run = f"https://github.com/{REPO}/actions/runs/{os.environ['GITHUB_RUN_ID']}"
    status = f"statuses/{pr['head']['sha']}"

    def report(state, description):
        api(status, dict(state=state, description=description, context=CONTEXT, target_url=run))

    # pull_request_target runs on the base. Report on the actual PR commit.
    report("pending", "Checking the contribution license.")
    accepted, reason = verify(pr, event, os.environ["GITHUB_SHA"], run)
    report("success" if accepted else "failure", reason)
    if not accepted:
        raise SystemExit(reason)
    print(reason)


if __name__ == "__main__":
    main()
