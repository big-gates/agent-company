pub(crate) mod agent_store;
pub(crate) mod department_store;
pub(crate) mod episode_store;
pub(crate) mod project_store;
pub(crate) mod proposal_store;
pub(crate) mod shared_context_store;
pub(crate) mod task_store;

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    env,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_trait::async_trait;
use chrono::Utc;
use rust_embed::RustEmbed;
use serde_json::{Value, json};
use tokio::{
    fs::{self, OpenOptions},
    io::AsyncWriteExt,
};
use tracing::warn;

// 컴파일 타임에 knowledge-base/ 전체를 바이너리에 내장한다.
// B/C 사용자는 소스 레포 없이 바이너리만으로도 지식 베이스를 사용할 수 있다.
#[derive(RustEmbed)]
#[folder = "../knowledge-base/"]
struct EmbeddedKnowledgeBase;

// 컴파일 타임에 rag-agent-core/ 전체를 바이너리에 내장한다.
// AGENTS.md 7-5 섹션의 ./rag-agent-core/ 링크가 배포 환경에서도 작동하도록 한다.
#[derive(RustEmbed)]
#[folder = "../rag-agent-core/"]
struct EmbeddedRagAgentCore;

// 컴파일 타임에 rag-engine의 실행 최소 파일만 바이너리에 내장한다.
// .venv/data 같은 대용량 런타임 산출물은 제외한다.
#[derive(RustEmbed)]
#[folder = "../rag-engine/"]
#[include = ".env.example"]
#[include = "README.md"]
#[include = "cli.py"]
#[include = "pyproject.toml"]
#[include = "uv.lock"]
#[include = "src/**"]
struct EmbeddedRagEngine;

use crate::{
    application::{
        errors::ApplicationError,
        ports::outbound::{
            ResetMode, RuntimePaths, RuntimeRepository, RuntimeUserAgent, RuntimeUserAgents,
            RuntimeUserLayout, RuntimeUserLayoutPoint, RuntimeUserLayoutSize, RuntimeUserSettings,
        },
    },
    domain::runtime::{
        entities::{LiveStateFile, RuntimeEvent, RuntimeStateFile, WorkTask},
        services::STAGES,
    },
};

const RUNTIME_VERSION: &str = "1.0.1";
const DEFAULT_OPERATING_MODE: &str = "adaptive";
const COMPANY_GITIGNORE_CONTENT: &str = "# Runtime artifacts\n*\n!.gitignore\n";
const FNV1A64_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV1A64_PRIME: u64 = 0x00000100000001B3;

// 바이너리 배포 시 외부 AGENTS.md 없이도 init이 동작하도록
// 컴파일 타임에 기본 가이드라인을 바이너리에 내장한다.
// B/C 사용자는 별도 파일 없이 바이너리만으로 워크스페이스를 초기화할 수 있다.
const EMBEDDED_AGENTS_MD: &str = include_str!("../../../../../AGENTS.md");

#[derive(Debug, Clone)]
pub struct LocalRuntimeRepositoryConfig {
    pub events_max_entries: usize,
}

