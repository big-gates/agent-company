"""BottleneckDetector — 에피소드 데이터에서 시스템 병목을 자동 감지한다.

감지 대상:
1. 단계별 실패율 분석 (어느 stage에서 가장 많이 실패하는가)
2. 에이전트별 성과 편차 (특정 에이전트가 유독 낮은 성과를 보이는가)
3. 시계열 성과 추세 하락 (최근 성과가 하락 추세인가)
4. 반복 실패 패턴 (같은 failure_kind가 반복되는가)
5. 파일 정확도 병목 (특정 도메인에서 file_accuracy가 낮은가)
"""

from __future__ import annotations

import re
from collections import Counter, defaultdict
from dataclasses import dataclass, field, asdict
from datetime import datetime, timezone
from typing import Any


@dataclass
class Bottleneck:
    """감지된 병목."""
    category: str              # stage_failure | agent_underperform | trend_decline | recurring_failure | low_accuracy
    severity: str              # critical | warning | info
    title: str                 # 간결한 요약
    description: str           # 상세 설명
    evidence: dict[str, Any] = field(default_factory=dict)  # 수치 근거
    suggested_action: str = "" # 권장 조치

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def detect_all(episodes: list[dict[str, Any]], min_episodes: int = 5) -> list[Bottleneck]:
    """모든 병목 감지를 실행한다."""
    if len(episodes) < min_episodes:
        return []

    bottlenecks: list[Bottleneck] = []
    bottlenecks.extend(detect_stage_failure_rates(episodes))
    bottlenecks.extend(detect_agent_underperformance(episodes))
    bottlenecks.extend(detect_trend_decline(episodes))
    bottlenecks.extend(detect_recurring_failures(episodes))
    bottlenecks.extend(detect_low_accuracy_domains(episodes))

    # severity 순 정렬: critical > warning > info
    severity_order = {"critical": 0, "warning": 1, "info": 2}
    bottlenecks.sort(key=lambda b: severity_order.get(b.severity, 3))

    return bottlenecks


def detect_stage_failure_rates(episodes: list[dict[str, Any]]) -> list[Bottleneck]:
    """단계별 실패율을 분석한다."""
    stage_outcomes: dict[str, list[bool]] = defaultdict(list)

    for ep in episodes:
        # failure_kind에서 stage 추론
        outcome = ep.get("outcome", {})
        success = _is_success(outcome)
        failure_kind = _extract_failure_kind(outcome)

        # 실패 유형에서 stage 추론
        if failure_kind in ("PlanArtifactMissing", "DirectiveFieldMissing"):
            stage_outcomes["PLAN"].append(success)
        elif failure_kind in ("ArtifactOnly", "CliNonZeroExit", "TargetFileCoverageLow",
                              "VerificationCommandFailed", "VerificationCommandTimeout",
                              "BranchChanged", "ForbiddenTemplate"):
            stage_outcomes["WORK"].append(success)
        elif failure_kind == "RagContextMissing":
            stage_outcomes["RAG"].append(success)
        else:
            stage_outcomes["GENERAL"].append(success)

    results: list[Bottleneck] = []
    for stage, outcomes in stage_outcomes.items():
        if len(outcomes) < 3:
            continue
        fail_rate = 1.0 - (sum(outcomes) / len(outcomes))
        if fail_rate >= 0.6:
            severity = "critical" if fail_rate >= 0.8 else "warning"
            results.append(Bottleneck(
                category="stage_failure",
                severity=severity,
                title=f"{stage} 단계 실패율 {fail_rate:.0%}",
                description=f"{stage} 관련 실패가 {len(outcomes)}건 중 {int(fail_rate*len(outcomes))}건 발생",
                evidence={"stage": stage, "fail_rate": round(fail_rate, 3), "total": len(outcomes)},
                suggested_action=_stage_fix_suggestion(stage),
            ))

    return results


