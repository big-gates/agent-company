#!/usr/bin/env python3
"""Learning Engine CLI - ML/RL 학습 데이터 파이프라인 + RL 학습/추론.

Usage:
    uv run --project learning-engine python -m learning_engine extract --workdir /path
    uv run --project learning-engine python -m learning_engine stats --workdir /path
    uv run --project learning-engine python -m learning_engine inspect --workdir /path
    uv run --project learning-engine python -m learning_engine train --workdir /path
    uv run --project learning-engine python -m learning_engine predict --workdir /path --state-json '{"file_count":5}'
"""

from __future__ import annotations

from pathlib import Path

import typer
from rich.console import Console
from rich.table import Table

from . import data_loader, feature_extractor, parquet_writer

app = typer.Typer(help="Learning Engine: ML 학습 데이터 파이프라인")
console = Console()


def _resolve_output_dir(workdir: str) -> Path:
    return Path(workdir) / ".agentCompany" / "learning-data"


@app.command()
def extract(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    limit: int = typer.Option(500, help="로드할 최대 에피소드 수"),
) -> None:
    """에피소드 + 메트릭 데이터를 feature/reward parquet 파일로 변환한다."""
    console.print(f"[bold blue]Loading episodes from {workdir}...[/]")
    episodes = data_loader.load_episodes(workdir, limit=limit)

    if not episodes:
        console.print("[yellow]No episodes found. Run some cycles first.[/]")
        raise typer.Exit(0)

    console.print(f"[green]Loaded {len(episodes)} episodes[/]")

    console.print("[bold blue]Loading metrics events...[/]")
    metrics = data_loader.load_metrics_events(workdir, limit=5000)
    console.print(f"[green]Loaded {len(metrics)} metric events[/]")

    console.print("[bold blue]Extracting features...[/]")
    features = feature_extractor.extract_all_features(episodes, metrics)
    console.print(f"[green]Extracted {len(features)} feature vectors[/]")

    output_dir = _resolve_output_dir(workdir)

    feat_path = parquet_writer.write_features_parquet(features, output_dir)
    console.print(f"[green]Features saved: {feat_path}[/]")

    reward_path = parquet_writer.write_rewards_parquet(features, output_dir)
    console.print(f"[green]Rewards saved: {reward_path}[/]")

    summary_path = parquet_writer.write_summary(features, output_dir)
    console.print(f"[green]Summary saved: {summary_path}[/]")

    console.print("[bold green]Feature extraction complete.[/]")


@app.command()
def stats(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
) -> None:
    """현재 학습 데이터 통계를 출력한다."""
    import json

    output_dir = _resolve_output_dir(workdir)
    summary_path = output_dir / "summary.json"

    if not summary_path.is_file():
        console.print("[yellow]No summary found. Run 'extract' first.[/]")
        raise typer.Exit(0)

    summary = json.loads(summary_path.read_text(encoding="utf-8"))

    table = Table(title="Learning Data Summary")
    table.add_column("Metric", style="cyan")
    table.add_column("Value", style="green")

    table.add_row("Total Episodes", str(summary.get("total_episodes", 0)))
    table.add_row("Success Count", str(summary.get("success_count", 0)))
    table.add_row("Failure Count", str(summary.get("failure_count", 0)))
    table.add_row("Success Rate", f"{summary.get('success_rate', 0):.1%}")
    table.add_row("Avg File Accuracy", f"{summary.get('avg_file_accuracy', 0):.2%}")
    table.add_row("Avg Reward", f"{summary.get('avg_reward', 0):.2f}")
    table.add_row("Avg Pre-Confidence", f"{summary.get('avg_pre_confidence', 0):.0f}")

    console.print(table)

    # Agent type 분포
    agent_dist = summary.get("agent_type_distribution", {})
    if agent_dist:
        agent_table = Table(title="Agent Type Distribution")
        agent_table.add_column("Agent Type", style="cyan")
        agent_table.add_column("Count", style="green")
        for at, count in sorted(agent_dist.items(), key=lambda x: -x[1]):
            agent_table.add_row(at, str(count))
        console.print(agent_table)

    # Failure kind 분포
    failure_dist = summary.get("failure_kind_distribution", {})
    if failure_dist:
        fail_table = Table(title="Failure Kind Distribution")
        fail_table.add_column("Failure Kind", style="cyan")
        fail_table.add_column("Count", style="red")
        for fk, count in sorted(failure_dist.items(), key=lambda x: -x[1]):
            fail_table.add_row(fk, str(count))
        console.print(fail_table)

    # Feature columns
    cols = summary.get("feature_columns", [])
    if cols:
        console.print(f"\n[bold]Feature columns ({len(cols)}):[/] {', '.join(cols)}")

    # Reward components
    comps = summary.get("reward_components", [])
    if comps:
        console.print(f"[bold]Reward formula:[/] {' + '.join(comps)}")

    # Parquet 파일 크기
    features_path = output_dir / "features.parquet"
    rewards_path = output_dir / "rewards.parquet"
    if features_path.is_file():
        size_kb = features_path.stat().st_size / 1024
        console.print(f"\n[dim]features.parquet: {size_kb:.1f} KB[/]")
    if rewards_path.is_file():
        size_kb = rewards_path.stat().st_size / 1024
        console.print(f"[dim]rewards.parquet: {size_kb:.1f} KB[/]")


