use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
};

use tokio::process::Command;

use crate::domain::runtime::{
    context_budget_policy::runtime_context_budget,
    entities::WorkTask,
    rag_context_policy::{
        build_rag_query_for_stage, compact_multiline_context, extract_rag_hint_line,
        normalize_stage_for_rag, recommended_rag_top_k_for_stage, truncate_with_ellipsis,
    },
};

const RAG_SEARCH_MODE_HYBRID: &str = "hybrid";
const RAG_SEARCH_MODE_SPARSE: &str = "sparse";

fn env_flag(name: &str, default: bool) -> bool {
    std::env::var(name)
        .ok()
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(default)
}

fn rag_bm25_first_enabled() -> bool {
    env_flag("AGENT_COMPANY_RAG_BM25_FIRST", true)
}

fn compact_search_output(raw: &str, max_lines: usize, max_line_chars: usize) -> Option<String> {
    let compacted = compact_multiline_context(raw, max_lines, max_line_chars);
    if compacted.is_empty() || compacted.contains("결과 없음") {
        return None;
    }
    Some(compacted)
}

struct RagSearchRequest<'a> {
    uv_binary: &'a Path,
    rag_engine_root: &'a Path,
    cli_path: &'a Path,
    query: &'a str,
    role: &'a str,
    rag_stage: &'a str,
    top_k: usize,
    rag_data_dir: &'a Path,
    rag_docs_root: &'a Path,
}

