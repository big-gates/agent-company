"""Improvement Analyzer -- analyzes rejected episodes and generates improvement suggestions."""

from __future__ import annotations

import json
import os
from collections import defaultdict
from datetime import datetime, timezone
from pathlib import Path


def analyze_rejections(workdir: str, min_rejections: int = 3) -> dict:
    """Analyze rejected episodes and generate improvement suggestions.

    Args:
        workdir: Project working directory
        min_rejections: Minimum rejections per category to trigger suggestions

    Returns:
        Dictionary with analysis results and improvement suggestions
    """
    learning_dir = Path(workdir) / ".agentCompany" / "learning-data"
    projects_dir = Path(os.path.expanduser("~")) / ".agentCompany" / "projects"

    rejected_episodes: list[dict] = []

    # Scan all project episode directories
    if projects_dir.exists():
        for project_dir in projects_dir.iterdir():
            if not project_dir.is_dir():
                continue
            departments_dir = project_dir / "departments"
            if not departments_dir.exists():
                continue
            for dept_dir in departments_dir.iterdir():
                episodes_dir = dept_dir / "episodes"
                if not episodes_dir.exists():
                    continue
                for ep_file in episodes_dir.glob("*.json"):
                    try:
                        with open(ep_file, encoding="utf-8") as f:
                            episode = json.load(f)
                        if episode.get("patch_accepted") is False:
                            rejected_episodes.append(episode)
                    except (json.JSONDecodeError, IOError):
                        continue

    # Group by category
    by_category: dict[str, list[dict]] = defaultdict(list)
    for ep in rejected_episodes:
        cat = ep.get("task_category", "uncategorized") or "uncategorized"
        by_category[cat].append(ep)

    # Generate suggestions
    suggestions: list[dict] = []
    for category, episodes in by_category.items():
        if len(episodes) < min_rejections:
            continue

        reasons = [
            ep.get("feedback_reason", "")
            for ep in episodes
            if ep.get("feedback_reason")
        ]

        suggestion: dict = {
            "category": category,
            "rejection_count": len(episodes),
            "reasons": reasons,
            "suggestion_type": "prompt_improvement",
            "description": f"Category '{category}' has {len(episodes)} rejected episodes.",
            "recommended_actions": [],
        }

        if reasons:
            suggestion["recommended_actions"].append(
                f"Address common feedback: {'; '.join(reasons[:5])}"
            )

        suggestion["recommended_actions"].append(
            f"Review and improve prompts for '{category}' tasks"
        )
        suggestion["recommended_actions"].append(
            "Consider model routing changes for this category"
        )

        suggestions.append(suggestion)

    result = {
        "analyzed_at": datetime.now(timezone.utc).isoformat(),
        "total_rejected": len(rejected_episodes),
        "categories_analyzed": len(by_category),
        "suggestions": suggestions,
    }

    # Write output
    output_dir = learning_dir
    output_dir.mkdir(parents=True, exist_ok=True)
    output_path = output_dir / "improvements.json"
    with open(output_path, "w", encoding="utf-8") as f:
        json.dump(result, f, indent=2)

    return result