impl Default for LocalRuntimeRepositoryConfig {
    fn default() -> Self {
        Self {
            events_max_entries: 1_000,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LocalRuntimeRepository {
    config: LocalRuntimeRepositoryConfig,
}

impl LocalRuntimeRepository {
    pub fn new(config: LocalRuntimeRepositoryConfig) -> Self {
        Self { config }
    }

    /// 바이너리에 내장된 knowledge-base/ → .agentCompany/knowledge-base/ 로 추출.
    /// B/C 사용자 init 시 소스 레포의 knowledge-base 대신 이 함수로 문서를 공급한다.
    async fn extract_embedded_knowledge_base(target: &Path) -> Result<(), ApplicationError> {
        // iter()의 Filenames 타입은 Send가 아니므로 동기 블록에서 먼저 수집한다.
        let entries: Vec<(String, Vec<u8>)> = EmbeddedKnowledgeBase::iter()
            .filter_map(|fp| {
                EmbeddedKnowledgeBase::get(fp.as_ref())
                    .map(|e| (fp.as_ref().to_string(), e.data.to_vec()))
            })
            .collect();
        for (file_path, data) in entries {
            let dest = target.join(&file_path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).await.map_err(|e| {
                    ApplicationError::Runtime(format!(
                        "embedded knowledge-base 디렉터리 생성 실패: {e}"
                    ))
                })?;
            }
            fs::write(&dest, &data).await.map_err(|e| {
                ApplicationError::Runtime(format!(
                    "embedded knowledge-base 파일 쓰기 실패 ({file_path}): {e}"
                ))
            })?;
        }
        Ok(())
    }

    /// 바이너리에 내장된 rag-agent-core/ → .agentCompany/rag-agent-core/ 로 추출.
    /// AGENTS.md 7-5 섹션의 ./rag-agent-core/ 링크가 배포 환경에서도 작동하도록 한다.
    async fn extract_embedded_rag_agent_core(target: &Path) -> Result<(), ApplicationError> {
        // iter()의 Filenames 타입은 Send가 아니므로 동기 블록에서 먼저 수집한다.
        let entries: Vec<(String, Vec<u8>)> = EmbeddedRagAgentCore::iter()
            .filter_map(|fp| {
                EmbeddedRagAgentCore::get(fp.as_ref())
                    .map(|e| (fp.as_ref().to_string(), e.data.to_vec()))
            })
            .collect();
        for (file_path, data) in entries {
            let dest = target.join(&file_path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).await.map_err(|e| {
                    ApplicationError::Runtime(format!(
                        "embedded rag-agent-core 디렉터리 생성 실패: {e}"
                    ))
                })?;
            }
            fs::write(&dest, &data).await.map_err(|e| {
                ApplicationError::Runtime(format!(
                    "embedded rag-agent-core 파일 쓰기 실패 ({file_path}): {e}"
                ))
            })?;
        }
        Ok(())
    }

    /// 바이너리에 내장된 rag-engine 최소 실행 파일을 사용자 홈 캐시에 추출한다.
    /// 경로: ~/.agentCompany/rag-engine/<runtimeVersion>/
    async fn extract_embedded_rag_engine(target: &Path) -> Result<(), ApplicationError> {
        let entries: Vec<(String, Vec<u8>)> = EmbeddedRagEngine::iter()
            .filter_map(|fp| {
                EmbeddedRagEngine::get(fp.as_ref())
                    .map(|e| (fp.as_ref().to_string(), e.data.to_vec()))
            })
            .collect();
        for (file_path, data) in entries {
            let dest = target.join(&file_path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).await.map_err(|e| {
                    ApplicationError::Runtime(format!(
                        "embedded rag-engine 디렉터리 생성 실패: {e}"
                    ))
                })?;
            }
            fs::write(&dest, &data).await.map_err(|e| {
                ApplicationError::Runtime(format!(
                    "embedded rag-engine 파일 쓰기 실패 ({file_path}): {e}"
                ))
            })?;
        }
        Ok(())
    }

    fn resolve_user_rag_engine_install_root() -> Result<PathBuf, ApplicationError> {
        Ok(Self::resolve_user_home_dir()?
            .join(".agentCompany")
            .join("rag-engine"))
    }

    fn is_valid_rag_engine_install(path: &Path) -> bool {
        path.join("cli.py").exists() && path.join("pyproject.toml").exists()
    }

    async fn ensure_embedded_rag_engine_installed() -> Result<PathBuf, ApplicationError> {
        let install_root = Self::resolve_user_rag_engine_install_root()?;
        fs::create_dir_all(&install_root).await?;

        let target = install_root.join(RUNTIME_VERSION);
        if target.exists() {
            if Self::is_valid_rag_engine_install(&target) {
                return Ok(target);
            }

            if target.is_dir() {
                fs::remove_dir_all(&target).await?;
            } else {
                fs::remove_file(&target).await?;
            }
        }

        fs::create_dir_all(&target).await?;
        Self::extract_embedded_rag_engine(&target).await?;
        Ok(target)
    }

    async fn read_json_optional(&self, path: &Path) -> Result<Option<Value>, ApplicationError> {
        if !path.exists() {
            return Ok(None);
        }

        let raw = fs::read_to_string(path).await?;
        let value = serde_json::from_str::<Value>(&raw)?;
        Ok(Some(value))
    }

    async fn write_json_pretty<T: serde::Serialize + ?Sized>(
        &self,
        path: &Path,
        data: &T,
    ) -> Result<(), ApplicationError> {
        let encoded = serde_json::to_string_pretty(data)?;
        fs::write(path, format!("{encoded}\n")).await?;
        Ok(())
    }

    fn fnv1a64_update(mut state: u64, bytes: &[u8]) -> u64 {
        for byte in bytes {
            state ^= *byte as u64;
            state = state.wrapping_mul(FNV1A64_PRIME);
        }
        state
    }

