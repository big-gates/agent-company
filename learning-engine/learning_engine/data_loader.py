"""experience-store 및 metrics 데이터를 로드하는 모듈."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any


def _company_dir(workdir: str | Path) -> Path:
    return Path(workdir) / ".agentCompany"


def load_episodes(workdir: str | Path, limit: int = 500) -> list[dict[str, Any]]:
    """experience-store/*.json 파일을 최신순으로 로드한다."""
    store_dir = _company_dir(workdir) / "experience-store"
    if not store_dir.is_dir():
        return []

    files = sorted(
        [f for f in store_dir.iterdir() if f.suffix == ".json" and f.name != "expertise-scores.json" and f.name != "learned-verifications.json"],
        key=lambda f: f.name,
        reverse=True,
    )[:limit]

    episodes: list[dict[str, Any]] = []
    for fp in files:
        try:
            data = json.loads(fp.read_text(encoding="utf-8"))
            episodes.append(data)
        except (json.JSONDecodeError, OSError):
            continue
    return episodes


def load_metrics_events(workdir: str | Path, limit: int = 2000) -> list[dict[str, Any]]:
    """metrics NDJSON 파일들에서 이벤트를 최신순으로 로드한다."""
    metrics_dir = _company_dir(workdir) / "logs" / "metrics"
    if not metrics_dir.is_dir():
        # legacy single file fallback
        legacy = _company_dir(workdir) / "logs" / "metrics.ndjson"
        if legacy.is_file():
            return _parse_ndjson(legacy, limit)
        return []

    # segmented metrics: metrics-*.ndjson
    seg_files = sorted(
        [f for f in metrics_dir.iterdir() if f.name.startswith("metrics-") and f.suffix == ".ndjson"],
        key=lambda f: f.name,
        reverse=True,
    )

    events: list[dict[str, Any]] = []
    for fp in seg_files:
        if len(events) >= limit:
            break
        events.extend(_parse_ndjson(fp, limit - len(events)))
    return events


def _parse_ndjson(path: Path, limit: int) -> list[dict[str, Any]]:
    """NDJSON 파일에서 최대 limit개 이벤트를 파싱한다."""
    events: list[dict[str, Any]] = []
    try:
        lines = path.read_text(encoding="utf-8").strip().splitlines()
        for line in reversed(lines):
            if len(events) >= limit:
                break
            line = line.strip()
            if not line:
                continue
            try:
                events.append(json.loads(line))
            except json.JSONDecodeError:
                continue
    except OSError:
        pass
    return events


def load_expertise_scores(workdir: str | Path) -> dict[str, Any]:
    """expertise-scores.json을 로드한다."""
    path = _company_dir(workdir) / "experience-store" / "expertise-scores.json"
    if not path.is_file():
        return {}
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, OSError):
        return {}


def load_learned_verifications(workdir: str | Path) -> list[str]:
    """learned-verifications.json을 로드한다."""
    path = _company_dir(workdir) / "experience-store" / "learned-verifications.json"
    if not path.is_file():
        return []
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        return data if isinstance(data, list) else []
    except (json.JSONDecodeError, OSError):
        return []