@app.command()
def inspect(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    limit: int = typer.Option(10, help="표시할 최대 에피소드 수"),
) -> None:
    """최근 에피소드의 feature 벡터를 미리보기 한다."""
    episodes = data_loader.load_episodes(workdir, limit=limit)
    metrics = data_loader.load_metrics_events(workdir, limit=1000)

    if not episodes:
        console.print("[yellow]No episodes found.[/]")
        raise typer.Exit(0)

    features = feature_extractor.extract_all_features(episodes, metrics)

    table = Table(title=f"Recent {len(features)} Episodes (Feature Preview)")
    table.add_column("work_id", style="dim", max_width=12)
    table.add_column("agent", style="cyan")
    table.add_column("mode", style="blue")
    table.add_column("files", justify="right")
    table.add_column("conf", justify="right")
    table.add_column("success", style="green")
    table.add_column("accuracy", justify="right")
    table.add_column("reward", justify="right", style="yellow")

    for feat in features:
        reward = feature_extractor.compute_reward(feat)
        success_str = "O" if feat.get("success") else "X"
        success_style = "green" if feat.get("success") else "red"
        table.add_row(
            feat.get("work_id", "")[:12],
            feat.get("agent_type", ""),
            feat.get("execution_mode", ""),
            str(feat.get("file_count", 0)),
            str(feat.get("pre_confidence", 0)),
            f"[{success_style}]{success_str}[/]",
            f"{feat.get('file_accuracy', 0):.2f}",
            f"{reward:+.2f}",
        )

    console.print(table)

    # 수치 벡터 미리보기
    if features:
        vec = feature_extractor.features_to_numeric_vector(features[0])
        console.print(f"\n[bold]Numeric vector (first episode):[/] {[round(v, 3) for v in vec]}")
        console.print(f"[dim]Vector dimension: {len(vec)}[/]")


@app.command(name="export-dataset")
def export_dataset(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    limit: int = typer.Option(500, help="최대 에피소드 수"),
    format: str = typer.Option("jsonl", help="출력 형식 (jsonl)"),
) -> None:
    """에피소드 데이터를 JSONL 파일로 내보낸다 (trajectory, patch, preference)."""
    import json as json_mod

    console.print(f"[bold blue]Loading episodes from {workdir}...[/]")
    episodes = data_loader.load_episodes(workdir, limit=limit)

    if not episodes:
        console.print("[yellow]No episodes found. Run some tasks first.[/]")
        raise typer.Exit(0)

    console.print(f"[green]Loaded {len(episodes)} episodes[/]")

    output_dir = _resolve_output_dir(workdir)
    output_dir.mkdir(parents=True, exist_ok=True)
    output_path = output_dir / "dataset.jsonl"

    count = 0
    with open(output_path, "w", encoding="utf-8") as f:
        for ep in episodes:
            record: dict = {
                "type": "episode",
                "episode_id": ep.get("id", ""),
                "task_id": ep.get("task_id", ""),
                "task_title": ep.get("task_title", ""),
                "agent_id": ep.get("agent_id", ""),
                "outcome": ep.get("outcome", {}),
                "files_changed": ep.get("files_changed", []),
                "duration_sec": ep.get("duration_sec", 0),
            }

            # Trajectory data
            trajectory = ep.get("trajectory", [])
            if trajectory:
                record["trajectory"] = trajectory

            # Patch acceptance (preference signal)
            patch_accepted = ep.get("patch_accepted")
            if patch_accepted is not None:
                record["preference"] = {
                    "patch_accepted": patch_accepted,
                    "reviewer_decision": ep.get("reviewer_decision"),
                }

            f.write(json_mod.dumps(record, ensure_ascii=False) + "\n")
            count += 1

    console.print(f"[green]Exported {count} records to {output_path}[/]")

    # Stats
    with_trajectory = sum(1 for ep in episodes if ep.get("trajectory"))
    with_feedback = sum(1 for ep in episodes if ep.get("patch_accepted") is not None)
    console.print(f"  [dim]With trajectory: {with_trajectory}[/]")
    console.print(f"  [dim]With feedback: {with_feedback}[/]")
    console.print("[bold green]Dataset export complete.[/]")


