#!/usr/bin/env python3
"""RAG Engine CLI - ingest | search | status."""

from __future__ import annotations

import sys
from pathlib import Path
from typing import Optional

import typer
from rich.console import Console
from rich.table import Table

# src/ 패키지를 경로에 추가
sys.path.insert(0, str(Path(__file__).parent))

app = typer.Typer(
    name="rag-engine",
    help="knowledge-base/ RAG 파이프라인 CLI",
    add_completion=False,
)
console = Console()


@app.command()
def ingest(
    domain: Optional[str] = typer.Option(
        None, "--domain", "-d", help="특정 도메인만 인덱싱 (예: agents, governance)"
    ),
    dry_run: bool = typer.Option(
        False, "--dry-run", help="파일 탐색만 (실제 인덱싱 없음)"
    ),
    mode: str = typer.Option(
        "hybrid",
        "--mode",
        "-m",
        help="인덱싱 모드 (hybrid | sparse)",
    ),
) -> None:
    """knowledge-base/ 전체 또는 특정 도메인을 인덱싱합니다."""
    from src.config import get_config
    from src.ingest import run_ingest
    from src.auth import (
        detect_embed_provider,
        detect_llm_provider,
        llm_cli_fallback_enabled,
        local_embedder_hf_error,
        local_embedder_hf_warning,
    )

    config = get_config()
    domains = [domain] if domain else list(config.domains.keys())
    normalized_mode = mode.strip().lower()
    if normalized_mode not in {"hybrid", "sparse"}:
        console.print("[red]mode는 hybrid|sparse 중 하나여야 합니다.[/red]")
        raise typer.Exit(2)

    try:
        embed_provider = detect_embed_provider()
        llm_provider = detect_llm_provider()
    except ValueError as e:
        console.print(f"\n[red]환경설정 오류: {e}[/red]")
        raise typer.Exit(2)

    console.print(f"\n[bold]RAG Engine — 인덱싱 시작[/bold]")
    console.print(f"  임베딩 프로바이더: [cyan]{embed_provider.value}[/cyan]")
    console.print(f"  컨텍스트 헤더: [cyan]{llm_provider.value}[/cyan]")
    console.print(f"  인덱싱 모드: [cyan]{normalized_mode}[/cyan]")
    console.print(f"  대상 도메인: [cyan]{', '.join(domains)}[/cyan]")
    if normalized_mode == "sparse":
        console.print("  [dim]sparse 모드: BM25 인덱스만 재생성하고 dense 임베딩은 생략합니다.[/dim]")
    if llm_provider.value == "none" and not llm_cli_fallback_enabled():
        console.print(
            "  [dim]컨텍스트 헤더 CLI fallback 비활성(기본값) — PATH 비의존 결정성 모드[/dim]"
        )
    if llm_provider.value.endswith("-cli"):
        console.print(
            "  [yellow]CLI fallback 활성화 상태입니다. 재현성 확보를 위해 "
            "RAG_ENGINE_CONTEXT_HEADER_PROVIDER 또는 API 키 기반 고정을 권장합니다.[/yellow]"
        )
    if normalized_mode == "hybrid":
        if hf_error := local_embedder_hf_error(embed_provider):
            console.print(f"  [red]{hf_error}[/red]")
            raise typer.Exit(2)
        if warning := local_embedder_hf_warning(embed_provider):
            console.print(f"  [yellow]{warning}[/yellow]")
    if dry_run:
        console.print("  [yellow]DRY RUN 모드 — 실제 인덱싱 없음[/yellow]")
    console.print()

    last_domain = [None]

    def progress_cb(dom: str, step: str, count: int) -> None:
        if dom != last_domain[0]:
            last_domain[0] = dom
            console.print(f"  [bold blue]{dom}[/bold blue]", end="")
        if step == "chunking":
            console.print(f" → 청킹 {count}개", end="")
        elif step == "headers":
            console.print(f" → 헤더 생성 중 ({count}개)...", end="")
        elif step == "embedding":
            console.print(f" → 임베딩 {count}개...", end="")

    try:
        stats_list = run_ingest(
            domains=domains,
            dry_run=dry_run,
            mode=normalized_mode,
            progress_cb=progress_cb,
        )
    except Exception as e:
        console.print(f"\n[red]오류: {e}[/red]")
        raise typer.Exit(1)

    console.print("\n")

    table = Table(title="인덱싱 결과", show_header=True)
    table.add_column("도메인", style="cyan")
    table.add_column("파일", justify="right")
    table.add_column("청크", justify="right")
    table.add_column("오류", justify="right")

    total_files = total_chunks = total_errors = 0
    for stats in stats_list:
        err_count = len(stats.errors)
        table.add_row(
            stats.domain,
            str(stats.files_processed),
            str(stats.chunks_created),
            f"[red]{err_count}[/red]" if err_count else "0",
        )
        total_files += stats.files_processed
        total_chunks += stats.chunks_created
        total_errors += err_count

    table.add_section()
    table.add_row("[bold]합계[/bold]", str(total_files), str(total_chunks), str(total_errors))
    console.print(table)

    if not dry_run:
        console.print(f"\n[green]✓ 인덱싱 완료 — 총 {total_chunks}개 청크[/green]")
    else:
        console.print(f"\n[yellow]Dry-run 완료 — {total_chunks}개 청크 예상[/yellow]")


