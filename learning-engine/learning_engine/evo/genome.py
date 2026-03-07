"""PromptGenome — 프롬프트 구성 요소를 유전자로 표현한다.

각 유전자는 프롬프트의 특정 측면(역할 프레이밍, 제약 강도, 컨텍스트 배치 등)을
제어하며, 진화 연산(교차/돌연변이)의 대상이 된다.
"""

from __future__ import annotations

import json
import random
import uuid
from dataclasses import dataclass, field, asdict
from pathlib import Path
from typing import Any


# ── Gene definitions ──────────────────────────────────────────────
# 각 유전자: (이름, 가능한 값 목록, 설명)
GENE_DEFINITIONS: list[tuple[str, list[str], str]] = [
    (
        "role_framing",
        ["strict_hierarchy", "collaborative", "autonomous"],
        "역할 프레이밍 스타일 — 엄격 위계 vs 협업 vs 자율",
    ),
    (
        "constraint_emphasis",
        ["minimal", "moderate", "strict"],
        "제약 조건 강조 수준",
    ),
    (
        "context_ordering",
        ["plan_first", "goal_first", "context_first"],
        "핵심 컨텍스트 배치 순서",
    ),
    (
        "plan_detail_level",
        ["concise", "standard", "verbose"],
        "PLAN 단계 산출물 상세도",
    ),
    (
        "verification_emphasis",
        ["light", "moderate", "thorough"],
        "검증 명령 강조 수준",
    ),
    (
        "example_style",
        ["none", "brief", "detailed"],
        "예시 포함 여부 및 수준",
    ),
    (
        "exploration_depth",
        ["minimal", "standard", "deep"],
        "PLAN 전 파일 탐색 깊이",
    ),
    (
        "failure_avoidance_weight",
        ["low", "medium", "high"],
        "과거 실패 회피 강조",
    ),
    (
        "dod_strictness",
        ["flexible", "standard", "strict"],
        "DoD 준수 엄격도",
    ),
    (
        "reporting_verbosity",
        ["brief", "standard", "detailed"],
        "산출물 보고 상세도",
    ),
]

GENE_NAMES: list[str] = [g[0] for g in GENE_DEFINITIONS]
GENE_OPTIONS: dict[str, list[str]] = {g[0]: g[1] for g in GENE_DEFINITIONS}
NUM_GENES: int = len(GENE_DEFINITIONS)


# ── PromptGenome ──────────────────────────────────────────────────
@dataclass
class PromptGenome:
    """프롬프트 유전체 — 10개 유전자로 프롬프트 동작을 제어한다."""

    genome_id: str = field(default_factory=lambda: uuid.uuid4().hex[:8])
    generation: int = 0
    genes: dict[str, str] = field(default_factory=dict)
    fitness: float = 0.0
    episode_count: int = 0  # 이 genome으로 실행된 에피소드 수
    parent_ids: list[str] = field(default_factory=list)

    def __post_init__(self) -> None:
        # 빠진 유전자에 기본값 설정
        for name, options, _ in GENE_DEFINITIONS:
            if name not in self.genes:
                self.genes[name] = options[1]  # 중간값(index 1)이 기본

    def gene(self, name: str) -> str:
        return self.genes.get(name, GENE_OPTIONS[name][1])

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)

    def to_json(self) -> str:
        return json.dumps(self.to_dict(), ensure_ascii=False, indent=2)

    @classmethod
    def from_dict(cls, d: dict[str, Any]) -> PromptGenome:
        return cls(
            genome_id=d.get("genome_id", uuid.uuid4().hex[:8]),
            generation=d.get("generation", 0),
            genes=d.get("genes", {}),
            fitness=d.get("fitness", 0.0),
            episode_count=d.get("episode_count", 0),
            parent_ids=d.get("parent_ids", []),
        )

    @classmethod
    def random(cls, generation: int = 0) -> PromptGenome:
        """랜덤 유전체를 생성한다."""
        genes = {
            name: random.choice(options)
            for name, options, _ in GENE_DEFINITIONS
        }
        return cls(generation=generation, genes=genes)

    @classmethod
    def default(cls) -> PromptGenome:
        """기본 유전체 (현재 시스템 동작과 동일)."""
        return cls(
            genome_id="default",
            generation=0,
            genes={name: options[1] for name, options, _ in GENE_DEFINITIONS},
        )


