use std::path::{Path, PathBuf};

use chrono::Utc;
use tokio::fs;

use crate::{
    application::{errors::ApplicationError, ports::outbound::RuntimeUserAgent},
    domain::runtime::{
        context_budget_policy::runtime_context_budget, entities::WorkTask,
        rag_context_policy::truncate_with_ellipsis,
    },
};

pub(super) fn stage_history_subdirectory(stage: &str) -> Option<&'static str> {
    match stage {
        "PLAN" => Some("plans"),
        "WORK" | "COMPOUND" => Some("solutions"),
        "REVIEW" => Some("reviews"),
        _ => None,
    }
}

fn yaml_quoted(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

async fn list_output_artifact_files(output_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut pending_dirs = vec![output_dir.to_path_buf()];

    while let Some(current_dir) = pending_dirs.pop() {
        let mut entries = match fs::read_dir(&current_dir).await {
            Ok(value) => value,
            Err(_) => continue,
        };

        loop {
            let next = match entries.next_entry().await {
                Ok(value) => value,
                Err(_) => break,
            };
            let Some(entry) = next else {
                break;
            };
            let path = entry.path();
            let file_type = match entry.file_type().await {
                Ok(value) => value,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                pending_dirs.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }

            if let Ok(relative) = path.strip_prefix(output_dir) {
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }

    files.sort();
    files
}

pub(super) async fn archive_stage_record_to_history(
    workdir: &Path,
    task: &WorkTask,
    stage: &str,
    selected_agents: &[RuntimeUserAgent],
    operating_mode: &str,
    policy_hash: &str,
) -> Result<Option<PathBuf>, ApplicationError> {
    let Some(history_subdir) = stage_history_subdirectory(stage) else {
        return Ok(None);
    };

    let stage_lower = stage.to_lowercase();
    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let timestamp_slug = now.format("%Y%m%d-%H%M%S%3f").to_string();
    let history_root = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history")
        .join(history_subdir);
    fs::create_dir_all(&history_root).await?;

    let file_name = format!("{}-{}-{}.md", timestamp_slug, task.work_id, stage_lower);
    let history_path = history_root.join(file_name);

    let author = if selected_agents.len() == 1 {
        selected_agents[0].id.clone()
    } else if selected_agents.is_empty() {
        "system".to_string()
    } else {
        "multi-agent".to_string()
    };
    let operating_mode_tag = operating_mode.trim().to_lowercase();

    let mut markdown = String::new();
    markdown.push_str("---\n");
    markdown.push_str(&format!("date: {}\n", yaml_quoted(&date)));
    markdown.push_str(&format!("author: {}\n", yaml_quoted(&author)));
    markdown.push_str(&format!("cycle: {}\n", yaml_quoted(stage)));
    markdown.push_str(&format!("goal_id: {}\n", yaml_quoted(&task.work_id)));
    markdown.push_str("status: \"completed\"\n");
    markdown.push_str("tags:\n");
    markdown.push_str("  - \"runtime-auto-archive\"\n");
    markdown.push_str(&format!("  - {}\n", yaml_quoted(&stage_lower)));
    markdown.push_str(&format!("  - {}\n", yaml_quoted(&operating_mode_tag)));
    markdown.push_str("---\n\n");

    markdown.push_str(&format!(
        "# {} {} 기록\n\n",
        task.work_id,
        stage.trim().to_uppercase()
    ));
    markdown.push_str(&format!(
        "- taskTitle: {}\n",
        task.title.replace('\n', " ").trim()
    ));
    markdown.push_str(&format!(
        "- riskLevel: {}\n",
        super::normalize_task_risk(task)
    ));
    markdown.push_str(&format!("- operatingMode: {}\n", operating_mode));
    markdown.push_str(&format!("- policyHash: {}\n", policy_hash));
    markdown.push_str(&format!("- archivedAt: {}\n\n", now.to_rfc3339()));

    if selected_agents.is_empty() {
        markdown.push_str("## Agents\n\n- system\n\n");
    } else {
        markdown.push_str("## Agents\n\n");
        for agent in selected_agents {
            markdown.push_str(&format!("- `{}` ({})\n", agent.id, agent.org_level));
        }
        markdown.push('\n');
    }

    let history_excerpt_limit = selected_agents
        .iter()
        .map(|agent| {
            runtime_context_budget(agent.org_level.as_str(), stage).history_output_excerpt_max_chars
        })
        .max()
        .unwrap_or_else(|| runtime_context_budget("lead", stage).history_output_excerpt_max_chars);

    let mut wrote_agent_artifacts = false;
    for agent in selected_agents {
        let output_dir = workdir
            .join(".agentCompany")
            .join("work")
            .join(&task.work_id)
            .join(stage_lower.as_str())
            .join(&agent.id);
        if !output_dir.exists() {
            continue;
        }
        wrote_agent_artifacts = true;

        markdown.push_str(&format!("## Artifact `{}`\n\n", agent.id));

        let artifact_files = list_output_artifact_files(&output_dir).await;
        if artifact_files.is_empty() {
            markdown.push_str("- files: (none)\n\n");
        } else {
            markdown.push_str("### Files\n\n");
            for file in artifact_files {
                markdown.push_str(&format!("- `{}`\n", file));
            }
            markdown.push('\n');
        }

        let output_path = output_dir.join("output.md");
        let output_excerpt = match fs::read_to_string(&output_path).await {
            Ok(value) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(truncate_with_ellipsis(trimmed, history_excerpt_limit))
                }
            }
            Err(_) => None,
        };
        if let Some(text) = output_excerpt {
            markdown.push_str("### output.md (excerpt)\n\n");
            markdown.push_str("```text\n");
            markdown.push_str(&text);
            if !text.ends_with('\n') {
                markdown.push('\n');
            }
            markdown.push_str("```\n\n");
        } else {
            markdown.push_str("### output.md\n\n- not found or empty\n\n");
        }
    }

    if !wrote_agent_artifacts {
        markdown.push_str("## Artifacts\n\n- outputDir artifact not found for this stage.\n");
    }

    fs::write(&history_path, markdown).await?;
    Ok(Some(history_path))
}

/// work_id에 해당하는 모든 history 파일(plans/solutions/reviews)을 수집한다.
pub(super) async fn collect_history_files_for_work(
    workdir: &Path,
    work_id: &str,
) -> Vec<(String, String)> {
    let history_root = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history");

    let subdirs = ["plans", "solutions", "reviews"];
    let mut result = Vec::new();

    for subdir in &subdirs {
        let dir = history_root.join(subdir);
        if !dir.exists() {
            continue;
        }

        let mut entries = match fs::read_dir(&dir).await {
            Ok(e) => e,
            Err(_) => continue,
        };

        loop {
            let entry = match entries.next_entry().await {
                Ok(Some(e)) => e,
                _ => break,
            };
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !file_name.ends_with(".md") || file_name == "README.md" {
                continue;
            }
            if !file_name.contains(work_id) {
                continue;
            }
            if let Ok(content) = fs::read_to_string(entry.path()).await {
                result.push((file_name, content));
            }
        }
    }

    result.sort_by(|a, b| a.0.cmp(&b.0));
    result
}

/// 마크다운 요약 파일에서 제목을 추출한다.
/// YAML 프론트매터 title 필드 → 첫 번째 H1 → work_id 순으로 폴백한다.
pub(super) fn extract_summary_title(content: &str, work_id: &str) -> String {
    if content.starts_with("---")
        && let Some(front) = content.split("---").nth(1)
    {
        for line in front.lines() {
            if let Some(rest) = line.strip_prefix("title:") {
                let t = rest.trim().trim_matches('"').trim_matches('\'').trim();
                if !t.is_empty() {
                    return t.to_string();
                }
            }
        }
    }

    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("# ") {
            let t = rest.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    work_id.to_string()
}

/// ANTHROPIC_API_KEY 가 없을 때 사용하는 템플릿 기반 요약본을 생성한다.
pub(super) fn build_template_summary(
    work_id: &str,
    task_title: &str,
    history_files: &[(String, String)],
) -> String {
    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();

    let mut combined = String::new();
    for (name, content) in history_files {
        let body = if content.starts_with("---") {
            content.split("---").nth(2).unwrap_or("").trim()
        } else {
            content.trim()
        };
        let excerpt = if body.len() > 400 { &body[..400] } else { body };
        if !excerpt.is_empty() {
            combined.push_str(&format!("[{}] {}\n\n", name, excerpt));
        }
    }
    if combined.is_empty() {
        combined.push_str("(기록 없음)");
    }

    let mut md = String::new();
    md.push_str("---\n");
    md.push_str(&format!("date: \"{}\"\n", date));
    md.push_str(&format!("work_id: \"{}\"\n", work_id));
    md.push_str(&format!("title: {}\n", yaml_quoted(task_title)));
    md.push_str("tags:\n  - cycle-summary\n  - template\n---\n\n");
    md.push_str(&format!("# CEO 작업 보고서: {}\n\n", task_title));
    md.push_str(&format!(
        "**작업 ID**: `{}`  \n**작성일**: {}  \n\n",
        work_id, date
    ));

    md.push_str(&format!(
        "## 한 줄 요약\n\n{} 작업이 완료되었습니다.\n\n",
        task_title
    ));
    md.push_str(
        "## 달성한 성과\n\n에이전트 팀이 할당된 작업을 수행하고 결과물을 생성했습니다.\n\n",
    );
    md.push_str("## 비즈니스 의미\n\n이 작업을 통해 프로젝트 목표에 한 단계 가까워졌습니다.\n\n");
    md.push_str("## 주요 결정 사항\n\n에이전트들이 계획(PLAN) → 작업(WORK) → 검토(REVIEW) 사이클을 완주했습니다.\n\n");
    md.push_str("## 어려웠던 점\n\n상세 내용은 작업 기록을 참고하세요.\n\n");
    md.push_str("## 다음 권장 행동\n\n작업 결과물을 검토한 후 다음 지시사항을 내려주세요.\n\n");
    md.push_str("---\n\n> ℹ️ *API 키 미설정으로 AI 요약 대신 기본 템플릿이 사용되었습니다.*\n");

    md
}
