"""Code file indexer — extracts symbols from source files using tree-sitter AST parsing.

Supports: .rs, .ts, .tsx, .py, .js, .jsx, .go, .java
Extracts: function/struct/class/impl/interface/method/const/static definitions as individual chunks.
Falls back to regex if tree-sitter is not installed.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

# ---------------------------------------------------------------------------
# Tree-sitter availability
# ---------------------------------------------------------------------------
_TREE_SITTER_AVAILABLE = False
_TS_LANGUAGES: dict[str, Any] = {}

try:
    import tree_sitter as _ts

    _TREE_SITTER_AVAILABLE = True

    # Try loading each language grammar; missing ones are silently skipped.
    _LANG_MODULES = {
        "rust": "tree_sitter_rust",
        "typescript": "tree_sitter_typescript",
        "python": "tree_sitter_python",
        "go": "tree_sitter_go",
        "java": "tree_sitter_java",
    }
    for lang_name, mod_name in _LANG_MODULES.items():
        try:
            mod = __import__(mod_name)
            if lang_name == "typescript":
                # tree-sitter-typescript exposes language_typescript() and language_tsx()
                _TS_LANGUAGES["typescript"] = _ts.Language(mod.language_typescript())
                _TS_LANGUAGES["tsx"] = _ts.Language(mod.language_tsx())
            else:
                _TS_LANGUAGES[lang_name] = _ts.Language(mod.language())
        except Exception:
            pass
except ImportError:
    pass


# ---------------------------------------------------------------------------
# CodeChunk dataclass
# ---------------------------------------------------------------------------
@dataclass
class CodeChunk:
    """A single code chunk extracted from a source file."""

    file_path: str
    symbol_name: str
    symbol_type: str  # "function", "struct", "class", "impl", "interface", "method", "const", "static"
    language: str
    start_line: int
    end_line: int
    content: str
    docstring: str = ""
    visibility: str = ""  # "pub", "export", "private", etc.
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
                "docstring": self.docstring,
                "visibility": self.visibility,
                "domain": "code",
                **self.metadata,
            },
        }


# ---------------------------------------------------------------------------
# Extension → language mapping
# ---------------------------------------------------------------------------
EXTENSION_TO_LANGUAGE = {
    ".rs": "rust",
    ".ts": "typescript",
    ".tsx": "typescript",
    ".js": "typescript",
    ".jsx": "typescript",
    ".py": "python",
    ".go": "go",
    ".java": "java",
}


def detect_language(file_path: str) -> str | None:
    """Detect programming language from file extension."""
    ext = Path(file_path).suffix.lower()
    return EXTENSION_TO_LANGUAGE.get(ext)


# ===================================================================
# Tree-sitter based extraction
# ===================================================================

# Mapping from tree-sitter node type to our symbol_type per language
_NODE_TYPE_MAP: dict[str, dict[str, str]] = {
    "rust": {
        "function_item": "function",
        "struct_item": "struct",
        "enum_item": "enum",
        "trait_item": "trait",
        "impl_item": "impl",
        "const_item": "const",
        "static_item": "static",
    },
    "typescript": {
        "function_declaration": "function",
        "class_declaration": "class",
        "interface_declaration": "interface",
        "method_definition": "method",
        "lexical_declaration": "const",  # const/let
    },
    "python": {
        "function_definition": "function",
        "class_definition": "class",
    },
    "go": {
        "function_declaration": "function",
        "method_declaration": "method",
        "type_declaration": "struct",
        "const_declaration": "const",
    },
    "java": {
        "method_declaration": "method",
        "class_declaration": "class",
        "interface_declaration": "interface",
        "enum_declaration": "enum",
        "constructor_declaration": "method",
        "field_declaration": "static",
    },
}


def _get_ts_language_key(file_path: str, language: str) -> str | None:
    """Return the key into _TS_LANGUAGES for the given file."""
    ext = Path(file_path).suffix.lower()
    if ext == ".tsx":
        return "tsx" if "tsx" in _TS_LANGUAGES else None
    return language if language in _TS_LANGUAGES else None


def _extract_name(node: Any) -> str:
    """Extract the name identifier from a tree-sitter node."""
    # Try common child field names
    for field_name in ("name", "declarator"):
        child = node.child_by_field_name(field_name)
        if child is not None:
            # For complex declarators, dig deeper
            if child.type in ("variable_declarator",):
                inner = child.child_by_field_name("name")
                if inner:
                    return inner.text.decode("utf-8", errors="replace")
            return child.text.decode("utf-8", errors="replace")

    # For impl_item in Rust: look for type child
    type_child = node.child_by_field_name("type")
    if type_child is not None:
        return type_child.text.decode("utf-8", errors="replace")

    # For lexical_declaration (const x = ...) in TS
    for child in node.children:
        if child.type == "variable_declarator":
            name_node = child.child_by_field_name("name")
            if name_node:
                return name_node.text.decode("utf-8", errors="replace")

    return "<anonymous>"


def _extract_visibility(node: Any, language: str, lines: list[str]) -> str:
    """Extract visibility modifier."""
    if language == "rust":
        for child in node.children:
            if child.type == "visibility_modifier":
                return child.text.decode("utf-8", errors="replace")
        return "private"
    elif language in ("typescript",):
        line = lines[node.start_point[0]] if node.start_point[0] < len(lines) else ""
        if "export " in line:
            return "export"
        return "private"
    elif language == "java":
        for child in node.children:
            if child.type == "modifiers":
                text = child.text.decode("utf-8", errors="replace")
                if "public" in text:
                    return "public"
                elif "protected" in text:
                    return "protected"
                elif "private" in text:
                    return "private"
        return "package"
    elif language == "go":
        name = _extract_name(node)
        if name and name[0].isupper():
            return "exported"
        return "unexported"
    return ""


def _extract_docstring(node: Any, language: str, lines: list[str]) -> str:
    """Extract docstring/comment preceding a node."""
    start_row = node.start_point[0]
    if start_row == 0:
        return ""

    doc_lines: list[str] = []
    row = start_row - 1
    while row >= 0:
        line = lines[row].strip()
        if language in ("rust",) and line.startswith("///"):
            doc_lines.insert(0, line.lstrip("/").strip())
        elif language in ("python",):
            # Python docstrings are inside the function; check first child
            for child in node.children:
                if child.type == "expression_statement":
                    for gc in child.children:
                        if gc.type == "string":
                            return gc.text.decode("utf-8", errors="replace").strip("\"' \n")
            break
        elif line.startswith("//"):
            doc_lines.insert(0, line.lstrip("/").strip())
        elif line.startswith("*") or line.startswith("/**"):
            doc_lines.insert(0, line.lstrip("/* ").rstrip("*/").strip())
        elif line == "":
            break
        else:
            break
        row -= 1

    return "\n".join(doc_lines)


def _is_arrow_function_const(node: Any) -> bool:
    """Check if a lexical_declaration is a const arrow function (TS)."""
    for child in node.children:
        if child.type == "variable_declarator":
            value = child.child_by_field_name("value")
            if value and value.type in ("arrow_function", "function"):
                return True
    return False


def _extract_chunks_treesitter(file_path: str, content: str, language: str) -> list[CodeChunk]:
    """Extract chunks using tree-sitter AST parsing."""
    ts_key = _get_ts_language_key(file_path, language)
    if ts_key is None:
        return []

    ts_lang = _TS_LANGUAGES[ts_key]
    parser = _ts.Parser(ts_lang)
    tree = parser.parse(content.encode("utf-8"))

    node_map = _NODE_TYPE_MAP.get(language, {})
    lines = content.split("\n")
    chunks: list[CodeChunk] = []

    def visit(node: Any) -> None:
        symbol_type = node_map.get(node.type)
        if symbol_type:
            # For TS lexical_declaration, only include if it's an arrow function
            if node.type == "lexical_declaration":
                if not _is_arrow_function_const(node):
                    # Still recurse children
                    for child in node.children:
                        visit(child)
                    return
                symbol_type = "function"

            name = _extract_name(node)
            start_line = node.start_point[0] + 1
            end_line = node.end_point[0] + 1

            # Limit chunk size
            if end_line - start_line > 100:
                end_line = start_line + 100 - 1

            chunk_content = "\n".join(lines[start_line - 1 : end_line])
            if not chunk_content.strip():
                for child in node.children:
                    visit(child)
                return

            docstring = _extract_docstring(node, language, lines)
            visibility = _extract_visibility(node, language, lines)

            chunks.append(
                CodeChunk(
                    file_path=file_path,
                    symbol_name=name,
                    symbol_type=symbol_type,
                    language=language,
                    start_line=start_line,
                    end_line=end_line,
                    content=chunk_content,
                    docstring=docstring,
                    visibility=visibility,
                )
            )

        for child in node.children:
            visit(child)

    visit(tree.root_node)
    return chunks


# ===================================================================
# Regex fallback (original implementation)
# ===================================================================

PATTERNS = {
    "rust": {
        "function": re.compile(r"^\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)"),
        "struct": re.compile(r"^\s*(?:pub\s+)?struct\s+(\w+)"),
        "impl": re.compile(r"^\s*impl(?:<[^>]+>)?\s+(\w+)"),
        "enum": re.compile(r"^\s*(?:pub\s+)?enum\s+(\w+)"),
        "trait": re.compile(r"^\s*(?:pub\s+)?trait\s+(\w+)"),
        "const": re.compile(r"^\s*(?:pub\s+)?const\s+(\w+)"),
        "static": re.compile(r"^\s*(?:pub\s+)?static\s+(\w+)"),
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
    "go": {
        "function": re.compile(r"^func\s+(\w+)"),
        "method": re.compile(r"^func\s+\([^)]+\)\s+(\w+)"),
        "struct": re.compile(r"^type\s+(\w+)\s+struct"),
        "interface": re.compile(r"^type\s+(\w+)\s+interface"),
        "const": re.compile(r"^const\s+(\w+)"),
    },
    "java": {
        "class": re.compile(r"^\s*(?:public\s+|private\s+|protected\s+)?(?:abstract\s+)?class\s+(\w+)"),
        "interface": re.compile(r"^\s*(?:public\s+)?interface\s+(\w+)"),
        "method": re.compile(
            r"^\s*(?:public|private|protected)\s+(?:static\s+)?(?:\w+(?:<[^>]+>)?)\s+(\w+)\s*\("
        ),
        "enum": re.compile(r"^\s*(?:public\s+)?enum\s+(\w+)"),
    },
}


def _extract_chunks_regex(file_path: str, content: str) -> list[CodeChunk]:
    """Extract code chunks using regex (fallback)."""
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
        for symbol_type, pattern in patterns.items():
            match = pattern.match(line)
            if match:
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

        if language in ("rust", "typescript", "go", "java"):
            brace_depth += line.count("{") - line.count("}")
            if (
                current_symbol
                and brace_depth <= current_symbol["brace_start"]
                and i > current_symbol["start_line"] - 1
            ):
                current_symbol["end_line"] = i + 1
                _finalize_chunk(current_symbol, lines, language, file_path, chunks)
                current_symbol = None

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
    if end - start > 100:
        end = start + 100
    content = "\n".join(lines[start:end])
    if content.strip():
        chunks.append(
            CodeChunk(
                file_path=file_path,
                symbol_name=symbol["name"],
                symbol_type=symbol["type"],
                language=language,
                start_line=symbol["start_line"],
                end_line=end,
                content=content,
            )
        )


# ===================================================================
# Public API
# ===================================================================

def extract_chunks(file_path: str, content: str) -> list[CodeChunk]:
    """Extract code chunks from source code. Uses tree-sitter if available, else regex."""
    language = detect_language(file_path)
    if not language:
        return []

    if _TREE_SITTER_AVAILABLE:
        ts_key = _get_ts_language_key(file_path, language)
        if ts_key and ts_key in _TS_LANGUAGES:
            chunks = _extract_chunks_treesitter(file_path, content, language)
            if chunks:
                return chunks
            # If tree-sitter returned nothing, fall through to regex

    return _extract_chunks_regex(file_path, content)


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
