#!/usr/bin/env python3
"""Submit and track a runtime directive as a single benchmark task.

Exit codes:
  0   completed
  2   blocked/failed
  124 timeout
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any


COMPLETED_STATUSES = {
    "done",
    "completed",
    "complete",
    "compound",
    "archived",
    "cycle_end",
    "cycle_ended",
    "cycle_completed",
    "cycle_complete",
    "cycle_done",
    "cycleend",
    "cyclecompleted",
    "cyclecomplete",
    "cycledone",
    "cycle_end_approved",
    "cycle_end_approval_completed",
    "cycle_end_approval_complete",
    "cycle_end_approval_done",
    "cycle_end_final_approved",
    "cycle_end_final_approval_completed",
    "cycle_end_final_approval_complete",
    "cycle_end_final_approval_done",
    "cycle_end_user_approved",
    "cycle_end_approved_by_user",
    "cycle_end_user_final_approved",
    "user_approved_cycle_end",
    "user_final_approved_cycle_end",
    "approved_cycle_end",
    "approvedcycleend",
    "cycleendapproved",
    "cycleapproved",
    "completed_cycle",
    "completedcycle",
    "done_cycle",
    "donecycle",
    "closed",
    "finished",
    "success",
    "succeeded",
}

BLOCKED_STATUSES = {"blocked"}


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Submit a directive and wait for completion")
    parser.add_argument("--instruction", required=True)
    parser.add_argument("--workdir", default="")
    parser.add_argument("--timeout", type=int, default=900)
    parser.add_argument("--poll-interval", type=float, default=2.0)
    parser.add_argument("--priority", default="high")
    parser.add_argument("--risk-level", default="unknown")
    parser.add_argument("--operating-mode", default="")
    parser.add_argument("--mode", default="")
    parser.add_argument("--api-base", default="")
    parser.add_argument("--user-id", default="ceo-user")
    return parser.parse_args()


def normalize_status(value: Any) -> str:
    if not isinstance(value, str):
        return ""
    return value.strip().lower().replace("-", "_")


def request_json(
    method: str,
    url: str,
    body: dict[str, Any] | None = None,
    headers: dict[str, str] | None = None,
) -> Any:
    payload = None
    req_headers = {"Content-Type": "application/json"}
    if headers:
        req_headers.update(headers)
    if body is not None:
        payload = json.dumps(body, ensure_ascii=False).encode("utf-8")

    req = urllib.request.Request(url, method=method.upper(), data=payload, headers=req_headers)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            raw = resp.read().decode("utf-8", errors="replace")
    except urllib.error.HTTPError as err:
        raw = err.read().decode("utf-8", errors="replace")
        raise RuntimeError(f"HTTP {err.code} {url}: {raw.strip()}") from err
    except urllib.error.URLError as err:
        raise RuntimeError(f"request failed {url}: {err}") from err

    if not raw.strip():
        return {}
    try:
        return json.loads(raw)
    except json.JSONDecodeError as err:
        raise RuntimeError(f"invalid json response from {url}: {raw[:400]}") from err


def extract_blocked_reason(status_payload: dict[str, Any]) -> str:
    blocked_reason = status_payload.get("blockedReason")
    if isinstance(blocked_reason, str) and blocked_reason.strip():
        return blocked_reason.strip()
    return "blocked"


def main() -> int:
    args = parse_args()
    api_base = args.api_base.strip() or f"http://127.0.0.1:{os.environ.get('AGENT_COMPANY_API_PORT', '4070')}"
    api_base = api_base.rstrip("/")
    workdir = args.workdir.strip() or os.environ.get("AGENT_COMPANY_WORKDIR", "").strip()
    if not workdir:
        workdir = str(Path.cwd())
    workdir = str(Path(workdir).resolve())

    timeout_sec = max(int(args.timeout), 10)
    poll_interval = max(float(args.poll_interval), 0.5)
    mode_label = args.mode.strip() or "default"

    request_headers = {
        "x-agent-company-user-id": args.user_id.strip() or "ceo-user",
        "x-agent-company-user-role": "ceo",
    }

    print(f"[run-task] mode={mode_label} workdir={workdir}")

    request_json(
        "POST",
        f"{api_base}/api/runtime/init",
        {"workdir": workdir, "resetMode": "none"},
    )
    request_json("POST", f"{api_base}/api/runtime/start", {"workdir": workdir})

    draft_body: dict[str, Any] = {"workdir": workdir, "instruction": args.instruction}
    if args.operating_mode.strip():
        draft_body["operatingMode"] = args.operating_mode.strip()
    if args.risk_level.strip():
        draft_body["riskLevel"] = args.risk_level.strip()

    draft = request_json(
        "POST",
        f"{api_base}/api/runtime/directives/draft",
        draft_body,
        headers=request_headers,
    )
    draft_instruction = draft.get("draftInstruction")
    if not isinstance(draft_instruction, str) or not draft_instruction.strip():
        draft_instruction = args.instruction

    submit_body: dict[str, Any] = {
        "workdir": workdir,
        "instruction": draft_instruction,
        "priority": args.priority.strip() or "high",
        "riskLevel": args.risk_level.strip() or "unknown",
    }
    if args.operating_mode.strip():
        submit_body["operatingMode"] = args.operating_mode.strip()

    submitted = request_json(
        "POST",
        f"{api_base}/api/runtime/directives",
        submit_body,
        headers=request_headers,
    )
    directive_id = submitted.get("directiveId")
    if not isinstance(directive_id, str) or not directive_id.strip():
        raise RuntimeError(f"directiveId missing in response: {submitted}")
    print(f"[run-task] directiveId={directive_id}")

    deadline = time.monotonic() + timeout_sec
    status_url = (
        f"{api_base}/api/runtime/directives/{urllib.parse.quote(directive_id, safe='')}/status?"
        f"workdir={urllib.parse.quote(workdir, safe='')}"
    )

    seen_work_ids: list[str] = []

    while time.monotonic() < deadline:
        directive_status = request_json("GET", status_url)
        if not isinstance(directive_status, dict):
            time.sleep(poll_interval)
            continue

        status = normalize_status(directive_status.get("status"))
        terminal = bool(directive_status.get("terminal"))
        work_ids = directive_status.get("workIds")
        if isinstance(work_ids, list):
            seen_work_ids = sorted(
                {
                    str(work_id)
                    for work_id in work_ids
                    if isinstance(work_id, str) and work_id.strip()
                }
            )

        if not status:
            time.sleep(poll_interval)
            continue

        if terminal and status in BLOCKED_STATUSES:
            reason = extract_blocked_reason(directive_status)
            print(f"[run-task] blocked: {reason}")
            return 2

        if terminal and status in COMPLETED_STATUSES:
            print("[run-task] completed")
            return 0

        time.sleep(poll_interval)

    print(
        f"[run-task] timeout after {timeout_sec}s "
        f"directiveId={directive_id} workIds={seen_work_ids}"
    )
    return 124


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as err:  # pragma: no cover
        print(f"[run-task] error: {err}", file=sys.stderr)
        raise SystemExit(2)
