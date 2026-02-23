use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
};

use tokio::process::Command;

use crate::domain::runtime::{
    entities::WorkTask,
    token_budget::{
        build_rag_query_for_stage, extract_rag_hint_line, normalize_stage_for_rag,
        rag_token_profile, truncate_with_ellipsis,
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
    let uv_binary = super::resolve_uv_binary_runtime()?;
    let profile = rag_token_profile(role, stage);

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
        .arg(profile.rag_top_k)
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
    let normalized = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| !line.starts_with("검색:"))
        .filter(|line| !line.starts_with("역할:"))
        .filter(|line| !line.starts_with("단계:"))
        .filter(|line| !line.starts_with("도메인:"))
        .collect::<Vec<_>>()
        .join("\n");
    if normalized.is_empty() || normalized.contains("결과 없음") {
        return None;
    }

    Some(truncate_with_ellipsis(
        &normalized,
        profile.rag_context_max_chars,
    ))
}

pub(super) async fn reindex_rag_history_domain(
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
) -> Result<String, String> {
    let resolved_root = rag_engine_root
        .cloned()
        .or_else(super::discover_rag_engine_root_runtime)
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
    let uv_binary = super::resolve_uv_binary_runtime().ok_or_else(|| {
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
        let status = super::format_exit_status_detail(&output.status);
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

pub(super) async fn build_llm_guideline_excerpt_with_rag(
    base_guideline: &str,
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
    stage: &str,
    role: &str,
    task: &WorkTask,
    cache: &mut HashMap<String, String>,
) -> String {
    let cache_key = format!("{}::{stage}::{role}", task.work_id);
    if let Some(cached) = cache.get(&cache_key) {
        return cached.clone();
    }

    let profile = rag_token_profile(role, stage);
    let base = base_guideline.to_string();
    let Some(rag_excerpt) =
        search_rag_context_excerpt(rag_engine_root, workdir, company_dir, stage, role, task).await
    else {
        cache.insert(cache_key, base.clone());
        return base;
    };

    let merged = format!("{base_guideline}\n\n## Runtime RAG Context\n{rag_excerpt}");
    let final_excerpt = truncate_with_ellipsis(&merged, profile.llm_guideline_max_chars);
    cache.insert(cache_key, final_excerpt.clone());
    final_excerpt
}

pub(super) async fn build_template_stage_message_with_rag(
    base_message: &str,
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
    stage: &str,
    role: &str,
    task: &WorkTask,
    cache: &mut HashMap<String, String>,
) -> (String, bool) {
    let cache_key = format!("template-rag::{}::{stage}::{role}", task.work_id);
    if let Some(cached) = cache.get(&cache_key) {
        return (cached.clone(), cached != base_message);
    }

    let profile = rag_token_profile(role, stage);
    let Some(rag_excerpt) =
        search_rag_context_excerpt(rag_engine_root, workdir, company_dir, stage, role, task).await
    else {
        let base = base_message.to_string();
        cache.insert(cache_key, base.clone());
        return (base, false);
    };

    let Some(hint) = extract_rag_hint_line(&rag_excerpt, profile.rag_hint_max_chars) else {
        let base = base_message.to_string();
        cache.insert(cache_key, base.clone());
        return (base, false);
    };

    let merged = truncate_with_ellipsis(
        &format!("{base_message} | RAG 힌트: {hint}"),
        profile.stage_message_max_chars,
    );
    cache.insert(cache_key, merged.clone());
    (merged, true)
}
