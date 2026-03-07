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


if __name__ == "__main__":
    app()
