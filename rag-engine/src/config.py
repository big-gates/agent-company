"""knowledge-base/_rag-config/ YAML 로더."""

from __future__ import annotations

import os
from pathlib import Path
from typing import Any

import yaml

# knowledge-base/는 rag-engine/ 의 한 단계 위(루트)에 있다.
_REPO_ROOT = Path(__file__).parent.parent.parent
KB_ROOT = Path(os.environ.get("RAG_ENGINE_KB_ROOT", str(_REPO_ROOT / "knowledge-base")))
RAG_CONFIG_DIR = Path(os.environ.get("RAG_ENGINE_CONFIG_DIR", str(KB_ROOT / "_rag-config")))


def _load_yaml(path: Path) -> dict[str, Any]:
    with open(path, encoding="utf-8") as f:
        return yaml.safe_load(f) or {}


class RagConfig:
    """_rag-config/ 세 파일을 묶은 설정 컨테이너."""

    def __init__(self) -> None:
        self.domain_taxonomy: dict[str, Any] = _load_yaml(
            RAG_CONFIG_DIR / "domain-taxonomy.yaml"
        )
        self.chunking_rules: dict[str, Any] = _load_yaml(
            RAG_CONFIG_DIR / "chunking-rules.yaml"
        )
        self.index_manifest: dict[str, Any] = _load_yaml(
            RAG_CONFIG_DIR / "index-manifest.yaml"
        )

    # ── 편의 접근자 ──────────────────────────────────────────────

    @property
    def domains(self) -> dict[str, Any]:
        return self.domain_taxonomy.get("domains", {})

    @property
    def domain_priority(self) -> list[str]:
        return self.domain_taxonomy.get("domain_priority", list(self.domains.keys()))

    def chunking_for(self, domain: str) -> dict[str, Any]:
        """도메인별 청킹 파라미터. 없으면 defaults 반환."""
        rules = self.chunking_rules
        domain_rules = rules.get("domains", {}).get(domain, {})
        defaults = rules.get("defaults", {})
        return {**defaults, **domain_rules}

    def domain_directory(self, domain: str) -> Path:
        """도메인의 knowledge-base/ 하위 디렉토리 절대 경로."""
        rel = self.domains.get(domain, {}).get("directory", f"knowledge-base/{domain}/")
        # directory 값이 "knowledge-base/agents/" 형태이므로 "knowledge-base/" 제거
        rel_from_kb = rel.removeprefix("knowledge-base/")
        return KB_ROOT / rel_from_kb

    @property
    def context_header_config(self) -> dict[str, Any]:
        return self.chunking_rules.get("context_header_config", {})

    @property
    def summary_config(self) -> dict[str, Any]:
        return self.chunking_rules.get("summary_config", {})


# 싱글턴
_config: RagConfig | None = None


def get_config() -> RagConfig:
    global _config
    if _config is None:
        _config = RagConfig()
    return _config
