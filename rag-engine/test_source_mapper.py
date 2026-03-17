"""Test-source mapper — maps test files to their corresponding source files.

Uses two strategies:
1. File name pattern matching (foo.rs ↔ foo_test.rs, foo.ts ↔ foo.test.ts, etc.)
2. Import-based mapping (tracks what test files import)

Output: data/test_source_map.json
"""

from __future__ import annotations

import json
import re
from pathlib import Path

from code_indexer import EXTENSION_TO_LANGUAGE, detect_language

# ---------------------------------------------------------------------------
# Test file detection patterns per language
# ---------------------------------------------------------------------------

# Test file name patterns: (test_pattern_regex, source_name_extractor)
_TEST_PATTERNS: dict[str, list[tuple[re.Pattern[str], str]]] = {
    "rust": [
        # foo_test.rs -> foo.rs
        (re.compile(r"^(.+)_test\.rs$"), r"\1.rs"),
        # tests/foo.rs -> src/foo.rs (convention)
        (re.compile(r"^tests/(.+)\.rs$"), r"src/\1.rs"),
    ],
    "typescript": [
        # foo.test.ts -> foo.ts
        (re.compile(r"^(.+)\.test\.tsx?$"), r"\1.ts"),
        # foo.spec.ts -> foo.ts
        (re.compile(r"^(.+)\.spec\.tsx?$"), r"\1.ts"),
        # __tests__/foo.ts -> foo.ts or ../foo.ts
        (re.compile(r"^(.+)/__tests__/(.+)\.tsx?$"), r"\1/\2.ts"),
    ],
    "python": [
        # test_foo.py -> foo.py
        (re.compile(r"^(.*/)?test_(.+)\.py$"), r"\1\2.py"),
        # tests/test_foo.py -> src/foo.py
        (re.compile(r"^tests/test_(.+)\.py$"), r"src/\1.py"),
        # foo_test.py -> foo.py
        (re.compile(r"^(.+)_test\.py$"), r"\1.py"),
    ],
    "go": [
        # foo_test.go -> foo.go
        (re.compile(r"^(.+)_test\.go$"), r"\1.go"),
    ],
    "java": [
        # FooTest.java -> Foo.java
        (re.compile(r"^(.*/)?(\w+)Test\.java$"), r"\1\2.java"),
        # FooTests.java -> Foo.java
        (re.compile(r"^(.*/)?(\w+)Tests\.java$"), r"\1\2.java"),
        # src/test/.../Foo.java -> src/main/.../Foo.java
        (re.compile(r"^(.*)/test/(.+)$"), r"\1/main/\2"),
    ],
}

# Patterns to detect if a file is a test file
_IS_TEST_FILE: list[re.Pattern[str]] = [
    re.compile(r"_test\.\w+$"),
    re.compile(r"\.test\.\w+$"),
    re.compile(r"\.spec\.\w+$"),
    re.compile(r"/test_[^/]+$"),
    re.compile(r"Test\.java$"),
    re.compile(r"Tests\.java$"),
    re.compile(r"/__tests__/"),
    re.compile(r"/tests?/"),
]

# Import patterns for test files
_IMPORT_PATTERNS: dict[str, list[re.Pattern[str]]] = {
    "rust": [
        re.compile(r"use\s+(?:crate|super)::([\w:]+)"),
    ],
    "typescript": [
        re.compile(r"""import\s+.*?from\s+['"](\.[^'"]+)['"]"""),
        re.compile(r"""require\(['"](\.[^'"]+)['"]\)"""),
    ],
    "python": [
        re.compile(r"from\s+([\w.]+)\s+import"),
        re.compile(r"import\s+([\w.]+)"),
    ],
}


def is_test_file(file_path: str) -> bool:
    """Check if a file is a test file based on naming patterns."""
    return any(pat.search(file_path) for pat in _IS_TEST_FILE)


def _match_by_name(file_path: str, language: str) -> list[str]:
    """Try to find source file by test file name pattern."""
    patterns = _TEST_PATTERNS.get(language, [])
    candidates: list[str] = []
    for pat, replacement in patterns:
        m = pat.match(file_path)
        if m:
            source = pat.sub(replacement, file_path)
            # Clean up empty prefix from group replacement
            source = source.lstrip("/")
            if source.startswith("None"):
                source = source[4:]
            candidates.append(source)
    return candidates


def _extract_imports(file_path: str, content: str, language: str) -> list[str]:
    """Extract import targets from a test file."""
    patterns = _IMPORT_PATTERNS.get(language, [])
    imports: list[str] = []
    for line in content.split("\n"):
        for pat in patterns:
            m = pat.search(line)
            if m:
                imports.append(m.group(1))
    return imports


def build_test_source_map(
    source_dir: str,
    extensions: list[str] | None = None,
) -> dict[str, dict]:
    """Build a mapping from test files to their source files.

    Returns:
        Dict mapping test_file -> {
            "source_candidates": [list of candidate source files],
            "imports": [list of imports in the test file],
            "language": str,
        }
    """
    if extensions is None:
        extensions = list(EXTENSION_TO_LANGUAGE.keys())

    source_path = Path(source_dir)
    if not source_path.is_dir():
        return {}

    skip_dirs = {".git", "node_modules", "target", "__pycache__", ".venv", "dist", "build"}

    # First pass: collect all source files for existence checking
    all_files: set[str] = set()
    for ext in extensions:
        for fp in source_path.rglob(f"*{ext}"):
            if any(p in skip_dirs for p in fp.parts):
                continue
            all_files.add(str(fp.relative_to(source_path)))

    # Second pass: process test files
    test_map: dict[str, dict] = {}

    for relative in sorted(all_files):
        if not is_test_file(relative):
            continue

        language = detect_language(relative)
        if not language:
            continue

        # Name-based matching
        candidates = _match_by_name(relative, language)
        # Filter to candidates that actually exist
        verified = [c for c in candidates if c in all_files]

        # Import-based matching
        full_path = source_path / relative
        try:
            content = full_path.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            content = ""

        imports = _extract_imports(relative, content, language)

        test_map[relative] = {
            "source_candidates": verified if verified else candidates,
            "imports": imports,
            "language": language,
            "verified": bool(verified),
        }

    return test_map


def extract_and_save(
    source_dir: str,
    output_path: str = "data/test_source_map.json",
) -> dict[str, dict]:
    """Build test-source map and save to JSON."""
    mapping = build_test_source_map(source_dir)
    path = Path(output_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(mapping, indent=2, ensure_ascii=False), encoding="utf-8")
    return mapping