    fn fingerprint_embedded_entries(mut entries: Vec<(String, Vec<u8>)>) -> String {
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let mut state = FNV1A64_OFFSET_BASIS;
        for (path, data) in entries {
            state = Self::fnv1a64_update(state, path.as_bytes());
            state = Self::fnv1a64_update(state, &[0]);
            state = Self::fnv1a64_update(state, &data);
            state = Self::fnv1a64_update(state, &[0xff]);
        }
        format!("{state:016x}")
    }

    fn embedded_knowledge_base_fingerprint() -> String {
        let entries: Vec<(String, Vec<u8>)> = EmbeddedKnowledgeBase::iter()
            .filter_map(|fp| {
                EmbeddedKnowledgeBase::get(fp.as_ref())
                    .map(|e| (fp.as_ref().to_string(), e.data.to_vec()))
            })
            .collect();
        Self::fingerprint_embedded_entries(entries)
    }

    fn embedded_rag_agent_core_fingerprint() -> String {
        let entries: Vec<(String, Vec<u8>)> = EmbeddedRagAgentCore::iter()
            .filter_map(|fp| {
                EmbeddedRagAgentCore::get(fp.as_ref())
                    .map(|e| (fp.as_ref().to_string(), e.data.to_vec()))
            })
            .collect();
        Self::fingerprint_embedded_entries(entries)
    }

    fn embedded_guideline_fingerprint() -> String {
        let mut state = FNV1A64_OFFSET_BASIS;
        state = Self::fnv1a64_update(state, EMBEDDED_AGENTS_MD.as_bytes());
        format!("{state:016x}")
    }

    fn resolve_user_home_dir() -> Result<PathBuf, ApplicationError> {
        if let Some(home) = env::var_os("HOME")
            && !home.is_empty()
        {
            return Ok(PathBuf::from(home));
        }

        if let Some(user_profile) = env::var_os("USERPROFILE")
            && !user_profile.is_empty()
        {
            return Ok(PathBuf::from(user_profile));
        }

        if let (Some(home_drive), Some(home_path)) =
            (env::var_os("HOMEDRIVE"), env::var_os("HOMEPATH"))
            && !home_drive.is_empty()
            && !home_path.is_empty()
        {
            let mut path = PathBuf::from(home_drive);
            path.push(home_path);
            return Ok(path);
        }

        Err(ApplicationError::Runtime(
            "사용자 홈 디렉토리를 확인할 수 없습니다.".to_string(),
        ))
    }

    fn resolve_user_settings_path() -> Result<PathBuf, ApplicationError> {
        Ok(Self::resolve_user_home_dir()?
            .join(".agentCompany")
            .join("settings.json"))
    }

    fn resolve_user_agents_path() -> Result<PathBuf, ApplicationError> {
        Ok(Self::resolve_user_home_dir()?
            .join(".agentCompany")
            .join("agents.json"))
    }

    fn normalize_user_settings(settings: RuntimeUserSettings) -> RuntimeUserSettings {
        let mut seen = HashSet::new();
        let mut workdirs = Vec::new();

        settings.workdirs.into_iter().for_each(|value| {
            let trimmed = value.trim();
            if trimmed.is_empty() || seen.contains(trimmed) {
                return;
            }

            let normalized = trimmed.to_string();
            seen.insert(normalized.clone());
            workdirs.push(normalized);
        });

        let workdir = settings.workdir.and_then(|value| {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        });

        if let Some(active) = workdir.as_ref()
            && !seen.contains(active)
        {
            workdirs.insert(0, active.clone());
        }

        let execution = Self::normalize_execution_settings(settings.execution);

        RuntimeUserSettings {
            workdir,
            workdirs,
            execution,
        }
    }

    fn normalize_extra_args(value: String) -> String {
        value.trim().to_string()
    }

    fn normalize_execution_settings(
        mut settings: crate::application::ports::outbound::RuntimeExecutionSettings,
    ) -> crate::application::ports::outbound::RuntimeExecutionSettings {
        settings.cli_timeout_ms = settings.cli_timeout_ms.max(1_000);
        settings.base_branch = {
            let normalized = settings.base_branch.trim();
            if normalized.is_empty() {
                "main".to_string()
            } else {
                normalized.to_string()
            }
        };
        settings.codex_extra_args = Self::normalize_extra_args(settings.codex_extra_args);
        settings.claude_extra_args = Self::normalize_extra_args(settings.claude_extra_args);
        settings.gemini_extra_args = Self::normalize_extra_args(settings.gemini_extra_args);
        settings
    }

