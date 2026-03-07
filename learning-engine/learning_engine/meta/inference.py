"""Meta-Learning 추론 — Rust 서버에서 subprocess로 호출한다.

Commands:
    analyze  — 병목 감지 + Self-Directive 생성
    status   — 현재 Self-Directive 및 A/B 테스트 현황
    approve  — Self-Directive 승인
    reject   — Self-Directive 거부
    ab-eval  — A/B 테스트 평가
"""

from __future__ import annotations

import json
import sys
from pathlib import Path


def _meta_dir(workdir: str) -> Path:
    return Path(workdir) / ".agentCompany" / "learning-data" / "meta"


def main() -> None:
    import argparse

    parser = argparse.ArgumentParser(description="Meta-Learning Inference")
    sub = parser.add_subparsers(dest="command", required=True)

    # analyze: 병목 감지 + directive 생성
    an = sub.add_parser("analyze", help="병목 감지 및 Self-Directive 생성")
    an.add_argument("--workdir", required=True)

    # status: 현재 상태 조회
    st = sub.add_parser("status", help="현재 Self-Directive 및 A/B 테스트 현황")
    st.add_argument("--workdir", required=True)

    # approve: directive 승인
    ap = sub.add_parser("approve", help="Self-Directive 승인")
    ap.add_argument("--workdir", required=True)
    ap.add_argument("--directive-id", required=True)

    # reject: directive 거부
    rj = sub.add_parser("reject", help="Self-Directive 거부")
    rj.add_argument("--workdir", required=True)
    rj.add_argument("--directive-id", required=True)

    # ab-create: A/B 테스트 생성
    abc = sub.add_parser("ab-create", help="A/B 테스트 baseline 생성")
    abc.add_argument("--workdir", required=True)
    abc.add_argument("--directive-id", required=True)

    # ab-eval: A/B 테스트 평가
    abe = sub.add_parser("ab-eval", help="A/B 테스트 평가")
    abe.add_argument("--workdir", required=True)
    abe.add_argument("--test-id", required=True)

    args = parser.parse_args()

    if args.command == "analyze":
        _cmd_analyze(args.workdir)
    elif args.command == "status":
        _cmd_status(args.workdir)
    elif args.command == "approve":
        _cmd_approve(args.workdir, args.directive_id)
    elif args.command == "reject":
        _cmd_reject(args.workdir, args.directive_id)
    elif args.command == "ab-create":
        _cmd_ab_create(args.workdir, args.directive_id)
    elif args.command == "ab-eval":
        _cmd_ab_eval(args.workdir, args.test_id)


def _cmd_analyze(workdir: str) -> None:
    from ..data_loader import load_episodes
    from .bottleneck_detector import detect_all
    from .directive_generator import generate_directives, save_directives

    episodes = load_episodes(workdir, limit=100)

    # 병목 감지
    bottlenecks = detect_all(episodes)

    # Self-Directive 생성
    directives = generate_directives(bottlenecks)

    # 저장
    meta_dir = _meta_dir(workdir)
    if directives:
        save_directives(directives, meta_dir)

    result = {
        "bottleneck_count": len(bottlenecks),
        "bottlenecks": [b.to_dict() for b in bottlenecks],
        "directive_count": len(directives),
        "directives": [d.to_dict() for d in directives],
    }
    print(json.dumps(result, ensure_ascii=False))


def _cmd_status(workdir: str) -> None:
    from .directive_generator import load_directives
    from .ab_tester import get_all_tests

    meta_dir = _meta_dir(workdir)
    directives = load_directives(meta_dir)
    tests = get_all_tests(meta_dir)

    result = {
        "total_directives": len(directives),
        "pending": sum(1 for d in directives if d.status == "pending_approval"),
        "approved": sum(1 for d in directives if d.status == "approved"),
        "executed": sum(1 for d in directives if d.status == "executed"),
        "rejected": sum(1 for d in directives if d.status == "rejected"),
        "directives": [d.to_dict() for d in directives],
        "ab_tests": [t.to_dict() for t in tests],
    }
    print(json.dumps(result, ensure_ascii=False))


def _cmd_approve(workdir: str, directive_id: str) -> None:
    from .directive_generator import update_directive_status, load_directives

    meta_dir = _meta_dir(workdir)
    updated = update_directive_status(meta_dir, directive_id, "approved")

    if updated:
        # 승인된 directive의 텍스트를 반환
        directives = load_directives(meta_dir)
        target = next((d for d in directives if d.directive_id == directive_id), None)
        result = {
            "status": "approved",
            "directive_id": directive_id,
            "directive_text": target.to_directive_text() if target else "",
            "title": target.title if target else "",
            "target_files": target.target_files if target else [],
            "dod": target.dod if target else [],
            "verification_commands": target.verification_commands if target else [],
        }
    else:
        result = {"status": "not_found", "directive_id": directive_id}

    print(json.dumps(result, ensure_ascii=False))


def _cmd_reject(workdir: str, directive_id: str) -> None:
    from .directive_generator import update_directive_status

    meta_dir = _meta_dir(workdir)
    updated = update_directive_status(meta_dir, directive_id, "rejected")

    result = {
        "status": "rejected" if updated else "not_found",
        "directive_id": directive_id,
    }
    print(json.dumps(result, ensure_ascii=False))


def _cmd_ab_create(workdir: str, directive_id: str) -> None:
    from ..data_loader import load_episodes
    from .ab_tester import create_ab_test

    meta_dir = _meta_dir(workdir)
    episodes = load_episodes(workdir, limit=20)

    # 최근 N건을 baseline으로
    baseline = episodes[:10] if len(episodes) >= 10 else episodes

    result = create_ab_test(directive_id, baseline, meta_dir)
    print(json.dumps(result.to_dict(), ensure_ascii=False))


def _cmd_ab_eval(workdir: str, test_id: str) -> None:
    from ..data_loader import load_episodes
    from .ab_tester import evaluate_ab_test

    meta_dir = _meta_dir(workdir)
    episodes = load_episodes(workdir, limit=20)

    # 최근 N건을 treatment로 (directive 적용 후의 에피소드)
    treatment = episodes[:10] if len(episodes) >= 10 else episodes

    result = evaluate_ab_test(test_id, treatment, meta_dir)
    print(json.dumps(result.to_dict(), ensure_ascii=False))


if __name__ == "__main__":
    main()