@app.command(name="export-sft")
def export_sft(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    limit: int = typer.Option(500, help="최대 에피소드 수"),
) -> None:
    """성공 에피소드를 SFT(instruction/input/output) 형식으로 변환한다."""
    import json as json_mod

    console.print(f"[bold blue]Loading episodes from {workdir}...[/]")
    episodes = data_loader.load_episodes(workdir, limit=limit)

    if not episodes:
        console.print("[yellow]No episodes found. Run some tasks first.[/]")
        raise typer.Exit(0)

    output_dir = _resolve_output_dir(workdir)
    output_dir.mkdir(parents=True, exist_ok=True)
    output_path = output_dir / "dataset-sft.jsonl"

    count = 0
    with open(output_path, "w", encoding="utf-8") as f:
        for ep in episodes:
            outcome = ep.get("outcome", {})
            # Only include successful episodes
            if not isinstance(outcome, dict):
                continue
            if "Success" not in str(outcome.get("type", outcome.get("Success", ""))) and "success" not in str(outcome).lower():
                # Try checking for Success key directly
                if "Summary" not in str(outcome) and "summary" not in str(outcome):
                    continue

            task_title = ep.get("task_title", "")
            task_id = ep.get("task_id", "")
            files_changed = ep.get("files_changed", [])
            trajectory = ep.get("trajectory", [])

            # Build instruction from task
            instruction = task_title if task_title else f"Complete task {task_id}"

            # Build input from trajectory thinking events
            input_context = ""
            for event in trajectory:
                if isinstance(event, dict) and event.get("event_type") == "Thinking":
                    detail = event.get("detail", "")
                    if detail:
                        input_context += detail + "\n"

            # Build output from summary and file changes
            summary = ""
            if isinstance(outcome, dict):
                summary = outcome.get("summary", outcome.get("Success", {}).get("summary", ""))
                if isinstance(summary, dict):
                    summary = summary.get("summary", str(summary))

            output_parts = []
            if summary:
                output_parts.append(summary)
            if files_changed:
                output_parts.append(f"Files changed: {', '.join(files_changed)}")

            # Build tool-use data from trajectory
            tool_uses = []
            for event in trajectory:
                if isinstance(event, dict):
                    etype = event.get("event_type", "")
                    if etype in ("FileWrite", "CommandExecute"):
                        tool_uses.append({
                            "type": etype,
                            "detail": event.get("detail", ""),
                        })

            record = {
                "instruction": instruction,
                "input": input_context.strip() if input_context.strip() else "",
                "output": "\n".join(output_parts) if output_parts else "Task completed successfully.",
            }

            if tool_uses:
                record["tool_uses"] = tool_uses

            f.write(json_mod.dumps(record, ensure_ascii=False) + "\n")
            count += 1

    console.print(f"[green]Exported {count} SFT records to {output_path}[/]")
    total = len(episodes)
    rate = f"{count/total*100:.0f}%" if total > 0 else "0%"
    console.print(f"  [dim]Total episodes: {total}, successful: {count} ({rate})[/]")
    console.print("[bold green]SFT dataset export complete.[/]")


