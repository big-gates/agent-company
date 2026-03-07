"""Fitness — 에피소드 결과로 genome fitness를 계산한다."""

from __future__ import annotations

from pathlib import Path
from typing import Any

from .population import load_genome_assignments


def compute_fitness(
    episodes: list[dict[str, Any]],
    genome_id: str,
    assignments: dict[str, str],
) -> float:
    """특정 genome_id에 매핑된 에피소드들의 fitness를 계산한다.

    Fitness = success × 30 + file_accuracy × 20 + review_score × 0.5
              - time_penalty + verification_bonus
    """
    # genome_id에 해당하는 work_ids 찾기
    work_ids = {wid for wid, gid in assignments.items() if gid == genome_id}
    if not work_ids:
        return 0.0

    # 해당 에피소드 필터링
    matched = [
        ep for ep in episodes
        if ep.get("work_id") in work_ids
    ]
    if not matched:
        return 0.0

    total = 0.0
    for ep in matched:
        score = 0.0

        # 성공/실패
        outcome = ep.get("outcome", {})
        if isinstance(outcome, str):
            success = outcome == "Success"
        elif isinstance(outcome, dict):
            success = "Success" in outcome or outcome.get("type") == "Success"
        else:
            success = False

        score += 30.0 if success else -5.0

        # file accuracy
        fa = float(ep.get("file_accuracy", 0))
        score += fa * 20.0

        # review score (0-100 → 0-50)
        rs = float(ep.get("review_score", 0))
        score += rs * 0.5

        # time penalty (cycle_time_sec)
        ct = float(ep.get("cycle_time_sec", 0))
        score -= min(ct / 600.0, 5.0)  # 최대 5점 감점

        # verification pass bonus
        if ep.get("verification_passed"):
            score += 3.0

        total += score

    return round(total / len(matched), 2)


def evaluate_population(
    population: list,  # list[PromptGenome]
    episodes: list[dict[str, Any]],
    pop_dir: Path,
) -> list:
    """집단 전체의 fitness를 평가한다."""
    assignments = load_genome_assignments(pop_dir)

    for genome in population:
        fitness = compute_fitness(episodes, genome.genome_id, assignments)
        if genome.episode_count > 0:
            genome.fitness = fitness
        # episode_count=0이면 기본 fitness 유지

    # fitness 내림차순 정렬
    population.sort(key=lambda g: g.fitness, reverse=True)
    return population