    fn normalize_runtime_state_value(value: Value) -> Value {
        let mut state = value;
        let Some(object) = state.as_object_mut() else {
            return state;
        };

        if !object.contains_key("stageMessageGenerationEnabled")
            && let Some(legacy) = object.get("llmEnabled").cloned()
        {
            object.insert("stageMessageGenerationEnabled".to_string(), legacy);
        }

        if !object.contains_key("stageMessageModel")
            && let Some(legacy) = object.get("llmModel").cloned()
        {
            object.insert("stageMessageModel".to_string(), legacy);
        }

        object.remove("llmEnabled");
        object.remove("llmModel");
        state
    }

    fn infer_org_level_from_role_name(role_name: &str) -> String {
        let normalized = role_name.trim().to_lowercase();
        if normalized.contains("orchestrator") || normalized.contains("chief") {
            return "orchestrator".to_string();
        }
        "worker".to_string()
    }

    fn normalize_agent_value(agent: RuntimeUserAgent) -> Option<RuntimeUserAgent> {
        let id = agent.id.trim().to_string();
        if id.is_empty() {
            return None;
        }

        let agent_type = agent.r#type.trim().to_lowercase();
        if agent_type.is_empty() {
            return None;
        }

        let display_name = agent.display_name.trim().to_string();
        if display_name.is_empty() {
            return None;
        }

        let persona_summary = agent.persona_summary.trim().to_string();
        if persona_summary.is_empty() {
            return None;
        }

        let role_name = agent.role_name.trim().to_string();
        if role_name.is_empty() {
            return None;
        }

        let org_level = {
            let normalized = agent.org_level.trim().to_lowercase();
            if normalized == "orchestrator"
                || normalized == "worker"
                || normalized == "chief"
                || normalized == "lead"
                || normalized == "member"
            {
                normalized
            } else {
                Self::infer_org_level_from_role_name(&role_name)
            }
        };

        let primary_goal = agent.primary_goal.trim().to_string();
        if primary_goal.is_empty() {
            return None;
        }

        let created_at = agent.created_at.trim().to_string();
        if created_at.is_empty() {
            return None;
        }

        let reports_to = agent.reports_to.and_then(|value| {
            let trimmed = value.trim();
            if trimmed.is_empty() || trimmed == id.as_str() {
                None
            } else {
                Some(trimmed.to_string())
            }
        });

        Some(RuntimeUserAgent {
            id,
            r#type: agent_type,
            display_name,
            persona_summary,
            org_level,
            role_name,
            primary_goal,
            reports_to,
            created_at,
            tone: None,
            strengths: vec![],
            limitations: vec![],
            primary_kpis: vec![],
            model_override: agent.model_override,
            domain: agent.domain,
        })
    }

    fn can_report_to(child_level: &str, parent_level: &str) -> bool {
        match child_level {
            "orchestrator" | "chief" => false,
            "worker" | "lead" | "member" => {
                parent_level == "orchestrator"
                    || parent_level == "chief"
                    || parent_level == "lead"
                    || parent_level == "worker"
            }
            _ => false,
        }
    }

    fn normalize_agent_relationships(agents: &mut [RuntimeUserAgent]) {
        let org_level_by_id: HashMap<String, String> = agents
            .iter()
            .map(|agent| (agent.id.clone(), agent.org_level.clone()))
            .collect();

        for agent in agents.iter_mut() {
            if agent.org_level == "orchestrator" || agent.org_level == "chief" {
                agent.reports_to = None;
                continue;
            }

            let Some(parent_id) = agent.reports_to.as_ref() else {
                continue;
            };

            let Some(parent_level) = org_level_by_id.get(parent_id) else {
                agent.reports_to = None;
                continue;
            };

            if !Self::can_report_to(agent.org_level.as_str(), parent_level.as_str()) {
                agent.reports_to = None;
            }
        }

        for index in 0..agents.len() {
            let mut visited = HashSet::new();
            let mut cursor = Some(agents[index].id.clone());
            let mut has_cycle = false;
            while let Some(current_id) = cursor {
                if !visited.insert(current_id.clone()) {
                    has_cycle = true;
                    break;
                }

                cursor = agents
                    .iter()
                    .find(|agent| agent.id == current_id)
                    .and_then(|agent| agent.reports_to.clone());
            }

            if has_cycle {
                agents[index].reports_to = None;
            }
        }
    }