# ── Prompt modifiers (genome → prompt 변경 지시문) ────────────────
def genome_to_prompt_modifiers(genome: PromptGenome) -> dict[str, str]:
    """Genome의 유전자 값을 Rust가 소비할 프롬프트 수정 지시문으로 변환한다.

    Returns:
        dict with keys matching gene names, values are Korean instruction strings
        to be injected into the prompt by the Rust runtime.
    """
    modifiers: dict[str, str] = {}

    # role_framing
    rf = genome.gene("role_framing")
    if rf == "strict_hierarchy":
        modifiers["role_framing"] = (
            "반드시 chief → lead → member 위계를 엄격히 지키세요. "
            "상위 역할의 지시를 우선시하고 범위를 벗어나지 마세요."
        )
    elif rf == "collaborative":
        modifiers["role_framing"] = (
            "팀원과 적극적으로 협업하세요. 역할 경계를 유연하게 넘나들며 "
            "최선의 결과를 위해 자유롭게 제안하세요."
        )
    else:  # autonomous
        modifiers["role_framing"] = (
            "자율적으로 판단하여 실행하세요. "
            "필요하면 독립적으로 결정하고 결과로 증명하세요."
        )

    # constraint_emphasis
    ce = genome.gene("constraint_emphasis")
    if ce == "minimal":
        modifiers["constraint_emphasis"] = (
            "규칙보다 결과를 우선하세요. 필수 제약만 지키세요."
        )
    elif ce == "strict":
        modifiers["constraint_emphasis"] = (
            "모든 제약 조건을 엄격히 준수하세요. "
            "규칙 위반은 즉시 중단 사유입니다. Non-Goals를 절대 건드리지 마세요."
        )
    else:
        modifiers["constraint_emphasis"] = ""  # 기본: 별도 지시 없음

    # context_ordering
    co = genome.gene("context_ordering")
    if co == "plan_first":
        modifiers["context_ordering"] = "plan_first"
    elif co == "goal_first":
        modifiers["context_ordering"] = "goal_first"
    else:
        modifiers["context_ordering"] = "context_first"

    # plan_detail_level
    pdl = genome.gene("plan_detail_level")
    if pdl == "concise":
        modifiers["plan_detail_level"] = (
            "PLAN은 핵심 변경사항만 간결하게 작성하세요. "
            "파일 경로와 변경 의도만 명시하면 충분합니다."
        )
    elif pdl == "verbose":
        modifiers["plan_detail_level"] = (
            "PLAN을 최대한 상세하게 작성하세요. "
            "각 파일의 변경 위치, 이유, 예상 부작용, 검증 방법을 모두 포함하세요."
        )
    else:
        modifiers["plan_detail_level"] = ""

    # verification_emphasis
    ve = genome.gene("verification_emphasis")
    if ve == "light":
        modifiers["verification_emphasis"] = (
            "빌드 통과 여부만 빠르게 확인하세요."
        )
    elif ve == "thorough":
        modifiers["verification_emphasis"] = (
            "검증을 철저히 수행하세요. 빌드, 테스트, 타입 체크, 린트를 모두 실행하고 "
            "결과를 상세히 기록하세요. 검증 실패 시 수정 후 재검증하세요."
        )
    else:
        modifiers["verification_emphasis"] = ""

    # example_style
    es = genome.gene("example_style")
    if es == "brief":
        modifiers["example_style"] = (
            "핵심 변경의 before/after를 간단히 보여주세요."
        )
    elif es == "detailed":
        modifiers["example_style"] = (
            "주요 변경마다 before/after 코드 예시를 포함하세요. "
            "수정 의도와 예상 결과를 함께 설명하세요."
        )
    else:
        modifiers["example_style"] = ""

    # exploration_depth
    ed = genome.gene("exploration_depth")
    if ed == "minimal":
        modifiers["exploration_depth"] = (
            "파일 탐색을 최소화하세요. 이미 알고 있는 파일만 수정하세요."
        )
    elif ed == "deep":
        modifiers["exploration_depth"] = (
            "파일 탐색을 깊이 수행하세요. git ls-files 결과를 꼼꼼히 분석하고, "
            "관련 파일 5개 이상을 head 명령으로 읽은 뒤 계획을 세우세요."
        )
    else:
        modifiers["exploration_depth"] = ""

    # failure_avoidance_weight
    faw = genome.gene("failure_avoidance_weight")
    if faw == "low":
        modifiers["failure_avoidance_weight"] = ""
    elif faw == "high":
        modifiers["failure_avoidance_weight"] = (
            "[경고] 과거 실패 패턴을 최우선으로 회피하세요. "
            "유사한 실수를 반복하면 즉시 실패 처리됩니다."
        )
    else:
        modifiers["failure_avoidance_weight"] = (
            "과거 실패 패턴에 주의하세요."
        )

    # dod_strictness
    ds = genome.gene("dod_strictness")
    if ds == "flexible":
        modifiers["dod_strictness"] = (
            "DoD는 가이드라인으로 참고하되, 더 나은 방법이 있으면 유연하게 적용하세요."
        )
    elif ds == "strict":
        modifiers["dod_strictness"] = (
            "DoD의 모든 항목을 빠짐없이 달성하세요. "
            "하나라도 누락되면 작업 미완료로 처리됩니다."
        )
    else:
        modifiers["dod_strictness"] = ""

    # reporting_verbosity
    rv = genome.gene("reporting_verbosity")
    if rv == "brief":
        modifiers["reporting_verbosity"] = (
            "보고서는 핵심만 간결하게 작성하세요. 변경 파일 목록과 결과만 포함."
        )
    elif rv == "detailed":
        modifiers["reporting_verbosity"] = (
            "보고서를 상세히 작성하세요. 변경 이유, 접근법 비교, "
            "검증 결과, 잠재 리스크를 모두 포함하세요."
        )
    else:
        modifiers["reporting_verbosity"] = ""

    # 빈 modifier 제거
    return {k: v for k, v in modifiers.items() if v}
