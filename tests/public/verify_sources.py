"""Verify the public source files and reduce them to numeric evidence only."""
import argparse
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).parent
BUCKET = "https://swe-bench-submissions.s3.amazonaws.com/bash-only"


def reduce_run(run, issue, trace_bytes, report_bytes):
    trace = json.loads(trace_bytes)
    report = json.loads(report_bytes)
    calls = [m for m in trace["messages"] if m.get("object") == "response"]
    count = trace["info"]["model_stats"]["api_calls"]
    models = {c["model"] for c in calls}
    if (trace["instance_id"] != issue or trace["info"]["exit_status"] != "Submitted"
            or len(calls) != count or len({c["id"] for c in calls}) != count
            or len(models) != 1 or type(report["resolved"]) is not bool):
        raise ValueError(f"{issue} has incomplete or ambiguous evidence")

    rows = []
    for call in calls:
        usage = call["usage"]
        if call["status"] != "completed":
            raise ValueError(f"{issue} includes an unfinished call")
        rows.append([
            call["created_at"], call["completed_at"],
            usage["input_tokens"], usage["output_tokens"],
            usage["input_tokens_details"]["cached_tokens"],
            usage["output_tokens_details"]["reasoning_tokens"],
            usage["total_tokens"],
        ])
    return {
        "run": run, "issue": issue, "model": models.pop(),
        "trace_sha256": hashlib.sha256(trace_bytes).hexdigest(),
        "report_sha256": hashlib.sha256(report_bytes).hexdigest(),
        "resolved": report["resolved"], "calls": count, "requests": rows,
    }


def download(path):
    # Fetch public data only. No shell, redirects, cookies or credentials.
    return subprocess.check_output([
        "curl", "-q", "--fail", "--silent", "--show-error", "--max-time", "30",
        "--max-filesize", "3000000", f"{BUCKET}/{path}",
    ])


def check_brief(binary, trace):
    """Treat the public issue as data. Only the local deterministic helper runs."""
    messages = json.loads(trace)["messages"]
    original = next(m["content"] for m in messages if m.get("role") == "user")
    start = original.index("<pr_description>") + len("<pr_description>")
    issue = original[start:original.index("</pr_description>", start)].strip()

    def suggest(text):
        output = subprocess.check_output(
            [binary, "suggest", "--json"], input=text, text=True, timeout=10
        )
        return json.loads(output)["candidate"]

    first = suggest(issue)
    if not first.startswith(issue) or suggest(first) != first:
        raise ValueError("The helper dropped the original or repeated advice")


def verify(binary=None):
    for expected in json.loads((ROOT / "runs.json").read_text()):
        run, issue = expected["run"], expected["issue"]
        trace = download(f"{run}/trajs/{issue}/{issue}.traj.json")
        report = download(f"{run}/logs/{issue}/report.json")
        if reduce_run(run, issue, trace, report) != expected:
            raise ValueError(f"Upstream data changed for {run}/{issue}")
        if binary:
            check_brief(binary, trace)
        print(f"Verified {run}/{issue}")


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--leanhop", type=Path, help="also check the built local prompt helper")
    verify(args.parse_args().leanhop)