    fn normalize_layout_point(value: RuntimeUserLayoutPoint) -> Option<RuntimeUserLayoutPoint> {
        if !value.x.is_finite() || !value.y.is_finite() {
            return None;
        }

        Some(value)
    }

    fn normalize_layout_size(value: RuntimeUserLayoutSize) -> Option<RuntimeUserLayoutSize> {
        if !value.width.is_finite() || !value.height.is_finite() {
            return None;
        }

        if value.width <= 0.0 || value.height <= 0.0 {
            return None;
        }

        Some(value)
    }

    fn normalize_layout_zoom(value: Option<f64>) -> Option<f64> {
        let zoom = value?;
        if !zoom.is_finite() {
            return None;
        }
        Some(zoom.clamp(0.1, 3.0))
    }

    fn normalize_layout(layout: RuntimeUserLayout) -> RuntimeUserLayout {
        let mut positions = BTreeMap::new();
        layout.positions.into_iter().for_each(|(agent_id, point)| {
            let normalized_agent_id = agent_id.trim().to_string();
            if normalized_agent_id.is_empty() {
                return;
            }

            let Some(normalized_point) = Self::normalize_layout_point(point) else {
                return;
            };

            positions.insert(normalized_agent_id, normalized_point);
        });

        let mut sizes = BTreeMap::new();
        layout.sizes.into_iter().for_each(|(agent_id, size)| {
            let normalized_agent_id = agent_id.trim().to_string();
            if normalized_agent_id.is_empty() {
                return;
            }

            let Some(normalized_size) = Self::normalize_layout_size(size) else {
                return;
            };

            sizes.insert(normalized_agent_id, normalized_size);
        });

        RuntimeUserLayout {
            positions,
            sizes,
            zoom: Self::normalize_layout_zoom(layout.zoom),
        }
    }

    fn normalize_user_agents(agents: RuntimeUserAgents) -> RuntimeUserAgents {
        let mut normalized_workdirs = BTreeMap::new();

        agents.workdirs.into_iter().for_each(|(workdir, values)| {
            let normalized_workdir = workdir.trim().to_string();
            if normalized_workdir.is_empty() {
                return;
            }

            let mut deduped = Vec::new();
            let mut seen = HashSet::new();
            values.into_iter().for_each(|agent| {
                let Some(normalized_agent) = Self::normalize_agent_value(agent) else {
                    return;
                };

                if seen.contains(&normalized_agent.id) {
                    return;
                }

                seen.insert(normalized_agent.id.clone());
                deduped.push(normalized_agent);
            });
            Self::normalize_agent_relationships(&mut deduped);

            normalized_workdirs.insert(normalized_workdir, deduped);
        });

        let mut normalized_layouts = BTreeMap::new();
        agents.layouts.into_iter().for_each(|(workdir, layout)| {
            let normalized_workdir = workdir.trim().to_string();
            if normalized_workdir.is_empty() {
                return;
            }

            normalized_layouts.insert(normalized_workdir, Self::normalize_layout(layout));
        });

        RuntimeUserAgents {
            workdirs: normalized_workdirs,
            layouts: normalized_layouts,
        }
    }

    async fn trim_events_file(path: &Path, max_entries: usize) -> Result<(), ApplicationError> {
        if max_entries == 0 || !path.exists() {
            return Ok(());
        }

        let raw = fs::read_to_string(path).await?;
        let lines: Vec<&str> = raw.lines().filter(|line| !line.trim().is_empty()).collect();
        if lines.len() <= max_entries {
            return Ok(());
        }

        let start = lines.len().saturating_sub(max_entries);
        let mut trimmed = lines[start..].join("\n");
        trimmed.push('\n');
        fs::write(path, trimmed).await?;
        Ok(())
    }
}

pub fn build_runtime_repository(
    config: LocalRuntimeRepositoryConfig,
) -> Arc<dyn RuntimeRepository> {
    Arc::new(LocalRuntimeRepository::new(config))
}

