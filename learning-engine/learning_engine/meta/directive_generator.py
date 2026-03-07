"""DirectiveGenerator — 병목 분석 결과에서 Self-Directive를 자동 생성한다.

병목 → 가설 → 수정 대상 → Directive 구조체
CEO 승인 후 실행 (Human-in-the-loop)
"""

from __future__ import annotations

import json
import uuid
from dataclasses import dataclass, field, asdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .bottleneck_detector import Bottleneck


@dataclass
class SelfDirective:
    """시스템이 자동 생성한 개선 Directive."""
    directive_id: str = field(default_factory=lambda: f"self-{uuid.uuid4().hex[:8]}")
    title: str = ""
    hypothesis: str = ""           # 병목 원인 가설
    target_area: str = ""          # 수정 대상 (config/prompt/code/rag)
    target_files: list[str] = field(default_factory=list)
    dod: list[str] = field(default_factory=list)
    verification_commands: list[str] = field(default_factory=list)
    priority: str = "medium"       # high / medium / low
    source_bottleneck: str = ""    # 원인 병목 category
    auto_approved: bool = False    # CEO 승인 없이 실행 가능 여부
    created_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())
    status: str = "pending_approval"  # pending_approval | approved | executed | rejected

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)

    def to_directive_text(self) -> str:
        """Directive API에 제출할 수 있는 텍스트 형식."""
        tf = "\n".join(f"  - {f}" for f in self.target_files) if self.target_files else "  - (자동 판단)"
        dod = "\n".join(f"  - {d}" for d in self.dod) if self.dod else "  - 성공률 개선 확인"
        vc = "\n".join(f"  - {v}" for v in self.verification_commands) if self.verification_commands else "  - cargo check && npx tsc --noEmit"
        return (
            f"[Self-Directive: {self.directive_id}]\n"
            f"제목: {self.title}\n"
            f"가설: {self.hypothesis}\n"
            f"대상 영역: {self.target_area}\n"
            f"수정 파일:\n{tf}\n"
            f"완료 기준:\n{dod}\n"
            f"검증 명령:\n{vc}\n"
            f"우선순위: {self.priority}\n"
        )


def generate_directives(bottlenecks: list[Bottleneck]) -> list[SelfDirective]:
    """병목 목록에서 Self-Directive를 생성한다."""
    directives: list[SelfDirective] = []

    for bn in bottlenecks:
        directive = _bottleneck_to_directive(bn)
        if directive:
            directives.append(directive)

    return directives


def _bottleneck_to_directive(bn: Bottleneck) -> SelfDirective | None:
    """단일 병목을 Directive로 변환한다."""

    if bn.category == "stage_failure":
        stage = bn.evidence.get("stage", "GENERAL")
        fail_rate = bn.evidence.get("fail_rate", 0)
        return SelfDirective(
            title=f"{stage} 단계 실패율 개선 ({fail_rate:.0%} → 목표 30% 이하)",
            hypothesis=f"{stage} 관련 설정 또는 프롬프트가 부적절하여 실패율이 {fail_rate:.0%}에 도달",
            target_area="prompt" if stage == "PLAN" else "config",
            target_files=_stage_target_files(stage),
            dod=[
                f"{stage} 단계 실패율을 30% 이하로 감소",
                "변경 후 최소 5회 사이클 실행하여 개선 확인",
            ],
            verification_commands=["cargo check", "cargo test stage_prompting"],
            priority="high" if fail_rate >= 0.7 else "medium",
            source_bottleneck=bn.category,
        )

    elif bn.category == "agent_underperform":
        agent = bn.evidence.get("agent", "unknown")
        gap = bn.evidence.get("gap", 0)
        return SelfDirective(
            title=f"에이전트 '{agent}' 성과 개선",
            hypothesis=f"에이전트 '{agent}'의 모델/프롬프트 설정이 작업에 부적합",
            target_area="config",
            target_files=[
                "~/.agentCompany/agents.json",
                "mcp-server/src/application/usecases/runtime_control/stage_prompting.rs",
            ],
            dod=[
                f"에이전트 '{agent}'의 성과를 전체 평균 이상으로 개선",
                "에이전트 설정 (모델, 프롬프트) 조정",
            ],
            verification_commands=["cargo check"],
            priority="high" if gap > 0.35 else "medium",
            source_bottleneck=bn.category,
        )

    elif bn.category == "trend_decline":
        decline = bn.evidence.get("decline", 0)
        return SelfDirective(
            title=f"성과 하락 추세 역전 (성공률 {decline:.0%}p 회복 목표)",
            hypothesis="최근 변경사항 또는 환경 변화로 인한 전반적 성과 하락",
            target_area="system",
            target_files=[
                "mcp-server/src/application/usecases/runtime_control/stage_prompting.rs",
                "mcp-server/src/application/usecases/runtime_control/auto_stage_executor.rs",
            ],
            dod=[
                "최근 10건 성공률을 이전 수준으로 회복",
                "프롬프트 진화 재실행으로 최적 genome 재탐색",
            ],
            verification_commands=["cargo check", "cargo test"],
            priority="high",
            source_bottleneck=bn.category,
        )

    elif bn.category == "recurring_failure":
        kind = bn.evidence.get("failure_kind", "Unknown")
        count = bn.evidence.get("count", 0)
        return SelfDirective(
            title=f"반복 실패 '{kind}' 근본 원인 해결",
            hypothesis=f"'{kind}' 유형 실패가 {count}회 반복되어 구조적 문제 의심",
            target_area=_failure_kind_target_area(kind),
            target_files=_failure_kind_target_files(kind),
            dod=[
                f"'{kind}' 유형 실패 0건 달성",
                "근본 원인 분석 및 코드/설정 수정",
            ],
            verification_commands=["cargo check", "cargo test"],
            priority="high" if count >= 5 else "medium",
            source_bottleneck=bn.category,
        )

    elif bn.category == "low_accuracy":
        domain = bn.evidence.get("domain", "unknown")
        avg_acc = bn.evidence.get("avg_accuracy", 0)
        return SelfDirective(
            title=f"'{domain}' 도메인 파일 정확도 개선 ({avg_acc:.0%} → 목표 70%+)",
            hypothesis=f"'{domain}' 관련 파일의 target_files 예측이 부정확",
            target_area="prompt",
            target_files=[
                "mcp-server/src/application/usecases/runtime_control.rs",
                "mcp-server/src/application/usecases/runtime_control/stage_prompting.rs",
            ],
            dod=[
                f"'{domain}' 도메인 파일 정확도를 70% 이상으로 개선",
                "target_files 추론 로직 개선",
            ],
            verification_commands=["cargo check"],
            priority="medium",
            source_bottleneck=bn.category,
        )

    return None


