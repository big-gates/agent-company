"""Evolutionary Operators — 선택, 교차, 돌연변이."""

from __future__ import annotations

import random
from typing import Any

from .genome import (
    PromptGenome,
    GENE_NAMES,
    GENE_OPTIONS,
    NUM_GENES,
)
from .population import ELITE_RATIO


def tournament_select(
    population: list[PromptGenome],
    k: int = 3,
) -> PromptGenome:
    """토너먼트 선택 — k개 후보 중 최고 fitness를 반환한다."""
    candidates = random.sample(population, min(k, len(population)))
    return max(candidates, key=lambda g: g.fitness)


def uniform_crossover(
    parent_a: PromptGenome,
    parent_b: PromptGenome,
    generation: int,
) -> PromptGenome:
    """균일 교차 — 각 유전자를 50% 확률로 부모 중 하나에서 선택한다."""
    child_genes: dict[str, str] = {}
    for gene_name in GENE_NAMES:
        if random.random() < 0.5:
            child_genes[gene_name] = parent_a.gene(gene_name)
        else:
            child_genes[gene_name] = parent_b.gene(gene_name)

    return PromptGenome(
        generation=generation,
        genes=child_genes,
        parent_ids=[parent_a.genome_id, parent_b.genome_id],
    )


def mutate(
    genome: PromptGenome,
    mutation_rate: float = 0.15,
) -> PromptGenome:
    """점 돌연변이 — 각 유전자가 mutation_rate 확률로 랜덤 변경된다."""
    new_genes = dict(genome.genes)
    mutated = False

    for gene_name in GENE_NAMES:
        if random.random() < mutation_rate:
            options = GENE_OPTIONS[gene_name]
            current = new_genes.get(gene_name, options[1])
            # 현재 값이 아닌 다른 값으로 변경
            candidates = [opt for opt in options if opt != current]
            if candidates:
                new_genes[gene_name] = random.choice(candidates)
                mutated = True

    if mutated:
        genome.genes = new_genes
    return genome


def breed_next_generation(
    population: list[PromptGenome],
    target_size: int,
    generation: int,
    mutation_rate: float = 0.15,
) -> list[PromptGenome]:
    """다음 세대를 생성한다.

    1. 상위 ELITE_RATIO 비율 보존 (elite)
    2. 나머지는 토너먼트 선택 + 교차 + 돌연변이로 생성
    """
    if not population:
        from .population import init_population
        return init_population(target_size)

    # 정렬 (fitness 내림차순)
    ranked = sorted(population, key=lambda g: g.fitness, reverse=True)

    # Elite 보존
    elite_count = max(1, int(target_size * ELITE_RATIO))
    elites = ranked[:elite_count]
    # elite의 세대 번호 업데이트
    for e in elites:
        e.generation = generation

    next_gen: list[PromptGenome] = list(elites)

    # 자식 생성
    while len(next_gen) < target_size:
        parent_a = tournament_select(ranked)
        parent_b = tournament_select(ranked)

        # 같은 부모면 다시 선택
        attempts = 0
        while parent_a.genome_id == parent_b.genome_id and attempts < 5:
            parent_b = tournament_select(ranked)
            attempts += 1

        child = uniform_crossover(parent_a, parent_b, generation)
        child = mutate(child, mutation_rate)
        next_gen.append(child)

    return next_gen[:target_size]