#[async_trait]
impl RuntimeRepository for LocalRuntimeRepository {
    async fn init_workspace(
        &self,
        workdir: PathBuf,
        reset: ResetMode,
    ) -> Result<(), ApplicationError> {
        let paths = self.resolve_paths(workdir.clone());

        match reset {
            ResetMode::Hard => {
                // .agentCompany/ 전체 삭제 — 완전 초기화
                if paths.company_dir.exists() {
                    fs::remove_dir_all(&paths.company_dir).await?;
                }
            }
            ResetMode::Soft => {
                // 바이너리 템플릿만 갱신하고 history/ 와 rag-engine-data/ 는 보존한다.
                // 1) 런타임 상태 디렉터리 초기화 (logs, state, tasks, work)
                for sub in &["logs", "state", "tasks", "work"] {
                    let p = paths.company_dir.join(sub);
                    if p.exists() {
                        fs::remove_dir_all(&p).await?;
                    }
                }
                // 2) rag-agent-core 는 항상 바이너리에서 재추출
                let rag_core = paths.company_dir.join("rag-agent-core");
                if rag_core.exists() {
                    fs::remove_dir_all(&rag_core).await?;
                }
                // 3) knowledge-base 에서 history/ 만 남기고 나머지 삭제
                let kb = paths.company_dir.join("knowledge-base");
                if kb.exists() {
                    let mut rd = fs::read_dir(&kb).await?;
                    while let Some(entry) = rd.next_entry().await? {
                        if entry.file_name() != "history" {
                            let p = entry.path();
                            if p.is_dir() {
                                fs::remove_dir_all(&p).await?;
                            } else {
                                fs::remove_file(&p).await?;
                            }
                        }
                    }
                }
                // rag-engine-data/ (ChromaDB + BM25) 는 건드리지 않는다
            }
            ResetMode::None => {
                // 아무것도 삭제하지 않음 — 존재하지 않는 항목만 생성한다
            }
        }

        fs::create_dir_all(&paths.company_dir).await?;
        fs::create_dir_all(paths.company_dir.join("logs")).await?;
        fs::create_dir_all(paths.company_dir.join("state")).await?;
        fs::create_dir_all(paths.company_dir.join("tasks")).await?;
        // 에이전트 산출물(PLAN 문서, WORK 결과, REVIEW 보고서 등)을 work_id별로 축적하는 디렉터리
        fs::create_dir_all(paths.company_dir.join("work")).await?;

        let company_gitignore_path = paths.company_dir.join(".gitignore");
        if !company_gitignore_path.exists() {
            fs::write(&company_gitignore_path, COMPANY_GITIGNORE_CONTENT).await?;
        }

        // AGENTS.md는 항상 바이너리 내장 버전을 사용한다.
        // 외부 파일이 있어도 무시 — 배포 바이너리의 가이드라인이 단일 SoT다.
        let guideline_content = EMBEDDED_AGENTS_MD.to_string();
        let guideline_source_label = "embedded";
        let kb_template_fingerprint = Self::embedded_knowledge_base_fingerprint();
        let rag_core_template_fingerprint = Self::embedded_rag_agent_core_fingerprint();
        let guideline_template_fingerprint = Self::embedded_guideline_fingerprint();

        // .agentCompany/knowledge-base/ — AGENTS.md 7-5 링크와 경로를 일치시킨다.
        // B/C 배포 사용자도 소스 레포 없이 동일한 구조를 갖는다.
        // history/ 는 런타임이 생성하는 파일이므로 삭제하지 않고 바이너리 템플릿만 덮어쓴다.
        // (Hard 리셋 시에는 위에서 company_dir 전체를 이미 삭제했으므로 여기서 삭제 불필요)
        let kb_target_path = paths.company_dir.join("knowledge-base");
        fs::create_dir_all(&kb_target_path).await?;
        Self::extract_embedded_knowledge_base(&kb_target_path).await?;

        // .agentCompany/rag-agent-core/ — AGENTS.md 7-5 링크와 경로를 일치시킨다.
        let rag_core_target_path = paths.company_dir.join("rag-agent-core");
        if rag_core_target_path.exists() {
            fs::remove_dir_all(&rag_core_target_path).await?;
        }
        fs::create_dir_all(&rag_core_target_path).await?;
        Self::extract_embedded_rag_agent_core(&rag_core_target_path).await?;

        let mut rag_engine_home_install_path: Option<String> = None;
        if let Err(error) = Self::ensure_embedded_rag_engine_installed()
            .await
            .map(|path| {
                rag_engine_home_install_path = Some(path.to_string_lossy().to_string());
            })
        {
            // 홈 디렉터리 권한/경로 문제로 추출이 실패해도 워크스페이스 init은 진행한다.
            warn!("embedded rag-engine install skipped: {}", error);
        }

        let docs_bootstrap_mode = "embedded-knowledge-base";

        fs::write(&paths.guideline_path, &guideline_content).await?;

        let config = json!({
            "sourceGuidelinePath": guideline_source_label,
            "kbMirrorPath": kb_target_path,
            "kbTemplateFingerprint": kb_template_fingerprint,
            "ragAgentCoreMirrorPath": rag_core_target_path,
            "ragCoreTemplateFingerprint": rag_core_template_fingerprint,
            "guidelineTemplateFingerprint": guideline_template_fingerprint,
            "docsBootstrapMode": docs_bootstrap_mode,
            "ragEngineHomeInstallPath": rag_engine_home_install_path,
            "ragEngineHomeInstallVersion": RUNTIME_VERSION,
            "operatingMode": DEFAULT_OPERATING_MODE,
            "createdAt": Utc::now().to_rfc3339(),
            "workdir": paths.workdir,
            "runtimeVersion": RUNTIME_VERSION,
            "stages": STAGES,
            "eventsMaxEntries": self.config.events_max_entries,
        });

        self.write_json_pretty(&paths.config_path, &config).await?;

        if !paths.tasks_path.exists() {
            self.write_json_pretty(&paths.tasks_path, &Vec::<WorkTask>::new())
                .await?;
        }

        if !paths.events_path.exists() {
            fs::write(&paths.events_path, "").await?;
        }

        if !paths.runtime_state_path.exists() {
            let state = RuntimeStateFile {
                status: "ready".to_string(),
                updated_at: Utc::now().to_rfc3339(),
                active_workdir: paths.workdir.to_string_lossy().to_string(),
                started_at: None,
                guideline_path: None,
                processed_events: None,
                pid: None,
                stage_message_generation_enabled: None,
                stage_message_model: None,
                role_prompt_version: None,
                stopped_at: None,
                reason: None,
            };

            self.write_json_pretty(&paths.runtime_state_path, &state)
                .await?;
        }

        if !paths.live_state_path.exists() {
            let state = LiveStateFile {
                active_task: None,
                last_event: None,
                recent_events: vec![],
            };

            self.write_json_pretty(&paths.live_state_path, &state)
                .await?;
        }

        Ok(())
    }

