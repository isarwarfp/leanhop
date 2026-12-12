"""Verify the public source files and reduce them to numeric evidence only."""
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


def verify():
    for expected in json.loads((ROOT / "runs.json").read_text()):
        run, issue = expected["run"], expected["issue"]
        trace = download(f"{run}/trajs/{issue}/{issue}.traj.json")
        report = download(f"{run}/logs/{issue}/report.json")
        if reduce_run(run, issue, trace, report) != expected:
            raise ValueError(f"Upstream data changed for {run}/{issue}")
        print(f"Verified {run}/{issue}")


if __name__ == "__main__":
    verify()
