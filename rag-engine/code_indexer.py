"""Code file indexer — extracts symbols from source files and creates RAG-friendly chunks.

Supports: .rs, .ts, .tsx, .py, .js, .jsx
Extracts: function/struct/class/impl definitions as individual chunks
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path


@dataclass
class CodeChunk:
    """A single code chunk extracted from a source file."""
    file_path: str
    symbol_name: str
    symbol_type: str  # "function", "struct", "class", "impl", "interface", "method"
    language: str
    start_line: int
    end_line: int
    content: str
    metadata: dict = field(default_factory=dict)

    def to_document(self) -> dict:
        """Convert to a document suitable for RAG indexing."""
        return {
            "id": f"{self.file_path}::{self.symbol_name}",
            "content": self.content,
            "metadata": {
                "file_path": self.file_path,
                "symbol_name": self.symbol_name,
                "symbol_type": self.symbol_type,
                "language": self.language,
                "start_line": self.start_line,
                "end_line": self.end_line,
                "domain": "code",
                **self.metadata,
            },
        }


# Language-specific regex patterns for symbol extraction
PATTERNS = {
    "rust": {
        "function": re.compile(r"^\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)"),
        "struct": re.compile(r"^\s*(?:pub\s+)?struct\s+(\w+)"),
        "impl": re.compile(r"^\s*impl(?:<[^>]+>)?\s+(\w+)"),
        "enum": re.compile(r"^\s*(?:pub\s+)?enum\s+(\w+)"),
        "trait": re.compile(r"^\s*(?:pub\s+)?trait\s+(\w+)"),
    },
    "typescript": {
        "function": re.compile(r"^\s*(?:export\s+)?(?:async\s+)?function\s+(\w+)"),
        "class": re.compile(r"^\s*(?:export\s+)?class\s+(\w+)"),
        "interface": re.compile(r"^\s*(?:export\s+)?interface\s+(\w+)"),
        "const_fn": re.compile(r"^\s*(?:export\s+)?const\s+(\w+)\s*=\s*(?:async\s+)?\("),
    },
    "python": {
        "function": re.compile(r"^(?:async\s+)?def\s+(\w+)"),
        "class": re.compile(r"^class\s+(\w+)"),
    },
}

EXTENSION_TO_LANGUAGE = {
    ".rs": "rust",
    ".ts": "typescript",
    ".tsx": "typescript",
    ".js": "typescript",
    ".jsx": "typescript",
    ".py": "python",
}


def detect_language(file_path: str) -> str | None:
    """Detect programming language from file extension."""
    ext = Path(file_path).suffix.lower()
    return EXTENSION_TO_LANGUAGE.get(ext)


def extract_chunks(file_path: str, content: str) -> list[CodeChunk]:
    """Extract code chunks (functions, structs, classes) from source code."""
    language = detect_language(file_path)
    if not language:
        return []

    patterns = PATTERNS.get(language, {})
    if not patterns:
        return []

    lines = content.split("\n")
    chunks: list[CodeChunk] = []
    current_symbol: dict | None = None
    brace_depth = 0

    for i, line in enumerate(lines):
        # Check for new symbol definitions
        for symbol_type, pattern in patterns.items():
            match = pattern.match(line)
            if match:
                # Save previous symbol if any
                if current_symbol:
                    _finalize_chunk(current_symbol, lines, language, file_path, chunks)

                current_symbol = {
                    "name": match.group(1),
                    "type": symbol_type.replace("const_fn", "function"),
                    "start_line": i + 1,
                    "brace_start": brace_depth,
                    "indent_start": len(line) - len(line.lstrip()),
                }
                break

        # Track brace depth for Rust/TS
        if language in ("rust", "typescript"):
            brace_depth += line.count("{") - line.count("}")
            if (
                current_symbol
                and brace_depth <= current_symbol["brace_start"]
                and i > current_symbol["start_line"] - 1
            ):
                current_symbol["end_line"] = i + 1
                _finalize_chunk(current_symbol, lines, language, file_path, chunks)
                current_symbol = None

    # Finalize last symbol
    if current_symbol:
        current_symbol["end_line"] = len(lines)
        _finalize_chunk(current_symbol, lines, language, file_path, chunks)

    return chunks


def _finalize_chunk(
    symbol: dict,
    lines: list[str],
    language: str,
    file_path: str,
    chunks: list[CodeChunk],
) -> None:
    end = symbol.get("end_line", len(lines))
    start = symbol["start_line"] - 1
    # Limit chunk size to 100 lines
    if end - start > 100:
        end = start + 100
    content = "\n".join(lines[start:end])
    if content.strip():
        chunks.append(CodeChunk(
            file_path=file_path,
            symbol_name=symbol["name"],
            symbol_type=symbol["type"],
            language=language,
            start_line=symbol["start_line"],
            end_line=end,
            content=content,
        ))


def index_directory(source_dir: str, extensions: list[str] | None = None) -> list[CodeChunk]:
    """Recursively index source files in a directory."""
    if extensions is None:
        extensions = list(EXTENSION_TO_LANGUAGE.keys())

    source_path = Path(source_dir)
    if not source_path.is_dir():
        return []

    all_chunks: list[CodeChunk] = []
    for ext in extensions:
        for file_path in source_path.rglob(f"*{ext}"):
            # Skip common non-source directories
            parts = file_path.parts
            if any(
                p in (".git", "node_modules", "target", "__pycache__", ".venv", "dist", "build")
                for p in parts
            ):
                continue
            try:
                content = file_path.read_text(encoding="utf-8", errors="ignore")
                relative = str(file_path.relative_to(source_path))
                chunks = extract_chunks(relative, content)
                all_chunks.extend(chunks)
            except (OSError, UnicodeDecodeError):
                continue

    return all_chunks