@app.command(name="export-dpo")
def export_dpo(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    limit: int = typer.Option(500, help="최대 에피소드 수"),
) -> None:
    """같은 태스크의 성공/실패 에피소드를 DPO(chosen/rejected) 쌍으로 변환한다."""
    import json as json_mod
    from collections import defaultdict

    console.print(f"[bold blue]Loading episodes from {workdir}...[/]")
    episodes = data_loader.load_episodes(workdir, limit=limit)

    if not episodes:
        console.print("[yellow]No episodes found. Run some tasks first.[/]")
        raise typer.Exit(0)

    # Group episodes by task_title (as proxy for same task type)
    by_title: dict[str, dict[str, list]] = defaultdict(lambda: {"success": [], "failed": []})

    for ep in episodes:
        title = ep.get("task_title", "")
        if not title:
            continue
        outcome = ep.get("outcome", {})
        outcome_str = str(outcome).lower()
        if "success" in outcome_str or "summary" in outcome_str:
            by_title[title]["success"].append(ep)
        elif "fail" in outcome_str or "error" in outcome_str:
            by_title[title]["failed"].append(ep)

    output_dir = _resolve_output_dir(workdir)
    output_dir.mkdir(parents=True, exist_ok=True)
    output_path = output_dir / "dataset-dpo.jsonl"

    count = 0
    with open(output_path, "w", encoding="utf-8") as f:
        for title, groups in by_title.items():
            successes = groups["success"]
            failures = groups["failed"]

            if not successes or not failures:
                continue

            # Create pairs: each success paired with each failure
            for success_ep in successes:
                for failed_ep in failures:
                    # Extract summaries
                    s_outcome = success_ep.get("outcome", {})
                    f_outcome = failed_ep.get("outcome", {})

                    chosen_summary = ""
                    if isinstance(s_outcome, dict):
                        chosen_summary = s_outcome.get("summary", s_outcome.get("Success", {}).get("summary", ""))
                        if isinstance(chosen_summary, dict):
                            chosen_summary = chosen_summary.get("summary", str(chosen_summary))

                    rejected_summary = ""
                    if isinstance(f_outcome, dict):
                        rejected_summary = f_outcome.get("reason", f_outcome.get("Failed", {}).get("reason", ""))
                        if isinstance(rejected_summary, dict):
                            rejected_summary = rejected_summary.get("reason", str(rejected_summary))

                    chosen_files = success_ep.get("files_changed", [])
                    rejected_files = failed_ep.get("files_changed", [])

                    chosen_text = chosen_summary or "Task completed successfully."
                    if chosen_files:
                        chosen_text += f"\nFiles: {', '.join(chosen_files)}"

                    rejected_text = rejected_summary or "Task failed."
                    if rejected_files:
                        rejected_text += f"\nFiles: {', '.join(rejected_files)}"

                    # Use patch_accepted as additional preference signal
                    s_accepted = success_ep.get("patch_accepted")
                    f_accepted = failed_ep.get("patch_accepted")

                    record = {
                        "prompt": title,
                        "chosen": chosen_text,
                        "rejected": rejected_text,
                    }

                    if s_accepted is not None:
                        record["chosen_accepted"] = s_accepted
                    if f_accepted is not None:
                        record["rejected_accepted"] = f_accepted

                    f.write(json_mod.dumps(record, ensure_ascii=False) + "\n")
                    count += 1

    console.print(f"[green]Exported {count} DPO pairs to {output_path}[/]")
    titles_with_pairs = sum(1 for g in by_title.values() if g["success"] and g["failed"])
    console.print(f"  [dim]Task types with pairs: {titles_with_pairs}[/]")
    console.print("[bold green]DPO dataset export complete.[/]")


@app.command()
def train(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    timesteps: int = typer.Option(10_000, help="총 학습 타임스텝 수"),
    export_onnx: bool = typer.Option(True, help="ONNX 모델도 내보내기"),
) -> None:
    """RL 오케스트레이터를 PPO로 학습한다."""
    console.print("[bold blue]Loading training data...[/]")
    episodes = data_loader.load_episodes(workdir, limit=500)
    metrics = data_loader.load_metrics_events(workdir, limit=5000)

    if len(episodes) < 5:
        console.print(
            f"[yellow]Not enough episodes ({len(episodes)}). Need at least 5.[/]"
        )
        raise typer.Exit(1)

    features = feature_extractor.extract_all_features(episodes, metrics)
    console.print(f"[green]Loaded {len(features)} episodes for training[/]")

    model_dir = _resolve_output_dir(workdir) / "models" / "orchestrator"

    console.print(f"[bold blue]Training PPO ({timesteps} timesteps)...[/]")
    try:
        from .rl.trainer import train_orchestrator, export_onnx as do_export_onnx

        model_path = train_orchestrator(
            features, model_dir, total_timesteps=timesteps, verbose=0
        )
        console.print(f"[green]Model saved: {model_path}[/]")

        if export_onnx:
            console.print("[bold blue]Exporting ONNX...[/]")
            onnx_path = do_export_onnx(model_path, model_dir)
            console.print(f"[green]ONNX exported: {onnx_path}[/]")

    except ImportError as e:
        console.print(
            f"[red]ML dependencies missing: {e}[/]\n"
            f"[dim]Install with: uv pip install 'learning-engine[ml]'[/]"
        )
        raise typer.Exit(1)

    console.print("[bold green]Training complete.[/]")