def detect_agent_underperformance(episodes: list[dict[str, Any]]) -> list[Bottleneck]:
    """에이전트별 성과 편차를 감지한다."""
    agent_scores: dict[str, list[float]] = defaultdict(list)

    for ep in episodes:
        assignee = ep.get("assignee", "unknown")
        success = 1.0 if _is_success(ep.get("outcome", {})) else 0.0
        fa = float(ep.get("file_accuracy", 0) or 0)
        score = success * 0.6 + fa * 0.4
        agent_scores[assignee].append(score)

    if len(agent_scores) < 2:
        return []

    # 전체 평균
    all_scores = [s for scores in agent_scores.values() for s in scores]
    overall_avg = sum(all_scores) / len(all_scores) if all_scores else 0.5

    results: list[Bottleneck] = []
    for agent, scores in agent_scores.items():
        if len(scores) < 3:
            continue
        agent_avg = sum(scores) / len(scores)
        gap = overall_avg - agent_avg
        if gap > 0.25:
            severity = "critical" if gap > 0.4 else "warning"
            results.append(Bottleneck(
                category="agent_underperform",
                severity=severity,
                title=f"에이전트 '{agent}' 성과 하위 (평균 대비 -{gap:.0%})",
                description=f"에이전트 '{agent}'의 평균 성과({agent_avg:.2f})가 전체 평균({overall_avg:.2f})보다 {gap:.2f} 낮음",
                evidence={
                    "agent": agent, "agent_avg": round(agent_avg, 3),
                    "overall_avg": round(overall_avg, 3), "gap": round(gap, 3),
                    "episode_count": len(scores),
                },
                suggested_action=f"에이전트 '{agent}'의 모델 또는 프롬프트 설정 검토 권장",
            ))

    return results


def detect_trend_decline(episodes: list[dict[str, Any]]) -> list[Bottleneck]:
    """시계열 성과 추세 하락을 감지한다."""
    if len(episodes) < 8:
        return []

    # 최근 순 정렬 (created_at 기반)
    sorted_eps = sorted(episodes, key=lambda e: e.get("created_at", ""), reverse=True)

    # 최근 절반 vs 이전 절반
    mid = len(sorted_eps) // 2
    recent = sorted_eps[:mid]
    older = sorted_eps[mid:]

    recent_success = sum(1 for e in recent if _is_success(e.get("outcome", {}))) / len(recent)
    older_success = sum(1 for e in older if _is_success(e.get("outcome", {}))) / len(older)

    decline = older_success - recent_success

    results: list[Bottleneck] = []
    if decline > 0.15:
        severity = "critical" if decline > 0.3 else "warning"
        results.append(Bottleneck(
            category="trend_decline",
            severity=severity,
            title=f"성과 하락 추세 감지 (성공률 {decline:.0%}p 하락)",
            description=(
                f"최근 {len(recent)}건 성공률({recent_success:.0%})이 "
                f"이전 {len(older)}건({older_success:.0%}) 대비 {decline:.0%}p 하락"
            ),
            evidence={
                "recent_success_rate": round(recent_success, 3),
                "older_success_rate": round(older_success, 3),
                "decline": round(decline, 3),
                "recent_count": len(recent),
                "older_count": len(older),
            },
            suggested_action="프롬프트 진화 재실행 또는 시스템 설정 검토 권장",
        ))

    return results


def detect_recurring_failures(episodes: list[dict[str, Any]]) -> list[Bottleneck]:
    """같은 failure_kind가 반복되는 패턴을 감지한다."""
    failure_counter: Counter[str] = Counter()
    total_failures = 0

    for ep in episodes:
        outcome = ep.get("outcome", {})
        if not _is_success(outcome):
            total_failures += 1
            kind = _extract_failure_kind(outcome) or "Unknown"
            failure_counter[kind] += 1

    if total_failures < 3:
        return []

    results: list[Bottleneck] = []
    for kind, count in failure_counter.most_common(3):
        ratio = count / total_failures
        if count >= 3 and ratio >= 0.3:
            severity = "critical" if ratio >= 0.5 else "warning"
            results.append(Bottleneck(
                category="recurring_failure",
                severity=severity,
                title=f"반복 실패: {kind} ({count}회, 전체 실패의 {ratio:.0%})",
                description=f"실패 유형 '{kind}'가 {count}회 반복 (전체 실패 {total_failures}건 중 {ratio:.0%})",
                evidence={
                    "failure_kind": kind, "count": count,
                    "total_failures": total_failures, "ratio": round(ratio, 3),
                },
                suggested_action=_failure_kind_fix_suggestion(kind),
            ))

    return results