def _stage_target_files(stage: str) -> list[str]:
    if stage == "PLAN":
        return [
            "mcp-server/src/application/usecases/runtime_control/stage_prompting.rs",
            "mcp-server/src/application/usecases/runtime_control/auto_stage_executor.rs",
        ]
    elif stage == "WORK":
        return [
            "mcp-server/src/application/usecases/runtime_control/auto_stage_executor.rs",
        ]
    elif stage == "RAG":
        return [
            "mcp-server/src/application/usecases/runtime_control/rag_context.rs",
            "rag-engine/rag-engine/cli.py",
        ]
    return []


def _failure_kind_target_area(kind: str) -> str:
    code_kinds = {"CliNonZeroExit", "BranchChanged", "VerificationCommandFailed", "VerificationCommandTimeout"}
    prompt_kinds = {"ArtifactOnly", "PlanArtifactMissing", "ForbiddenTemplate", "TargetFileCoverageLow"}
    if kind in code_kinds:
        return "code"
    if kind in prompt_kinds:
        return "prompt"
    return "config"


def _failure_kind_target_files(kind: str) -> list[str]:
    mapping = {
        "PlanArtifactMissing": [
            "mcp-server/src/application/usecases/runtime_control/stage_prompting.rs",
            "mcp-server/src/application/usecases/runtime_control/auto_stage_executor.rs",
        ],
        "ArtifactOnly": [
            "mcp-server/src/application/usecases/runtime_control/stage_prompting.rs",
        ],
        "CliNonZeroExit": [
            "mcp-server/src/application/usecases/runtime_control/auto_stage_executor.rs",
        ],
        "RagContextMissing": [
            "mcp-server/src/application/usecases/runtime_control/rag_context.rs",
        ],
        "TargetFileCoverageLow": [
            "mcp-server/src/application/usecases/runtime_control.rs",
        ],
    }
    return mapping.get(kind, [])


# ── Persistence ──────────────────────────────────────────────────────────

def save_directives(directives: list[SelfDirective], output_dir: Path) -> Path:
    """Self-Directive 목록을 저장한다."""
    output_dir.mkdir(parents=True, exist_ok=True)
    path = output_dir / "self-directives.json"

    existing: list[dict[str, Any]] = []
    if path.is_file():
        try:
            existing = json.loads(path.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, OSError):
            pass

    # 새 directive 추가 (중복 방지: title 기준)
    existing_titles = {d.get("title") for d in existing}
    for d in directives:
        if d.title not in existing_titles:
            existing.append(d.to_dict())
            existing_titles.add(d.title)

    path.write_text(json.dumps(existing, ensure_ascii=False, indent=2), encoding="utf-8")
    return path


def load_directives(meta_dir: Path) -> list[SelfDirective]:
    """저장된 Self-Directive 목록을 로드한다."""
    path = meta_dir / "self-directives.json"
    if not path.is_file():
        return []

    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        return [SelfDirective(**{k: v for k, v in d.items() if k in SelfDirective.__dataclass_fields__}) for d in data]
    except (json.JSONDecodeError, OSError):
        return []


def update_directive_status(
    meta_dir: Path,
    directive_id: str,
    new_status: str,
) -> bool:
    """Directive 상태를 업데이트한다."""
    path = meta_dir / "self-directives.json"
    if not path.is_file():
        return False

    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        for d in data:
            if d.get("directive_id") == directive_id:
                d["status"] = new_status
                path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
                return True
    except (json.JSONDecodeError, OSError):
        pass
    return False