@app.command()
def predict(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    state_json: str = typer.Option(
        None, help="State JSON (없으면 최근 에피소드 기반 자동 생성)"
    ),
) -> None:
    """학습된 RL 모델로 오케스트레이션 추천을 생성한다."""
    import json as json_mod

    model_dir = _resolve_output_dir(workdir) / "models" / "orchestrator"

    if state_json:
        state = json_mod.loads(state_json)
    else:
        # 최근 에피소드에서 state 자동 추출
        episodes = data_loader.load_episodes(workdir, limit=1)
        metrics = data_loader.load_metrics_events(workdir, limit=500)
        if not episodes:
            console.print("[yellow]No episodes found.[/]")
            raise typer.Exit(1)
        features = feature_extractor.extract_all_features(episodes, metrics)
        state = features[0]
        console.print("[dim]Using latest episode as state input[/]")

    try:
        from .rl.inference import predict_auto

        result = predict_auto(model_dir, state)
    except ImportError:
        from .rl.inference import _fallback_heuristic

        result = _fallback_heuristic(state)
        result["source"] = "heuristic_fallback (ML deps not installed)"

    table = Table(title="RL Orchestration Recommendation")
    table.add_column("Parameter", style="cyan")
    table.add_column("Value", style="green")

    table.add_row("Agent Type", result.get("agent_type", "?"))
    table.add_row("Member Count", str(result.get("member_count", "?")))
    table.add_row("Timeout (sec)", str(result.get("timeout_sec", "?")))
    table.add_row("Retry Attempts", str(result.get("retry_attempts", "?")))
    if "source" in result:
        table.add_row("Source", result["source"])

    console.print(table)
    # JSON도 출력 (파이프라인 통합용)
    console.print(f"\n[dim]{json_mod.dumps(result, ensure_ascii=False)}[/]")


@app.command(name="train-quality")
def train_quality(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    epochs: int = typer.Option(100, help="학습 에폭 수"),
    do_export_onnx: bool = typer.Option(True, "--export-onnx", help="ONNX 내보내기"),
) -> None:
    """DL 품질 예측 모델을 학습한다."""
    console.print("[bold blue]Loading training data...[/]")
    episodes = data_loader.load_episodes(workdir, limit=500)
    metrics = data_loader.load_metrics_events(workdir, limit=5000)

    if len(episodes) < 3:
        console.print(
            f"[yellow]Not enough episodes ({len(episodes)}). Need at least 3.[/]"
        )
        raise typer.Exit(1)

    features = feature_extractor.extract_all_features(episodes, metrics)
    console.print(f"[green]Loaded {len(features)} episodes for training[/]")

    model_dir = _resolve_output_dir(workdir) / "models" / "quality"

    console.print(f"[bold blue]Training CycleOutcomePredictor ({epochs} epochs)...[/]")
    try:
        from .dl.trainer import train_quality_predictor, export_quality_onnx

        model_path = train_quality_predictor(
            features, model_dir, epochs=epochs, verbose=True
        )
        console.print(f"[green]Model saved: {model_path}[/]")

        if do_export_onnx:
            console.print("[bold blue]Exporting ONNX...[/]")
            onnx_path = export_quality_onnx(model_path, model_dir)
            console.print(f"[green]ONNX exported: {onnx_path}[/]")

    except ImportError as e:
        console.print(
            f"[red]ML dependencies missing: {e}[/]\n"
            f"[dim]Install with: uv pip install 'learning-engine[ml]'[/]"
        )
        raise typer.Exit(1)

    console.print("[bold green]Quality model training complete.[/]")