def detect_low_accuracy_domains(episodes: list[dict[str, Any]]) -> list[Bottleneck]:
    """파일 정확도가 낮은 도메인을 감지한다."""
    domain_accuracies: dict[str, list[float]] = defaultdict(list)

    for ep in episodes:
        fa = ep.get("file_accuracy")
        if fa is None:
            continue
        fa = float(fa)
        changed = ep.get("changed_files", [])
        if not changed:
            domain_accuracies["unknown"].append(fa)
            continue

        for f in changed:
            domain = _infer_domain(f)
            domain_accuracies[domain].append(fa)

    results: list[Bottleneck] = []
    for domain, accs in domain_accuracies.items():
        if len(accs) < 3:
            continue
        avg_acc = sum(accs) / len(accs)
        if avg_acc < 0.5:
            severity = "warning" if avg_acc >= 0.3 else "critical"
            results.append(Bottleneck(
                category="low_accuracy",
                severity=severity,
                title=f"'{domain}' 도메인 파일 정확도 낮음 ({avg_acc:.0%})",
                description=f"도메인 '{domain}'의 평균 파일 정확도가 {avg_acc:.0%} ({len(accs)}건)",
                evidence={
                    "domain": domain, "avg_accuracy": round(avg_acc, 3),
                    "sample_count": len(accs),
                },
                suggested_action=f"'{domain}' 관련 target_files 지정 정확도 개선 또는 RAG 컨텍스트 보강 권장",
            ))

    return results


# ── helpers ──────────────────────────────────────────────────────────

def _is_success(outcome: Any) -> bool:
    if isinstance(outcome, str):
        return outcome == "Success"
    if isinstance(outcome, dict):
        return "Success" in outcome or outcome.get("type") == "Success"
    return False


def _extract_failure_kind(outcome: Any) -> str | None:
    if isinstance(outcome, str):
        return None if outcome == "Success" else "Unknown"
    if isinstance(outcome, dict):
        if "Failed" in outcome:
            reason = outcome["Failed"]
            if isinstance(reason, dict):
                reason = reason.get("reason", "")
            reason = str(reason)
            match = re.search(r"failureKind=(\S+)", reason)
            return match.group(1) if match else "Unknown"
    return None


def _infer_domain(filepath: str) -> str:
    fp = filepath.lower()
    if any(s in fp for s in ["/test", "_test.", ".test.", "spec."]):
        return "test"
    if any(s in fp for s in ["web/", "frontend/", ".tsx", ".jsx", ".css", ".html"]):
        return "frontend"
    if any(s in fp for s in ["mcp-server/", "backend/", "server/", ".rs"]):
        return "backend"
    if any(s in fp for s in ["docker", "ci/", ".yml", ".yaml", "deploy", "infra"]):
        return "infra"
    if any(s in fp for s in ["rag-", "knowledge-base/", "learning-"]):
        return "ml-pipeline"
    return "other"


def _stage_fix_suggestion(stage: str) -> str:
    suggestions = {
        "PLAN": "PLAN 단계 max_attempts 증가, 탐색 깊이(exploration_depth) deep으로 설정, plan_detail_level을 verbose로 변경",
        "WORK": "WORK 단계 타임아웃 증가, verification_emphasis를 thorough로, target_files 정확도 개선",
        "RAG": "RAG 재인덱싱(scripts/reindex-rag.sh) 실행, KB 문서 보강",
        "GENERAL": "전반적 설정 검토: directive 분할, 에이전트 모델 변경, 프롬프트 진화 재실행",
    }
    return suggestions.get(stage, "시스템 설정 검토 권장")


def _failure_kind_fix_suggestion(kind: str) -> str:
    suggestions = {
        "PlanArtifactMissing": "PLAN max_attempts +1, exploration_depth=deep 으로 변경",
        "ArtifactOnly": "WORK 프롬프트에 '소스 코드 변경 필수' 강조, constraint_emphasis=strict",
        "CliNonZeroExit": "verification_commands 사전 검증 강화, 빌드 환경 점검",
        "TargetFileCoverageLow": "PLAN 시 git ls-files 기반 파일 탐색 강화",
        "BranchChanged": "git worktree 격리 확인, 동시 실행 충돌 방지",
        "RagContextMissing": "RAG 재인덱싱 또는 KB 문서 보강",
        "VerificationCommandFailed": "verification_commands 유효성 검토",
        "VerificationCommandTimeout": "검증 명령 타임아웃 증가",
        "ForbiddenTemplate": "프롬프트에서 템플릿 코드 금지 규칙 강화",
    }
    return suggestions.get(kind, f"'{kind}' 실패 유형 분석 후 프롬프트/설정 조정 권장")