    async fn sync_workspace_templates_if_needed(
        &self,
        workdir: PathBuf,
    ) -> Result<bool, ApplicationError> {
        let paths = self.resolve_paths(workdir.clone());
        if !paths.company_dir.exists() {
            return Ok(false);
        }

        let expected_kb_fingerprint = Self::embedded_knowledge_base_fingerprint();
        let expected_rag_core_fingerprint = Self::embedded_rag_agent_core_fingerprint();
        let expected_guideline_fingerprint = Self::embedded_guideline_fingerprint();

        let config_value = match self.read_json_optional(&paths.config_path).await {
            Ok(value) => value,
            Err(error) => {
                warn!(
                    "workspace template sync: config parse/read failed, fallback to auto-sync (workdir={}, error={})",
                    workdir.to_string_lossy(),
                    error
                );
                None
            }
        };

        let mut requires_sync = true;
        if let Some(config) = config_value {
            let runtime_version = config
                .get("runtimeVersion")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let kb_fingerprint = config
                .get("kbTemplateFingerprint")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let rag_core_fingerprint = config
                .get("ragCoreTemplateFingerprint")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let guideline_fingerprint = config
                .get("guidelineTemplateFingerprint")
                .and_then(Value::as_str)
                .unwrap_or_default();

            requires_sync = runtime_version != RUNTIME_VERSION
                || kb_fingerprint != expected_kb_fingerprint
                || rag_core_fingerprint != expected_rag_core_fingerprint
                || guideline_fingerprint != expected_guideline_fingerprint;
        }

        if !requires_sync {
            return Ok(false);
        }

        self.init_workspace(workdir, ResetMode::None).await?;
        Ok(true)
    }

    async fn workspace_exists(&self, workdir: &Path) -> bool {
        self.resolve_paths(workdir.to_path_buf())
            .company_dir
            .exists()
    }

    async fn read_tasks(&self, paths: &RuntimePaths) -> Result<Vec<WorkTask>, ApplicationError> {
        if !paths.tasks_path.exists() {
            return Ok(vec![]);
        }

        let raw = fs::read_to_string(&paths.tasks_path).await?;
        let parsed = serde_json::from_str::<Vec<WorkTask>>(&raw).unwrap_or_default();
        Ok(parsed)
    }

    async fn write_tasks(
        &self,
        paths: &RuntimePaths,
        tasks: &[WorkTask],
    ) -> Result<(), ApplicationError> {
        self.write_json_pretty(&paths.tasks_path, tasks).await
    }