@app.command(name="evo-init")
def evo_init(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    pop_size: int = typer.Option(10, help="집단 크기"),
) -> None:
    """프롬프트 진화 초기 집단을 생성한다."""
    from .evo.evolver import initialize

    result = initialize(workdir, pop_size)
    console.print(f"[green]{result['status']}[/] — generation {result['generation']}, pop={result['population_size']}")


@app.command(name="evo-select")
def evo_select(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    work_id: str = typer.Option(..., help="작업 ID"),
    epsilon: float = typer.Option(0.2, help="탐색 확률"),
) -> None:
    """실행할 프롬프트 genome을 선택한다."""
    import json as json_mod

    from .evo.evolver import select_for_execution

    result = select_for_execution(workdir, work_id, epsilon)

    table = Table(title="Selected Prompt Genome")
    table.add_column("Gene", style="cyan")
    table.add_column("Value", style="green")

    table.add_row("Genome ID", result["genome_id"])
    table.add_row("Generation", str(result["generation"]))
    table.add_row("Fitness", f"{result['fitness']:.2f}")
    for gene_name, gene_val in result["genes"].items():
        table.add_row(f"  {gene_name}", gene_val)

    console.print(table)

    mods = result.get("modifiers", {})
    if mods:
        console.print("\n[bold]Active Modifiers:[/]")
        for k, v in mods.items():
            if v:
                console.print(f"  [cyan]{k}[/]: {v}")

    console.print(f"\n[dim]{json_mod.dumps(result, ensure_ascii=False)}[/]")


@app.command(name="evo-evolve")
def evo_evolve(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    mutation_rate: float = typer.Option(0.15, help="돌연변이 확률"),
) -> None:
    """에피소드 결과 기반으로 프롬프트 집단을 진화시킨다."""
    console.print("[bold blue]Loading episodes...[/]")
    episodes = data_loader.load_episodes(workdir, limit=200)
    if not episodes:
        console.print("[yellow]No episodes found.[/]")
        raise typer.Exit(1)

    console.print(f"[green]Loaded {len(episodes)} episodes[/]")
    console.print("[bold blue]Evolving population...[/]")

    from .evo.evolver import evolve

    result = evolve(workdir, episodes, mutation_rate=mutation_rate)

    if result["status"] == "insufficient_data":
        console.print(f"[yellow]{result['message']}[/]")
    else:
        console.print(f"[green]Evolution complete → generation {result['generation']}[/]")
        console.print(f"  Best genome: {result.get('new_best_genome_id', '?')}")
        console.print(f"  Prev best fitness: {result.get('prev_best_fitness', 0):.2f}")
        console.print(f"  Elite preserved: {result.get('elite_preserved', 0)}")


@app.command(name="evo-status")
def evo_status(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
) -> None:
    """프롬프트 진화 현재 상태를 출력한다."""
    from .evo.evolver import get_status

    status = get_status(workdir)

    if not status.get("initialized"):
        console.print("[yellow]Not initialized. Run 'evo-init' first.[/]")
        raise typer.Exit(0)

    table = Table(title=f"Prompt Evolution Status (Gen {status['generation']})")
    table.add_column("Metric", style="cyan")
    table.add_column("Value", style="green")

    table.add_row("Generation", str(status["generation"]))
    table.add_row("Population Size", str(status["population_size"]))
    table.add_row("Total Assignments", str(status["total_assignments"]))
    table.add_row("Best Fitness", f"{status['best_fitness']:.2f}")
    table.add_row("Avg Fitness", f"{status['avg_fitness']:.2f}")
    table.add_row("Worst Fitness", f"{status['worst_fitness']:.2f}")
    table.add_row("Best Genome", status["best_genome_id"])

    console.print(table)

    # Genome 상세
    genomes = status.get("genomes", [])
    if genomes:
        gen_table = Table(title="Population Ranking")
        gen_table.add_column("#", style="dim")
        gen_table.add_column("Genome ID", style="cyan")
        gen_table.add_column("Fitness", style="green", justify="right")
        gen_table.add_column("Episodes", justify="right")
        gen_table.add_column("Gen", justify="right")

        for i, g in enumerate(genomes):
            gen_table.add_row(
                str(i + 1),
                g["genome_id"],
                f"{g['fitness']:.2f}",
                str(g["episode_count"]),
                str(g["generation"]),
            )

        console.print(gen_table)

    # Best genome genes
    best_genes = status.get("best_genes", {})
    if best_genes:
        gene_table = Table(title="Best Genome Genes")
        gene_table.add_column("Gene", style="cyan")
        gene_table.add_column("Value", style="green")
        for k, v in best_genes.items():
            gene_table.add_row(k, v)
        console.print(gene_table)


