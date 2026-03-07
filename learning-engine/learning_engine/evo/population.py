"""Population — 프롬프트 유전체 집단을 관리한다."""

from __future__ import annotations

import json
import random
from pathlib import Path
from typing import Any

from .genome import PromptGenome, NUM_GENES


DEFAULT_POP_SIZE = 10
ELITE_RATIO = 0.3  # 상위 30% 보존


def init_population(size: int = DEFAULT_POP_SIZE) -> list[PromptGenome]:
    """초기 집단을 생성한다. 기본 genome 1개 + 랜덤 (size-1)개."""
    pop = [PromptGenome.default()]
    for _ in range(size - 1):
        pop.append(PromptGenome.random(generation=0))
    return pop


def save_population(
    population: list[PromptGenome],
    output_dir: Path,
    generation: int,
) -> Path:
    """집단을 JSON 파일로 저장한다."""
    output_dir.mkdir(parents=True, exist_ok=True)

    data = {
        "generation": generation,
        "size": len(population),
        "genomes": [g.to_dict() for g in population],
    }

    # 현재 세대 스냅샷
    gen_path = output_dir / f"generation-{generation:04d}.json"
    gen_path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")

    # latest 심볼릭 복사
    latest_path = output_dir / "population.json"
    latest_path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")

    return latest_path


def load_population(pop_dir: Path) -> tuple[int, list[PromptGenome]]:
    """저장된 집단을 로드한다. (generation, genomes) 반환."""
    latest_path = pop_dir / "population.json"
    if not latest_path.is_file():
        return 0, []

    data = json.loads(latest_path.read_text(encoding="utf-8"))
    generation = data.get("generation", 0)
    genomes = [PromptGenome.from_dict(g) for g in data.get("genomes", [])]
    return generation, genomes


def save_genome_assignment(
    genome_id: str,
    work_id: str,
    output_dir: Path,
) -> None:
    """work_id → genome_id 매핑을 기록한다 (fitness 계산용)."""
    assignments_path = output_dir / "genome-assignments.json"
    assignments: dict[str, str] = {}
    if assignments_path.is_file():
        assignments = json.loads(assignments_path.read_text(encoding="utf-8"))

    assignments[work_id] = genome_id
    assignments_path.write_text(
        json.dumps(assignments, ensure_ascii=False, indent=2), encoding="utf-8"
    )


def load_genome_assignments(pop_dir: Path) -> dict[str, str]:
    """work_id → genome_id 매핑을 로드한다."""
    assignments_path = pop_dir / "genome-assignments.json"
    if not assignments_path.is_file():
        return {}
    return json.loads(assignments_path.read_text(encoding="utf-8"))


def select_genome_for_execution(
    population: list[PromptGenome],
    epsilon: float = 0.2,
) -> PromptGenome:
    """epsilon-greedy 전략으로 실행할 genome을 선택한다.

    - 확률 (1-epsilon): 최고 fitness genome 선택 (exploitation)
    - 확률 epsilon: 랜덤 genome 선택 (exploration)
    - episode_count가 적은 genome 우선 (exploration bias)
    """
    if not population:
        return PromptGenome.default()

    if random.random() < epsilon:
        # 탐색: episode_count가 적은 것 우선 (최소 3회는 실행해야 의미 있는 fitness)
        min_count = min(g.episode_count for g in population)
        under_explored = [g for g in population if g.episode_count <= min_count + 1]
        return random.choice(under_explored)
    else:
        # 활용: 최고 fitness 선택
        return max(population, key=lambda g: g.fitness)
