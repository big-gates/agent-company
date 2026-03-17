"""Dependency graph extractor — uses tree-sitter AST to extract import/use statements
and function call relationships, storing them as an adjacency list.

Supports: Rust (use), TypeScript (import), Python (import/from).
Output: data/dependency_graph.json
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from code_indexer import (
    EXTENSION_TO_LANGUAGE,
    _TREE_SITTER_AVAILABLE,
    _TS_LANGUAGES,
    _get_ts_language_key,
    detect_language,
)

if _TREE_SITTER_AVAILABLE:
    import tree_sitter as _ts


@dataclass
class DependencyGraph:
    """Adjacency list representation of code dependencies."""

    # file-level imports: source_file -> list of imported modules/paths
    imports: dict[str, list[str]] = field(default_factory=dict)
    # function call edges: caller (file::func) -> list of callee names
    calls: dict[str, list[str]] = field(default_factory=dict)

    def to_dict(self) -> dict:
        return {
            "imports": self.imports,
            "calls": self.calls,
        }

    def save(self, output_path: str) -> None:
        path = Path(output_path)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(self.to_dict(), indent=2, ensure_ascii=False), encoding="utf-8")


# ---------------------------------------------------------------------------
# Regex fallback for import extraction
# ---------------------------------------------------------------------------
import re

_IMPORT_PATTERNS: dict[str, list[re.Pattern[str]]] = {
    "rust": [
        re.compile(r"^\s*use\s+([\w:]+(?:::\{[^}]+\})?);"),
        re.compile(r"^\s*use\s+([\w:]+(?:::\*)?);"),
    ],
    "typescript": [
        re.compile(r"""^\s*import\s+.*?from\s+['"]([^'"]+)['"]"""),
        re.compile(r"""^\s*import\s+['"]([^'"]+)['"]"""),
        re.compile(r"""^\s*(?:const|let|var)\s+.*?=\s*require\(['"]([^'"]+)['"]\)"""),
    ],
    "python": [
        re.compile(r"^\s*import\s+([\w.]+)"),
        re.compile(r"^\s*from\s+([\w.]+)\s+import"),
    ],
}


def _extract_imports_regex(file_path: str, content: str, language: str) -> list[str]:
    """Extract import paths using regex."""
    patterns = _IMPORT_PATTERNS.get(language, [])
    imports: list[str] = []
    for line in content.split("\n"):
        for pat in patterns:
            m = pat.match(line)
            if m:
                imports.append(m.group(1))
                break
    return imports


# ---------------------------------------------------------------------------
# Tree-sitter based extraction
# ---------------------------------------------------------------------------

def _extract_imports_treesitter(
    file_path: str, content: str, language: str
) -> list[str]:
    """Extract import/use statements using tree-sitter."""
    ts_key = _get_ts_language_key(file_path, language)
    if ts_key is None or ts_key not in _TS_LANGUAGES:
        return _extract_imports_regex(file_path, content, language)

    ts_lang = _TS_LANGUAGES[ts_key]
    parser = _ts.Parser(ts_lang)
    tree = parser.parse(content.encode("utf-8"))

    imports: list[str] = []

    # Node types that represent imports per language
    import_types: dict[str, set[str]] = {
        "rust": {"use_declaration"},
        "typescript": {"import_statement"},
        "python": {"import_statement", "import_from_statement"},
    }

    target_types = import_types.get(language, set())

    def visit(node: Any) -> None:
        if node.type in target_types:
            if language == "rust":
                # Extract the path from use_declaration
                arg = node.child_by_field_name("argument")
                if arg:
                    imports.append(arg.text.decode("utf-8", errors="replace"))
            elif language == "typescript":
                source = node.child_by_field_name("source")
                if source:
                    text = source.text.decode("utf-8", errors="replace").strip("'\"")
                    imports.append(text)
            elif language == "python":
                if node.type == "import_statement":
                    name = node.child_by_field_name("name")
                    if name:
                        imports.append(name.text.decode("utf-8", errors="replace"))
                    else:
                        # Multiple imports: import a, b
                        for child in node.children:
                            if child.type == "dotted_name":
                                imports.append(child.text.decode("utf-8", errors="replace"))
                elif node.type == "import_from_statement":
                    module = node.child_by_field_name("module_name")
                    if module:
                        imports.append(module.text.decode("utf-8", errors="replace"))
            return  # Don't recurse into import nodes

        for child in node.children:
            visit(child)

    visit(tree.root_node)
    return imports


def _extract_calls_treesitter(
    file_path: str, content: str, language: str
) -> dict[str, list[str]]:
    """Extract function call relationships using tree-sitter."""
    ts_key = _get_ts_language_key(file_path, language)
    if ts_key is None or ts_key not in _TS_LANGUAGES:
        return {}

    ts_lang = _TS_LANGUAGES[ts_key]
    parser = _ts.Parser(ts_lang)
    tree = parser.parse(content.encode("utf-8"))

    # Map: function_name -> [callee_names]
    calls: dict[str, list[str]] = {}

    # Function definition node types per language
    func_types: dict[str, set[str]] = {
        "rust": {"function_item"},
        "typescript": {"function_declaration", "method_definition", "arrow_function"},
        "python": {"function_definition"},
    }

    target_func_types = func_types.get(language, set())

    def get_func_name(node: Any) -> str:
        name_node = node.child_by_field_name("name")
        if name_node:
            return name_node.text.decode("utf-8", errors="replace")
        return "<anonymous>"

    def collect_calls(node: Any, callees: list[str]) -> None:
        if node.type == "call_expression":
            func = node.child_by_field_name("function")
            if func:
                callees.append(func.text.decode("utf-8", errors="replace"))
        for child in node.children:
            # Don't descend into nested function definitions
            if child.type not in target_func_types:
                collect_calls(child, callees)

    def visit(node: Any) -> None:
        if node.type in target_func_types:
            func_name = get_func_name(node)
            callees: list[str] = []
            collect_calls(node, callees)
            if callees:
                key = f"{file_path}::{func_name}"
                calls[key] = list(set(callees))

        for child in node.children:
            visit(child)

    visit(tree.root_node)
    return calls


# ---------------------------------------------------------------------------
# Public API
# ---------------------------------------------------------------------------

def build_dependency_graph(
    source_dir: str,
    extensions: list[str] | None = None,
) -> DependencyGraph:
    """Build a dependency graph from source files in a directory."""
    if extensions is None:
        extensions = [".rs", ".ts", ".tsx", ".js", ".jsx", ".py"]

    source_path = Path(source_dir)
    if not source_path.is_dir():
        return DependencyGraph()

    graph = DependencyGraph()

    skip_dirs = {".git", "node_modules", "target", "__pycache__", ".venv", "dist", "build"}

    for ext in extensions:
        for file_path in source_path.rglob(f"*{ext}"):
            if any(p in skip_dirs for p in file_path.parts):
                continue
            try:
                content = file_path.read_text(encoding="utf-8", errors="ignore")
                relative = str(file_path.relative_to(source_path))
                language = detect_language(relative)
                if not language:
                    continue

                # Extract imports
                if _TREE_SITTER_AVAILABLE:
                    imports = _extract_imports_treesitter(relative, content, language)
                else:
                    imports = _extract_imports_regex(relative, content, language)

                if imports:
                    graph.imports[relative] = imports

                # Extract calls (tree-sitter only)
                if _TREE_SITTER_AVAILABLE:
                    calls = _extract_calls_treesitter(relative, content, language)
                    graph.calls.update(calls)

            except (OSError, UnicodeDecodeError):
                continue

    return graph


def extract_and_save(
    source_dir: str,
    output_path: str = "data/dependency_graph.json",
) -> DependencyGraph:
    """Build dependency graph and save to JSON."""
    graph = build_dependency_graph(source_dir)
    graph.save(output_path)
    return graph