@app.command(name="predict-quality")
def predict_quality(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
    state_json: str = typer.Option(
        None, help="State JSON (없으면 최근 에피소드 기반 자동 생성)"
    ),
) -> None:
    """DL 모델로 사이클 품질/성공 확률을 예측한다."""
    import json as json_mod

    model_dir = _resolve_output_dir(workdir) / "models" / "quality"

    if state_json:
        state = json_mod.loads(state_json)
    else:
        episodes = data_loader.load_episodes(workdir, limit=1)
        metrics = data_loader.load_metrics_events(workdir, limit=500)
        if not episodes:
            console.print("[yellow]No episodes found.[/]")
            raise typer.Exit(1)
        features = feature_extractor.extract_all_features(episodes, metrics)
        state = features[0]
        console.print("[dim]Using latest episode as state input[/]")

    try:
        from .dl.inference import predict_auto

        result = predict_auto(model_dir, state)
    except ImportError:
        from .dl.inference import _fallback_prediction

        result = _fallback_prediction(state)

    # 결과 테이블
    p = result.get("p_success", 0)
    risk = result.get("risk_level", "?")
    risk_style = {"low": "green", "medium": "yellow", "high": "red"}.get(risk, "white")

    table = Table(title="Quality Prediction")
    table.add_column("Metric", style="cyan")
    table.add_column("Value")

    table.add_row("P(Success)", f"[bold]{p:.1%}[/]")
    table.add_row("Quality Score", f"{result.get('quality_score', 0):.1f}/100")
    table.add_row("Risk Level", f"[{risk_style}]{risk}[/]")
    table.add_row("Predicted Failure", result.get("failure_kind", "?"))
    table.add_row("Failure Confidence", f"{result.get('failure_confidence', 0):.1%}")
    table.add_row("Est. Time (sec)", f"{result.get('est_time_sec', 0):.0f}")
    table.add_row("Recommendation", result.get("recommendation", ""))
    if "source" in result:
        table.add_row("Source", result["source"])

    console.print(table)
    console.print(f"\n[dim]{json_mod.dumps(result, ensure_ascii=False)}[/]")


@app.command(name="meta-analyze")
def meta_analyze(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
) -> None:
    """시스템 병목을 감지하고 Self-Directive를 생성한다."""
    console.print("[bold blue]Loading episodes for analysis...[/]")
    episodes = data_loader.load_episodes(workdir, limit=100)

    if len(episodes) < 5:
        console.print(f"[yellow]Not enough episodes ({len(episodes)}). Need at least 5.[/]")
        raise typer.Exit(0)

    console.print(f"[green]Loaded {len(episodes)} episodes[/]")

    from .meta.bottleneck_detector import detect_all
    from .meta.directive_generator import generate_directives, save_directives

    bottlenecks = detect_all(episodes)

    if not bottlenecks:
        console.print("[green]No bottlenecks detected. System is healthy.[/]")
        raise typer.Exit(0)

    # Bottleneck table
    bn_table = Table(title=f"Detected Bottlenecks ({len(bottlenecks)})")
    bn_table.add_column("#", style="dim")
    bn_table.add_column("Severity")
    bn_table.add_column("Category", style="cyan")
    bn_table.add_column("Title")

    for i, bn in enumerate(bottlenecks):
        sev_style = {"critical": "red bold", "warning": "yellow", "info": "dim"}.get(bn.severity, "white")
        bn_table.add_row(str(i + 1), f"[{sev_style}]{bn.severity}[/]", bn.category, bn.title)

    console.print(bn_table)

    # Generate directives
    directives = generate_directives(bottlenecks)

    if directives:
        meta_dir = _resolve_output_dir(workdir).parent / "learning-data" / "meta"
        save_directives(directives, meta_dir)

        dir_table = Table(title=f"Generated Self-Directives ({len(directives)})")
        dir_table.add_column("#", style="dim")
        dir_table.add_column("Priority")
        dir_table.add_column("Title", style="cyan")
        dir_table.add_column("Target Area")
        dir_table.add_column("Status")

        for i, d in enumerate(directives):
            pri_style = {"high": "red", "medium": "yellow", "low": "green"}.get(d.priority, "white")
            dir_table.add_row(
                str(i + 1),
                f"[{pri_style}]{d.priority}[/]",
                d.title,
                d.target_area,
                d.status,
            )

        console.print(dir_table)
        console.print(f"\n[dim]Saved to: {meta_dir / 'self-directives.json'}[/]")
    else:
        console.print("[dim]No actionable directives generated.[/]")