    async fn append_event(
        &self,
        paths: &RuntimePaths,
        event: &RuntimeEvent,
    ) -> Result<(), ApplicationError> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&paths.events_path)
            .await?;
        let line = serde_json::to_string(event)?;
        file.write_all(line.as_bytes()).await?;
        file.write_all(b"\n").await?;
        file.flush().await?;

        Self::trim_events_file(&paths.events_path, self.config.events_max_entries).await?;
        Ok(())
    }

    async fn write_runtime_state(
        &self,
        paths: &RuntimePaths,
        state: &RuntimeStateFile,
    ) -> Result<(), ApplicationError> {
        self.write_json_pretty(&paths.runtime_state_path, state)
            .await
    }

    async fn write_live_state(
        &self,
        paths: &RuntimePaths,
        state: &LiveStateFile,
    ) -> Result<(), ApplicationError> {
        self.write_json_pretty(&paths.live_state_path, state).await
    }

    async fn read_runtime_state_value(
        &self,
        paths: &RuntimePaths,
    ) -> Result<Option<Value>, ApplicationError> {
        let value = self.read_json_optional(&paths.runtime_state_path).await?;
        Ok(value.map(Self::normalize_runtime_state_value))
    }

    async fn read_live_state_value(
        &self,
        paths: &RuntimePaths,
    ) -> Result<Option<Value>, ApplicationError> {
        self.read_json_optional(&paths.live_state_path).await
    }

    async fn read_events_tail(
        &self,
        paths: &RuntimePaths,
        limit: usize,
    ) -> Result<Vec<RuntimeEvent>, ApplicationError> {
        if !paths.events_path.exists() {
            return Ok(vec![]);
        }

        let raw = fs::read_to_string(&paths.events_path).await?;
        let mut events = Vec::new();

        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            if let Ok(event) = serde_json::from_str::<RuntimeEvent>(trimmed) {
                events.push(event);
            }
        }

        let start = events.len().saturating_sub(limit);
        Ok(events[start..].to_vec())
    }

    async fn read_user_settings(&self) -> Result<RuntimeUserSettings, ApplicationError> {
        let path = Self::resolve_user_settings_path()?;
        if !path.exists() {
            return Ok(RuntimeUserSettings {
                workdir: None,
                workdirs: vec![],
                execution: Default::default(),
            });
        }

        let raw = fs::read_to_string(&path).await?;
        let parsed = serde_json::from_str::<RuntimeUserSettings>(&raw)?;
        Ok(Self::normalize_user_settings(parsed))
    }

    async fn write_user_settings(
        &self,
        settings: &RuntimeUserSettings,
    ) -> Result<(), ApplicationError> {
        let path = Self::resolve_user_settings_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await?;
        }

        let normalized = Self::normalize_user_settings(settings.clone());
        self.write_json_pretty(&path, &normalized).await
    }

    fn user_settings_path(&self) -> Result<PathBuf, ApplicationError> {
        Self::resolve_user_settings_path()
    }

    async fn read_user_agents(&self) -> Result<RuntimeUserAgents, ApplicationError> {
        let path = Self::resolve_user_agents_path()?;
        if !path.exists() {
            return Ok(RuntimeUserAgents::default());
        }

        let raw = fs::read_to_string(&path).await?;
        let parsed = serde_json::from_str::<RuntimeUserAgents>(&raw)?;
        Ok(Self::normalize_user_agents(parsed))
    }

    async fn write_user_agents(&self, agents: &RuntimeUserAgents) -> Result<(), ApplicationError> {
        let path = Self::resolve_user_agents_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await?;
        }

        let normalized = Self::normalize_user_agents(agents.clone());
        self.write_json_pretty(&path, &normalized).await
    }

    fn resolve_paths(&self, workdir: PathBuf) -> RuntimePaths {
        let normalized = if workdir.is_absolute() {
            workdir
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(workdir)
        };

        let company_dir = normalized.join(".agentCompany");

        RuntimePaths {
            workdir: normalized,
            company_dir: company_dir.clone(),
            guideline_path: company_dir.join("AGENTS.md"),
            config_path: company_dir.join("config.json"),
            tasks_path: company_dir.join("tasks/queue.json"),
            events_path: company_dir.join("logs/events.ndjson"),
            runtime_state_path: company_dir.join("state/runtime.json"),
            live_state_path: company_dir.join("state/live.json"),
            latest_log_path: company_dir.join("logs/latest.log"),
        }
    }
}