@app.command()
def search(
    query: str = typer.Argument(..., help="검색 쿼리"),
    role: Optional[str] = typer.Option(
        None, "--role", "-r", help="역할 필터 (chief | lead | member)"
    ),
    stage: Optional[str] = typer.Option(
        None, "--stage", "-s", help="단계 필터 (plan | work | review | compound)"
    ),
    domain: Optional[str] = typer.Option(
        None, "--domain", "-d", help="도메인 필터 (agents | governance | ...)"
    ),
    mode: str = typer.Option(
        "hybrid",
        "--mode",
        "-m",
        help="검색 모드 (hybrid | sparse | dense)",
    ),
    top_k: int = typer.Option(5, "--top-k", "-k", help="반환 결과 수"),
) -> None:
    """knowledge-base/ 하이브리드 검색 (Dense + BM25 RRF)."""
    from src.search import HybridSearcher

    console.print(f"\n[bold]검색:[/bold] {query}")
    if role:
        console.print(f"  역할: [cyan]{role}[/cyan]")
    if stage:
        console.print(f"  단계: [cyan]{stage}[/cyan]")
    if domain:
        console.print(f"  도메인: [cyan]{domain}[/cyan]")
    console.print(f"  모드: [cyan]{mode}[/cyan]")
    console.print()

    try:
        searcher = HybridSearcher()
        results = searcher.search(
            query=query,
            top_k=top_k,
            role=role,
            stage=stage,
            domain=domain,
            mode=mode,
        )
    except Exception as e:
        console.print(f"[red]검색 오류: {e}[/red]")
        raise typer.Exit(1)

    if not results:
        console.print("[yellow]결과 없음 — 먼저 `ingest` 실행 후 재시도하세요.[/yellow]")
        raise typer.Exit(0)

    for i, r in enumerate(results, 1):
        meta = r.metadata
        domain_tag = meta.get("domain", "?")
        section = meta.get("section_path", "")
        source = meta.get("source_path", "")
        console.print(
            f"[bold cyan]{i}.[/bold cyan] "
            f"[bold]{section}[/bold] "
            f"[dim][{domain_tag}] {source}[/dim]"
        )
        console.print(
            f"   RRF: {r.rrf_score:.4f} "
            f"(dense #{r.dense_rank}, sparse #{r.sparse_rank})"
        )
        # 미리보기: 300자
        preview = r.document[:300].replace("\n", " ")
        console.print(f"   {preview}…\n")


