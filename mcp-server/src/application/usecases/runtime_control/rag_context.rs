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
        normalize_stage_for_rag, truncate_with_ellipsis,
    },
};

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

    let rag_data_dir = workdir.join(".agentCompany").join("rag-engine-data");
    let rag_docs_root = company_dir.join("knowledge-base");
    let output = Command::new(uv_binary)
        .arg("run")
        .arg("--project")
        .arg(rag_engine_root.to_string_lossy().to_string())
        .arg("--extra")
        .arg("local")
        .arg(cli_path.to_string_lossy().to_string())
        .arg("search")
        .arg(query)
        .arg("--role")
        .arg(role)
        .arg("--stage")
        .arg(rag_stage)
        .arg("--top-k")
        .arg(budget.rag_top_k.to_string())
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
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let compacted = compact_multiline_context(
        &raw,
        budget.rag_context_max_lines,
        budget.rag_context_line_max_chars,
    );
    if compacted.is_empty() || compacted.contains("결과 없음") {
        return None;
    }

    Some(truncate_with_ellipsis(
        &compacted,
        budget.rag_context_max_chars,
    ))
}

pub(super) async fn reindex_rag_history_domain(
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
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
    let output = Command::new(uv_binary)
        .arg("run")
        .arg("--project")
        .arg(resolved_root.to_string_lossy().to_string())
        .arg("--extra")
        .arg("local")
        .arg(cli_path.to_string_lossy().to_string())
        .arg("ingest")
        .arg("--domain")
        .arg("history")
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
        .map_err(|err| format!("uv run ingest failed: {}", err))?;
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
        return Err(detail);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let summary = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .rev()
        .find(|line| line.contains("인덱싱 완료") || line.contains("Dry-run 완료"))
        .unwrap_or("history domain reindex completed")
        .to_string();
    Ok(summary)
}

pub(super) struct RagStageContext<'a> {
    pub(super) rag_engine_root: Option<&'a PathBuf>,
    pub(super) workdir: &'a Path,
    pub(super) company_dir: &'a Path,
    pub(super) stage: &'a str,
    pub(super) role: &'a str,
    pub(super) task: &'a WorkTask,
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
        cache.insert(cache_key, base.clone());
        return base;
    };

    let merged = format!("{base_guideline}\n\n## Runtime RAG Context\n{rag_excerpt}");
    let final_excerpt = truncate_with_ellipsis(&merged, budget.llm_guideline_max_chars);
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