@app.command(name="meta-status")
def meta_status(
    workdir: str = typer.Option(..., help="프로젝트 워크디렉토리 경로"),
) -> None:
    """Self-Directive 및 A/B 테스트 현황을 출력한다."""
    from .meta.directive_generator import load_directives
    from .meta.ab_tester import get_all_tests

    meta_dir = _resolve_output_dir(workdir).parent / "learning-data" / "meta"
    directives = load_directives(meta_dir)
    tests = get_all_tests(meta_dir)

    if not directives and not tests:
        console.print("[yellow]No self-directives or A/B tests. Run 'meta-analyze' first.[/]")
        raise typer.Exit(0)

    if directives:
        table = Table(title="Self-Directives")
        table.add_column("ID", style="dim", max_width=16)
        table.add_column("Priority")
        table.add_column("Status")
        table.add_column("Title", style="cyan")
        table.add_column("Target")

        for d in directives:
            pri_style = {"high": "red", "medium": "yellow", "low": "green"}.get(d.priority, "white")
            status_style = {
                "pending_approval": "yellow", "approved": "green",
                "executed": "blue", "rejected": "dim",
            }.get(d.status, "white")
            table.add_row(
                d.directive_id, f"[{pri_style}]{d.priority}[/]",
                f"[{status_style}]{d.status}[/]", d.title, d.target_area,
            )
        console.print(table)

    if tests:
        test_table = Table(title="A/B Tests")
        test_table.add_column("Test ID", style="dim")
        test_table.add_column("Status")
        test_table.add_column("Baseline SR", justify="right")
        test_table.add_column("Treatment SR", justify="right")
        test_table.add_column("Improvement", justify="right")
        test_table.add_column("Verdict")

        for t in tests:
            verdict_style = {"merge": "green", "rollback": "red", "inconclusive": "yellow"}.get(t.verdict, "white")
            imp = f"{t.improvement:+.0%}p" if t.improvement else "-"
            test_table.add_row(
                t.test_id, t.status,
                f"{t.baseline_success_rate:.0%}", f"{t.treatment_success_rate:.0%}",
                imp, f"[{verdict_style}]{t.verdict}[/]" if t.verdict else "-",
            )
        console.print(test_table)


@app.command(name="auto-improve")
def auto_improve(
    workdir: str = typer.Option(".", help="Project working directory"),
    min_rejections: int = typer.Option(
        3, help="Minimum rejections before generating suggestions"
    ),
) -> None:
    """Analyze rejected episodes and generate improvement suggestions."""
    from learning_engine.improvement_analyzer import analyze_rejections

    console.print("[bold blue]Analyzing rejected episodes...[/]")
    result = analyze_rejections(workdir, min_rejections)

    console.print(f"[green]Analyzed {result['total_rejected']} rejected episodes[/]")
    console.print(
        f"[green]Generated {len(result['suggestions'])} improvement suggestions[/]"
    )

    if result["suggestions"]:
        table = Table(title="Improvement Suggestions")
        table.add_column("Category", style="cyan")
        table.add_column("Rejections", justify="right", style="red")
        table.add_column("Actions", style="yellow")
        for s in result["suggestions"]:
            table.add_row(
                s["category"],
                str(s["rejection_count"]),
                "; ".join(s["recommended_actions"][:2]),
            )
        console.print(table)

    output_path = (
        Path(workdir) / ".agentCompany" / "learning-data" / "improvements.json"
    )
    console.print(f"[dim]Output: {output_path}[/]")
    console.print("[bold green]Auto-improve analysis complete.[/]")


if __name__ == "__main__":
    app()