@app.command(name="ingest-code")
def ingest_code(
    source_dir: str = typer.Option(..., "--source-dir", "-s", help="소스 코드 디렉토리 경로"),
    collection: str = typer.Option("code", "--collection", "-c", help="ChromaDB 컬렉션 이름"),
) -> None:
    """소스 코드 파일을 인덱싱하여 코드 검색용 RAG 청크를 생성합니다."""
    from code_indexer import index_directory

    console.print(f"\n[bold]RAG Engine — 코드 인덱싱[/bold]")
    console.print(f"  소스 디렉토리: [cyan]{source_dir}[/cyan]")
    console.print(f"  컬렉션: [cyan]{collection}[/cyan]\n")

    chunks = index_directory(source_dir)
    if not chunks:
        console.print("[yellow]추출된 코드 청크가 없습니다.[/yellow]")
        raise typer.Exit(0)

    # Summary by language
    lang_counts: dict[str, int] = {}
    type_counts: dict[str, int] = {}
    for chunk in chunks:
        lang_counts[chunk.language] = lang_counts.get(chunk.language, 0) + 1
        type_counts[chunk.symbol_type] = type_counts.get(chunk.symbol_type, 0) + 1

    table = Table(title="코드 인덱싱 결과", show_header=True)
    table.add_column("언어", style="cyan")
    table.add_column("청크 수", justify="right")
    for lang, count in sorted(lang_counts.items()):
        table.add_row(lang, str(count))
    table.add_section()
    table.add_row("[bold]합계[/bold]", str(len(chunks)))
    console.print(table)

    type_table = Table(title="심볼 유형별", show_header=True)
    type_table.add_column("유형", style="cyan")
    type_table.add_column("수", justify="right")
    for stype, count in sorted(type_counts.items()):
        type_table.add_row(stype, str(count))
    console.print(type_table)

    # Convert to documents for indexing
    documents = [chunk.to_document() for chunk in chunks]

    try:
        from src.auth import detect_embed_provider
        from src.embedder import get_embedder, embedder_dimension

        embed_provider = detect_embed_provider()
        embed_dim = embedder_dimension(embed_provider)
        embedder = get_embedder(embed_provider)

        from src.store import VectorStore

        vs = VectorStore(embed_dim, collection_name=collection)

        console.print(f"\n[bold blue]임베딩 생성 중 ({len(documents)}개 청크)...[/bold blue]")
        texts = [doc["content"] for doc in documents]
        ids = [doc["id"] for doc in documents]
        metadatas = [doc["metadata"] for doc in documents]

        embeddings = embedder.embed_batch(texts)
        vs.add(ids=ids, embeddings=embeddings, documents=texts, metadatas=metadatas)

        console.print(f"\n[green]✓ 코드 인덱싱 완료 — {len(chunks)}개 청크 저장[/green]")
    except Exception as e:
        console.print(f"\n[yellow]벡터 저장 건너뜀 (임베딩 오류): {e}[/yellow]")
        console.print(f"[green]✓ 코드 파싱 완료 — {len(chunks)}개 청크 추출[/green]")


@app.command(name="ingest-deps")
def ingest_deps(
    source_dir: str = typer.Option(..., "--source-dir", "-s", help="소스 코드 디렉토리 경로"),
    output: str = typer.Option("data/dependency_graph.json", "--output", "-o", help="출력 JSON 경로"),
) -> None:
    """소스 코드에서 의존성 그래프(import/use, 함수 호출)를 추출합니다."""
    from dependency_graph import extract_and_save

    console.print(f"\n[bold]RAG Engine — 의존성 그래프 추출[/bold]")
    console.print(f"  소스 디렉토리: [cyan]{source_dir}[/cyan]")
    console.print(f"  출력 경로: [cyan]{output}[/cyan]\n")

    try:
        graph = extract_and_save(source_dir, output)
    except Exception as e:
        console.print(f"[red]오류: {e}[/red]")
        raise typer.Exit(1)

    import_count = sum(len(v) for v in graph.imports.values())
    call_count = sum(len(v) for v in graph.calls.values())
    file_count = len(graph.imports)

    table = Table(title="의존성 그래프 결과", show_header=True)
    table.add_column("항목", style="cyan")
    table.add_column("수", justify="right")
    table.add_row("분석 파일", str(file_count))
    table.add_row("Import 관계", str(import_count))
    table.add_row("함수 호출 관계", str(call_count))
    console.print(table)

    console.print(f"\n[green]✓ 의존성 그래프 저장 완료 — {output}[/green]")


