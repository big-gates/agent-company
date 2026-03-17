#!/usr/bin/env python3
"""agentCompany CLI — manage projects, departments, and tasks from the terminal."""

from __future__ import annotations

import asyncio
import json
import sys
from typing import Optional

import httpx
import typer
from rich.console import Console
from rich.live import Live
from rich.panel import Panel
from rich.table import Table

app = typer.Typer(
    name="agentcompany",
    help="CLI for agentCompany — AI agent company management",
    no_args_is_help=True,
)
console = Console()

DEFAULT_BASE_URL = "http://127.0.0.1:4070"
WS_BASE_URL = "ws://127.0.0.1:4070"


def _base_url() -> str:
    import os
    return os.environ.get("AGENTCOMPANY_URL", DEFAULT_BASE_URL)


def _api(path: str) -> str:
    return f"{_base_url()}{path}"


def _get(path: str) -> dict:
    resp = httpx.get(_api(path), timeout=30)
    resp.raise_for_status()
    return resp.json()


def _post(path: str, data: dict | None = None) -> dict:
    resp = httpx.post(_api(path), json=data or {}, timeout=60)
    resp.raise_for_status()
    return resp.json()


# ---------------------------------------------------------------------------
# Projects
# ---------------------------------------------------------------------------

projects_app = typer.Typer(help="Manage projects")
app.add_typer(projects_app, name="projects")


@projects_app.command("list")
def projects_list() -> None:
    """List all projects."""
    data = _get("/api/v1/projects")
    projects = data.get("projects", [])

    if not projects:
        console.print("[yellow]No projects found.[/]")
        return

    table = Table(title="Projects")
    table.add_column("ID", style="dim", max_width=12)
    table.add_column("Name", style="cyan")
    table.add_column("Departments", justify="right")
    table.add_column("Autonomy", justify="right")

    for p in projects:
        proj = p.get("project", p)
        settings = proj.get("settings", {})
        table.add_row(
            proj.get("id", "")[:12],
            proj.get("name", ""),
            str(p.get("department_count", 0)),
            f"L{settings.get('autonomy_level', 0)}",
        )

    console.print(table)


@projects_app.command("create")
def projects_create(name: str = typer.Argument(..., help="Project name")) -> None:
    """Create a new project."""
    data = _post("/api/v1/projects", {"name": name})
    proj = data.get("project", data)
    console.print(f"[green]Created project:[/] {proj.get('id', '')} — {proj.get('name', '')}")


# ---------------------------------------------------------------------------
# Departments
# ---------------------------------------------------------------------------

departments_app = typer.Typer(help="Manage departments")
app.add_typer(departments_app, name="departments")


@departments_app.command("list")
def departments_list(
    project: str = typer.Option(..., "--project", "-p", help="Project ID"),
) -> None:
    """List departments in a project."""
    data = _get(f"/api/v1/projects/{project}/departments")
    depts = data.get("departments", [])

    if not depts:
        console.print("[yellow]No departments found.[/]")
        return

    table = Table(title="Departments")
    table.add_column("ID", style="dim", max_width=12)
    table.add_column("Name", style="cyan")
    table.add_column("Category")
    table.add_column("Agents", justify="right")
    table.add_column("Active Tasks", justify="right")

    for d in depts:
        dept = d.get("department", d)
        table.add_row(
            dept.get("id", "")[:12],
            dept.get("name", ""),
            dept.get("category", ""),
            str(d.get("agent_count", 0)),
            str(d.get("active_tasks", 0)),
        )

    console.print(table)


# ---------------------------------------------------------------------------
# Task
# ---------------------------------------------------------------------------

@app.command("task")
def run_task(
    description: str = typer.Argument(..., help="Task description"),
    project: str = typer.Option(..., "--project", "-p", help="Project ID"),
    dept: Optional[str] = typer.Option(None, "--dept", "-d", help="Department ID (auto-selects first if omitted)"),
    stream: bool = typer.Option(True, "--stream/--no-stream", help="Stream progress via WebSocket"),
) -> None:
    """Create and execute a task via chat interface."""
    payload: dict = {"message": description}
    if dept:
        payload["target_departments"] = [dept]

    console.print(f"[bold blue]Sending task to project {project}...[/]")
    result = _post(f"/api/v1/projects/{project}/chat", payload)

    task_ids = []
    tasks = result.get("tasks_created", [])
    for t in tasks:
        tid = t.get("task_id", t.get("id", ""))
        task_ids.append(tid)
        console.print(f"  [green]Task created:[/] {tid} → {t.get('department_id', '')[:12]}")

    if not stream or not task_ids:
        console.print(f"\n[dim]Response: {result.get('response', '')}[/]")
        return

    # Stream progress via WebSocket
    console.print("\n[bold]Streaming progress...[/] (Ctrl+C to stop)\n")
    asyncio.run(_stream_task_progress(project, set(task_ids)))


