"""Prompt Evolution 추론 — Rust 서버에서 subprocess로 호출한다.

출력: {"genome_id": "abc12345", "genes": {...}, "modifiers": {...}}
"""

from __future__ import annotations

import json
import sys


def main() -> None:
    """CLI 진입점.

    Usage:
        # genome 선택 (실행 전)
        python -m learning_engine.evo.inference select --workdir /path --work-id work-123

        # 현재 최적 genome 조회
        python -m learning_engine.evo.inference best --workdir /path

        # 진화 실행
        python -m learning_engine.evo.inference evolve --workdir /path

        # 상태 조회
        python -m learning_engine.evo.inference status --workdir /path
    """
    import argparse

    parser = argparse.ArgumentParser(description="Prompt Evolution Inference")
    sub = parser.add_subparsers(dest="command", required=True)

    # select
    sel = sub.add_parser("select", help="실행할 genome 선택")
    sel.add_argument("--workdir", required=True)
    sel.add_argument("--work-id", required=True)
    sel.add_argument("--epsilon", type=float, default=0.2)

    # best
    best = sub.add_parser("best", help="최적 genome 조회")
    best.add_argument("--workdir", required=True)

    # evolve
    evo = sub.add_parser("evolve", help="진화 실행")
    evo.add_argument("--workdir", required=True)

    # status
    st = sub.add_parser("status", help="상태 조회")
    st.add_argument("--workdir", required=True)

    # init
    init_cmd = sub.add_parser("init", help="초기 집단 생성")
    init_cmd.add_argument("--workdir", required=True)
    init_cmd.add_argument("--pop-size", type=int, default=10)

    args = parser.parse_args()

    if args.command == "select":
        from .evolver import select_for_execution
        result = select_for_execution(args.workdir, args.work_id, args.epsilon)
        print(json.dumps(result, ensure_ascii=False))

    elif args.command == "best":
        from .evolver import get_status
        from .genome import PromptGenome, genome_to_prompt_modifiers
        from .population import load_population
        from .evolver import get_evo_dir

        evo_dir = get_evo_dir(args.workdir)
        gen, population = load_population(evo_dir)

        if not population:
            genome = PromptGenome.default()
        else:
            genome = max(population, key=lambda g: g.fitness)

        modifiers = genome_to_prompt_modifiers(genome)
        result = {
            "genome_id": genome.genome_id,
            "generation": genome.generation,
            "genes": genome.genes,
            "fitness": genome.fitness,
            "modifiers": modifiers,
        }
        print(json.dumps(result, ensure_ascii=False))

    elif args.command == "evolve":
        from .evolver import evolve
        from ..data_loader import load_episodes

        episodes = load_episodes(args.workdir, limit=200)
        result = evolve(args.workdir, episodes)
        print(json.dumps(result, ensure_ascii=False))

    elif args.command == "status":
        from .evolver import get_status
        result = get_status(args.workdir)
        print(json.dumps(result, ensure_ascii=False))

    elif args.command == "init":
        from .evolver import initialize
        result = initialize(args.workdir, pop_size=args.pop_size)
        print(json.dumps(result, ensure_ascii=False))


if __name__ == "__main__":
    main()