@app.command(name="map-tests")
def map_tests(
    source_dir: str = typer.Option(..., "--source-dir", "-s", help="소스 코드 디렉토리 경로"),
    output: str = typer.Option("data/test_source_map.json", "--output", "-o", help="출력 JSON 경로"),
) -> None:
    """테스트 파일과 소스 파일 간의 매핑을 생성합니다."""
    from test_source_mapper import extract_and_save

    console.print(f"\n[bold]RAG Engine — 테스트-소스 매핑[/bold]")
    console.print(f"  소스 디렉토리: [cyan]{source_dir}[/cyan]")
    console.print(f"  출력 경로: [cyan]{output}[/cyan]\n")

    try:
        mapping = extract_and_save(source_dir, output)
    except Exception as e:
        console.print(f"[red]오류: {e}[/red]")
        raise typer.Exit(1)

    verified = sum(1 for v in mapping.values() if v.get("verified"))
    unverified = len(mapping) - verified

    table = Table(title="테스트-소스 매핑 결과", show_header=True)
    table.add_column("항목", style="cyan")
    table.add_column("수", justify="right")
    table.add_row("테스트 파일", str(len(mapping)))
    table.add_row("매핑 확인됨", str(verified))
    table.add_row("후보만 있음", str(unverified))
    console.print(table)

    # Show per-language breakdown
    lang_counts: dict[str, int] = {}
    for v in mapping.values():
        lang = v.get("language", "unknown")
        lang_counts[lang] = lang_counts.get(lang, 0) + 1

    if lang_counts:
        lang_table = Table(title="언어별 테스트 파일", show_header=True)
        lang_table.add_column("언어", style="cyan")
        lang_table.add_column("수", justify="right")
        for lang, count in sorted(lang_counts.items()):
            lang_table.add_row(lang, str(count))
        console.print(lang_table)

    console.print(f"\n[green]✓ 테스트-소스 매핑 저장 완료 — {output}[/green]")


@app.command()
def status() -> None:
    """인덱스 상태 및 프로바이더 정보를 출력합니다."""
    from src.auth import (
        detect_embed_provider,
        detect_llm_provider,
        llm_cli_fallback_enabled,
        local_embedder_hf_error,
        local_embedder_hf_warning,
    )
    from src.embedder import check_embedder_requirements, embedder_dimension
    from src.store import BM25Store, VectorStore

    try:
        embed_provider = detect_embed_provider()
        llm_provider = detect_llm_provider()
    except ValueError as e:
        console.print(f"\n[red]환경설정 오류: {e}[/red]")
        raise typer.Exit(2)

    console.print("\n[bold]RAG Engine 상태[/bold]\n")

    # 프로바이더
    prov_table = Table(show_header=True)
    prov_table.add_column("구분")
    prov_table.add_column("프로바이더")
    prov_table.add_column("상태")

    embed_dim = embedder_dimension(embed_provider)
    hf_error = local_embedder_hf_error(embed_provider)
    embed_error = hf_error or check_embedder_requirements(embed_provider)
    embed_status = (
        f"[red]ERROR: {embed_error}[/red]"
        if embed_error
        else f"[green]OK[/green] (dim={embed_dim})"
    )

    prov_table.add_row("임베딩", embed_provider.value, embed_status)

    _llm_cli_tag = " [dim](CLI)[/dim]" if "cli" in llm_provider.value else ""
    _llm_active = llm_provider.value != "none"
    prov_table.add_row(
        "컨텍스트 헤더",
        llm_provider.value + _llm_cli_tag,
        "[green]OK[/green]" if _llm_active else "[yellow]비활성[/yellow]",
    )
    console.print(prov_table)
    if llm_provider.value == "none" and not llm_cli_fallback_enabled():
        console.print(
            "[dim]컨텍스트 헤더 CLI fallback 비활성(기본값) — PATH 비의존 결정성 모드[/dim]"
        )
    if not hf_error and (warning := local_embedder_hf_warning(embed_provider)):
        console.print(f"[yellow]{warning}[/yellow]")
    console.print()

    # 인덱스 통계
    try:
        vs = VectorStore(embed_dim)
        bm25 = BM25Store()
        vec_count = vs.count()
        bm25_count = bm25.count()
    except Exception as e:
        console.print(f"[red]인덱스 조회 실패: {e}[/red]")
        raise typer.Exit(1)

    idx_table = Table(show_header=True)
    idx_table.add_column("인덱스")
    idx_table.add_column("청크 수", justify="right")
    idx_table.add_row("ChromaDB (벡터)", str(vec_count))
    idx_table.add_row("BM25 (키워드)", str(bm25_count))
    console.print(idx_table)

    if vec_count == 0:
        console.print("\n[yellow]인덱스가 비어 있습니다. `ingest` 명령을 실행하세요.[/yellow]")
    else:
        console.print(f"\n[green]✓ 인덱스 준비 완료 ({vec_count}개 청크)[/green]")


if __name__ == "__main__":
    app()
