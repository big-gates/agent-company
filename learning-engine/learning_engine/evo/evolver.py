"""Evolver — 프롬프트 진화 메인 루프.

사용 흐름:
1. init: 초기 집단 생성
2. select: 실행할 genome 선택 (epsilon-greedy)
3. evolve: 에피소드 결과로 fitness 평가 + 다음 세대 생성
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from .genome import PromptGenome, genome_to_prompt_modifiers
from .population import (
    DEFAULT_POP_SIZE,
    init_population,
    save_population,
    load_population,
    select_genome_for_execution,
    save_genome_assignment,
    load_genome_assignments,
)
from .fitness import evaluate_population
from .operators import breed_next_generation


def get_evo_dir(workdir: str) -> Path:
    return Path(workdir) / ".agentCompany" / "learning-data" / "prompt-evo"


def initialize(workdir: str, pop_size: int = DEFAULT_POP_SIZE) -> dict[str, Any]:
    """초기 집단을 생성하고 저장한다."""
    evo_dir = get_evo_dir(workdir)
    evo_dir.mkdir(parents=True, exist_ok=True)

    # 이미 존재하면 로드
    gen, existing = load_population(evo_dir)
    if existing:
        return {
            "status": "already_initialized",
            "generation": gen,
            "population_size": len(existing),
            "best_fitness": max(g.fitness for g in existing),
        }

    population = init_population(pop_size)
    save_population(population, evo_dir, generation=0)

    return {
        "status": "initialized",
        "generation": 0,
        "population_size": len(population),
    }


def select_for_execution(
    workdir: str,
    work_id: str,
    epsilon: float = 0.2,
) -> dict[str, Any]:
    """실행할 genome을 선택하고 매핑을 기록한다.

    Returns:
        dict with genome_id, genes, modifiers (prompt injection strings)
    """
    evo_dir = get_evo_dir(workdir)
    gen, population = load_population(evo_dir)

    if not population:
        # 초기화 안 됨 → 기본 genome 사용
        genome = PromptGenome.default()
    else:
        genome = select_genome_for_execution(population, epsilon)

    # work_id → genome_id 매핑 저장
    save_genome_assignment(genome.genome_id, work_id, evo_dir)

    # genome → prompt modifiers 변환
    modifiers = genome_to_prompt_modifiers(genome)

    return {
        "genome_id": genome.genome_id,
        "generation": genome.generation,
        "genes": genome.genes,
        "modifiers": modifiers,
        "fitness": genome.fitness,
        "episode_count": genome.episode_count,
    }


def evolve(
    workdir: str,
    episodes: list[dict[str, Any]],
    pop_size: int = DEFAULT_POP_SIZE,
    mutation_rate: float = 0.15,
) -> dict[str, Any]:
    """에피소드 결과를 기반으로 집단을 진화시킨다.

    1. 현재 집단 로드
    2. fitness 평가
    3. 다음 세대 breed
    4. 저장
    """
    evo_dir = get_evo_dir(workdir)
    gen, population = load_population(evo_dir)

    if not population:
        population = init_population(pop_size)
        gen = 0

    # Fitness 평가
    population = evaluate_population(population, episodes, evo_dir)

    # 에피소드 카운트 업데이트
    assignments = load_genome_assignments(evo_dir)
    episode_work_ids = {ep.get("work_id") for ep in episodes}
    for genome in population:
        assigned_wids = {
            wid for wid, gid in assignments.items()
            if gid == genome.genome_id
        }
        genome.episode_count = len(assigned_wids & episode_work_ids)

    # 최소 에피소드 체크
    total_assigned = sum(g.episode_count for g in population)
    if total_assigned < 5:
        # 데이터 부족 — 진화하지 않고 fitness만 업데이트
        save_population(population, evo_dir, gen)
        return {
            "status": "insufficient_data",
            "generation": gen,
            "total_episodes_assigned": total_assigned,
            "message": "최소 5개 에피소드 필요",
            "best_fitness": population[0].fitness if population else 0.0,
            "best_genome_id": population[0].genome_id if population else "",
        }

    # 다음 세대 breeding
    next_gen_num = gen + 1
    next_population = breed_next_generation(
        population, pop_size, next_gen_num, mutation_rate
    )

    save_population(next_population, evo_dir, next_gen_num)

    # 진화 이력 저장
    history_entry = {
        "generation": next_gen_num,
        "prev_best_fitness": population[0].fitness if population else 0.0,
        "prev_best_genome_id": population[0].genome_id if population else "",
        "new_population_size": len(next_population),
        "elite_preserved": sum(
            1 for g in next_population if g.genome_id in {p.genome_id for p in population}
        ),
    }
    _append_evolution_history(evo_dir, history_entry)

    return {
        "status": "evolved",
        "generation": next_gen_num,
        "prev_best_fitness": history_entry["prev_best_fitness"],
        "prev_best_genome_id": history_entry["prev_best_genome_id"],
        "new_best_genome_id": next_population[0].genome_id if next_population else "",
        "elite_preserved": history_entry["elite_preserved"],
        "population_size": len(next_population),
    }


def get_status(workdir: str) -> dict[str, Any]:
    """현재 진화 상태를 반환한다."""
    evo_dir = get_evo_dir(workdir)
    gen, population = load_population(evo_dir)
    assignments = load_genome_assignments(evo_dir)

    if not population:
        return {
            "initialized": False,
            "generation": 0,
            "population_size": 0,
        }

    best = max(population, key=lambda g: g.fitness)
    worst = min(population, key=lambda g: g.fitness)
    avg_fitness = sum(g.fitness for g in population) / len(population)

    return {
        "initialized": True,
        "generation": gen,
        "population_size": len(population),
        "total_assignments": len(assignments),
        "best_genome_id": best.genome_id,
        "best_fitness": best.fitness,
        "best_genes": best.genes,
        "worst_fitness": worst.fitness,
        "avg_fitness": round(avg_fitness, 2),
        "genomes": [
            {
                "genome_id": g.genome_id,
                "fitness": g.fitness,
                "episode_count": g.episode_count,
                "generation": g.generation,
            }
            for g in sorted(population, key=lambda x: x.fitness, reverse=True)
        ],
    }


def _append_evolution_history(evo_dir: Path, entry: dict[str, Any]) -> None:
    history_path = evo_dir / "evolution-history.jsonl"
    with open(history_path, "a", encoding="utf-8") as f:
        f.write(json.dumps(entry, ensure_ascii=False) + "\n")