async def _stream_task_progress(project_id: str, task_ids: set[str]) -> None:
    """Connect to WebSocket and stream task progress."""
    try:
        import websockets
    except ImportError:
        console.print("[yellow]websockets not installed, skipping stream[/]")
        return

    ws_url = f"{WS_BASE_URL}/ws/projects/{project_id}"
    completed = set()

    try:
        async with websockets.connect(ws_url) as ws:
            async for raw in ws:
                try:
                    msg = json.loads(raw)
                except json.JSONDecodeError:
                    continue

                msg_type = msg.get("type", "")
                msg_task = msg.get("taskId", "")

                if msg_task not in task_ids:
                    continue

                if msg_type == "agent:stdout":
                    line = msg.get("line", "")
                    if line.strip():
                        console.print(f"  [dim]{line}[/]")
                elif msg_type == "task:activity":
                    activity = msg.get("message", "")
                    agent = msg.get("agentName", "")
                    console.print(f"  [cyan]{agent}[/]: {activity}")
                elif msg_type == "task:completed":
                    completed.add(msg_task)
                    result = msg.get("result", {})
                    summary = result.get("summary", "")
                    files = result.get("files_changed", [])
                    console.print(f"\n[green]Task {msg_task[:12]} completed[/]")
                    if summary:
                        console.print(f"  Summary: {summary[:200]}")
                    if files:
                        console.print(f"  Files: {', '.join(files[:10])}")
                    if completed >= task_ids:
                        break
                elif msg_type == "task:failed":
                    completed.add(msg_task)
                    console.print(f"\n[red]Task {msg_task[:12]} failed:[/] {msg.get('error', '')}")
                    if completed >= task_ids:
                        break
                elif msg_type == "task:waiting_for_input":
                    question = msg.get("question", "")
                    options = msg.get("options", [])
                    console.print(f"\n[yellow]Agent asks:[/] {question}")
                    for i, opt in enumerate(options, 1):
                        console.print(f"  {i}) {opt}")
                    # TODO: interactive response
                    console.print("[dim]Use the web UI to respond to this question.[/]")
                elif msg_type == "task:retrying":
                    console.print(f"  [yellow]Retrying ({msg.get('retryCount', '?')}/{msg.get('maxRetries', '?')})...[/]")

    except KeyboardInterrupt:
        console.print("\n[dim]Stream stopped.[/]")
    except Exception as e:
        console.print(f"[red]WebSocket error: {e}[/]")


# ---------------------------------------------------------------------------
# Status
# ---------------------------------------------------------------------------

@app.command("status")
def project_status(
    project: str = typer.Option(..., "--project", "-p", help="Project ID"),
) -> None:
    """Show project dashboard summary."""
    data = _get(f"/api/v1/projects/{project}/dashboard/summary")

    table = Table(title=f"Project Status")
    table.add_column("Metric", style="cyan")
    table.add_column("Value", style="green")

    table.add_row("Total Tasks", str(data.get("total_tasks", 0)))
    table.add_row("Active Tasks", str(data.get("active_tasks", 0)))
    table.add_row("Completed Today", str(data.get("completed_tasks_today", 0)))
    table.add_row("Failed Tasks", str(data.get("failed_tasks", 0)))
    table.add_row("Success Rate", f"{data.get('success_rate', 0):.1f}%")
    table.add_row("Departments", str(len(data.get("departments", []))))
    table.add_row("Autonomy Level", f"L{data.get('autonomy_level', 0)}")

    console.print(table)

    # Department breakdown
    depts = data.get("departments", [])
    if depts:
        dept_table = Table(title="Department Breakdown")
        dept_table.add_column("Name", style="cyan")
        dept_table.add_column("Active Tasks", justify="right")
        dept_table.add_column("Agents", justify="right")

        for d in depts:
            dept_table.add_row(
                d.get("name", ""),
                str(d.get("active_tasks", 0)),
                str(d.get("agent_count", len(d.get("agents", [])))),
            )

        console.print(dept_table)


# ---------------------------------------------------------------------------
# Webhook
# ---------------------------------------------------------------------------

@app.command("webhook")
def send_webhook(
    project: str = typer.Option(..., "--project", "-p", help="Project ID"),
    event_type: str = typer.Option("custom", "--type", "-t", help="Event type"),
    title: str = typer.Option(..., "--title", help="Event title"),
    body: str = typer.Option("", "--body", "-b", help="Event body/description"),
) -> None:
    """Send a webhook event to trigger task creation."""
    payload = {
        "source": "cli",
        "event_type": event_type,
        "payload": {
            "title": title,
            "body": body,
        },
    }
    result = _post(f"/api/v1/projects/{project}/webhooks/intake", payload)
    console.print(f"[green]Webhook sent:[/] {json.dumps(result, indent=2)}")


if __name__ == "__main__":
    app()