async fn run_rag_search(request: &RagSearchRequest<'_>, mode: &str) -> Option<String> {
    let output = Command::new(request.uv_binary)
        .arg("run")
        .arg("--project")
        .arg(request.rag_engine_root.to_string_lossy().to_string())
        .arg("--extra")
        .arg("local")
        .arg(request.cli_path.to_string_lossy().to_string())
        .arg("search")
        .arg(request.query)
        .arg("--role")
        .arg(request.role)
        .arg("--stage")
        .arg(request.rag_stage)
        .arg("--mode")
        .arg(mode)
        .arg("--top-k")
        .arg(request.top_k.to_string())
        .env(
            "RAG_ENGINE_DATA_DIR",
            request.rag_data_dir.to_string_lossy().to_string(),
        )
        .env(
            "RAG_ENGINE_KB_ROOT",
            request.rag_docs_root.to_string_lossy().to_string(),
        )
        .env("NO_COLOR", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(super) async fn search_rag_context_excerpt(
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
    stage: &str,
    role: &str,
    task: &WorkTask,
) -> Option<String> {
    let rag_stage = normalize_stage_for_rag(stage)?;
    let rag_engine_root = rag_engine_root?;
    let cli_path = rag_engine_root.join("cli.py");
    if !cli_path.exists() {
        return None;
    }
    let uv_binary = super::runtime_environment::resolve_uv_binary_runtime()?;
    let budget = runtime_context_budget(role, stage);

    let query = build_rag_query_for_stage(task, role, stage);
    if query.is_empty() {
        return None;
    }
    let recommended_top_k = recommended_rag_top_k_for_stage(role, stage);
    let top_k = budget.rag_top_k.max(recommended_top_k);

    let rag_data_dir = workdir.join(".agentCompany").join("rag-engine-data");
    let rag_docs_root = company_dir.join("knowledge-base");
    let request = RagSearchRequest {
        uv_binary: &uv_binary,
        rag_engine_root,
        cli_path: &cli_path,
        query: &query,
        role,
        rag_stage,
        top_k,
        rag_data_dir: &rag_data_dir,
        rag_docs_root: &rag_docs_root,
    };
    if rag_bm25_first_enabled()
        && let Some(raw_sparse) = run_rag_search(&request, RAG_SEARCH_MODE_SPARSE).await
        && let Some(compacted) = compact_search_output(
            &raw_sparse,
            budget.rag_context_max_lines,
            budget.rag_context_line_max_chars,
        )
    {
        return Some(truncate_with_ellipsis(
            &compacted,
            budget.rag_context_max_chars,
        ));
    }

    let raw_hybrid = run_rag_search(&request, RAG_SEARCH_MODE_HYBRID).await?;
    let compacted = compact_search_output(
        &raw_hybrid,
        budget.rag_context_max_lines,
        budget.rag_context_line_max_chars,
    )?;
    Some(truncate_with_ellipsis(
        &compacted,
        budget.rag_context_max_chars,
    ))
}

async fn run_rag_ingest(
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
    domain: Option<&str>,
) -> Result<String, String> {
    let resolved_root = rag_engine_root
        .cloned()
        .or_else(super::runtime_environment::discover_rag_engine_root_runtime)
        .ok_or_else(|| {
            "rag-engine root unresolved (set AGENT_COMPANY_RAG_ENGINE_ROOT or install ~/.agentCompany/rag-engine/<version>)"
                .to_string()
        })?;
    let cli_path = resolved_root.join("cli.py");
    if !cli_path.exists() {
        return Err(format!(
            "rag-engine cli.py not found: {}",
            cli_path.to_string_lossy()
        ));
    }

    let rag_data_dir = workdir.join(".agentCompany").join("rag-engine-data");
    let rag_docs_root = company_dir.join("knowledge-base");
    if !rag_docs_root.exists() {
        return Err(format!(
            "kb root not found for reindex: {}",
            rag_docs_root.to_string_lossy()
        ));
    }
    let uv_binary = super::runtime_environment::resolve_uv_binary_runtime().ok_or_else(|| {
        "uv binary unresolved (set AGENT_COMPANY_UV_BIN or install uv in PATH)".to_string()
    })?;
    let reindex_mode = super::runtime_environment::resolve_rag_reindex_mode_runtime();
    let mut command = Command::new(uv_binary);
    command
        .arg("run")
        .arg("--project")
        .arg(resolved_root.to_string_lossy().to_string());
    if reindex_mode.requires_local_extra() {
        command.arg("--extra").arg("local");
    }
    let mut ingest = command
        .arg(cli_path.to_string_lossy().to_string())
        .arg("ingest");
    if let Some(domain) = domain {
        ingest = ingest.arg("--domain").arg(domain);
    }
    let output = ingest
        .arg("--mode")
        .arg(reindex_mode.as_str())
        .env(
            "RAG_ENGINE_DATA_DIR",
            rag_data_dir.to_string_lossy().to_string(),
        )
        .env(
            "RAG_ENGINE_KB_ROOT",
            rag_docs_root.to_string_lossy().to_string(),
        )
        .env("NO_COLOR", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|err| {
            format!(
                "uv run ingest failed (mode={}, domain={}): {}",
                reindex_mode.as_str(),
                domain.unwrap_or("all"),
                err
            )
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let status = super::runtime_environment::format_exit_status_detail(&output.status);
        let detail = if stderr.is_empty() {
            status
        } else {
            format!(
                "{status}, stderr={}",
                truncate_with_ellipsis(stderr.as_str(), 400)
            )
        };
        return Err(format!("mode={}, {}", reindex_mode.as_str(), detail));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let summary = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .rev()
        .find(|line| line.contains("인덱싱 완료") || line.contains("Dry-run 완료"))
        .unwrap_or_else(|| {
            if let Some(domain) = domain {
                if domain == "history" {
                    "history domain reindex completed"
                } else {
                    "domain reindex completed"
                }
            } else {
                "knowledge-base reindex completed"
            }
        })
        .to_string();
    Ok(summary)
}

pub(super) async fn reindex_rag_history_domain(
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
) -> Result<String, String> {
    run_rag_ingest(rag_engine_root, workdir, company_dir, Some("history")).await
}

pub(super) async fn reindex_rag_knowledge_base(
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
) -> Result<String, String> {
    run_rag_ingest(rag_engine_root, workdir, company_dir, None).await
}

pub(super) struct RagStageContext<'a> {
    pub(super) rag_engine_root: Option<&'a PathBuf>,
    pub(super) workdir: &'a Path,
    pub(super) company_dir: &'a Path,
    pub(super) stage: &'a str,
    pub(super) role: &'a str,
    pub(super) task: &'a WorkTask,
}

// Phase 56: RAG + KB parallel search — read KB README alongside RAG query to reduce latency.
async fn read_kb_overview(company_dir: &Path, stage: &str) -> Option<String> {
    // Read the most relevant KB doc for this stage directly (no RAG latency)
    let kb_root = company_dir.join("knowledge-base");
    let candidates: &[&str] = match stage {
        "PLAN" => &[
            "governance/org-chart.md",
            "README.md",
            "operations/session-management.md",
        ],
        "WORK" => &["technical/README.md", "README.md"],
        "REVIEW" => &["governance/approval-rules.md", "README.md"],
        "COMPOUND" => &["governance/charter.md", "README.md"],
        _ => &["README.md"],
    };
    for candidate in candidates {
        let path = kb_root.join(candidate);
        if let Ok(content) = tokio::fs::read_to_string(&path).await {
            let trimmed = content.trim();
            if !trimmed.is_empty() {
                let excerpt = truncate_with_ellipsis(trimmed, 800);
                return Some(format!("[KB/{candidate}]\n{excerpt}"));
            }
        }
    }
    None
}

pub(super) async fn build_llm_guideline_excerpt_with_rag(
    base_guideline: &str,
    context: &RagStageContext<'_>,
    cache: &mut HashMap<String, String>,
) -> String {
    let cache_key = format!(
        "{}::{}::{}",
        context.task.work_id, context.stage, context.role
    );
    if let Some(cached) = cache.get(&cache_key) {
        return cached.clone();
    }

    let budget = runtime_context_budget(context.role, context.stage);
    let base = base_guideline.to_string();

    // Phase 56: RAG + KB parallel search — run both in parallel to reduce latency
    let (rag_result, kb_result) = tokio::join!(
        search_rag_context_excerpt(
            context.rag_engine_root,
            context.workdir,
            context.company_dir,
            context.stage,
            context.role,
            context.task,
        ),
        read_kb_overview(context.company_dir, context.stage),
    );

    // RAG takes priority; KB is appended as secondary context block
    let combined = match (rag_result, kb_result) {
        (Some(rag_excerpt), Some(kb_overview)) => {
            format!(
                "{base_guideline}\n\n## Runtime RAG Context\n{rag_excerpt}\n\n## KB Direct Context\n{kb_overview}"
            )
        }
        (Some(rag_excerpt), None) => {
            format!("{base_guideline}\n\n## Runtime RAG Context\n{rag_excerpt}")
        }
        (None, Some(kb_overview)) => {
            format!("{base_guideline}\n\n## KB Direct Context\n{kb_overview}")
        }
        (None, None) => {
            cache.insert(cache_key, base.clone());
            return base;
        }
    };

    let final_excerpt = truncate_with_ellipsis(&combined, budget.llm_guideline_max_chars);
    cache.insert(cache_key, final_excerpt.clone());
    final_excerpt
}

pub(super) async fn build_template_stage_message_with_rag(
    base_message: &str,
    context: &RagStageContext<'_>,
    cache: &mut HashMap<String, String>,
) -> (String, bool) {
    let cache_key = format!(
        "template-rag::{}::{}::{}",
        context.task.work_id, context.stage, context.role
    );
    if let Some(cached) = cache.get(&cache_key) {
        return (cached.clone(), cached != base_message);
    }

    let budget = runtime_context_budget(context.role, context.stage);
    let Some(rag_excerpt) = search_rag_context_excerpt(
        context.rag_engine_root,
        context.workdir,
        context.company_dir,
        context.stage,
        context.role,
        context.task,
    )
    .await
    else {
        let base = base_message.to_string();
        cache.insert(cache_key, base.clone());
        return (base, false);
    };

    let Some(hint) = extract_rag_hint_line(&rag_excerpt, budget.rag_hint_max_chars) else {
        let base = base_message.to_string();
        cache.insert(cache_key, base.clone());
        return (base, false);
    };

    let merged = truncate_with_ellipsis(
        &format!("{base_message} | RAG 힌트: {hint}"),
        budget.stage_message_max_chars,
    );
    cache.insert(cache_key, merged.clone());
    (merged, true)
}
