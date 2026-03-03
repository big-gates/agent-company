import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  getTeamTemplates,
  getTeamRecommendations,
  generateTeam,
  deployTeamTemplate,
  exportAgents,
  importAgents,
  autoComposeTeamPreview,
  autoComposeTeamDeploy,
} from "@/features/runtime-control/api/runtime-api";
import type {
  TeamTemplateSummary,
  TeamRecommendationResponse,
  GenerateTeamResponse,
  AutoComposePreviewResponse,
} from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

type TeamTemplateGalleryProps = {
  workdir: string;
  onClose: () => void;
};

const CATEGORY_LABELS: Record<string, string> = {
  all: "전체",
  development: "개발",
  marketing: "마케팅",
  business: "사업",
  data: "데이터",
  content: "콘텐츠",
};

const ICON_MAP: Record<string, string> = {
  code: "💻",
  terminal: "🖥️",
  megaphone: "📢",
  briefcase: "💼",
  database: "🗄️",
  pencil: "✏️",
};

export function TeamTemplateGallery({ workdir, onClose }: TeamTemplateGalleryProps) {
  const queryClient = useQueryClient();
  const [activeCategory, setActiveCategory] = useState("all");
  const [deployResult, setDeployResult] = useState<string | null>(null);
  const [confirmTemplate, setConfirmTemplate] = useState<TeamTemplateSummary | null>(null);
  const [importFile, setImportFile] = useState<File | null>(null);
  const [nlInput, setNlInput] = useState("");
  const [generatedTeam, setGeneratedTeam] = useState<GenerateTeamResponse | null>(null);
  const [autoComposePreview, setAutoComposePreview] = useState<AutoComposePreviewResponse | null>(null);
  const [autoComposeLoading, setAutoComposeLoading] = useState(false);

  const templatesQuery = useQuery({
    queryKey: ["runtime", "team-templates"],
    queryFn: getTeamTemplates,
    staleTime: Infinity,
  });

  const recommendQuery = useQuery({
    queryKey: ["runtime", "team-recommendations", workdir],
    queryFn: () => getTeamRecommendations(workdir),
    staleTime: 60_000,
  });
  const topRecommendation = (recommendQuery.data?.recommendations ?? []).find(
    (r) => r.confidence >= 50,
  );

  const deployMutation = useMutation({
    mutationFn: (templateId: string) => deployTeamTemplate(workdir, templateId, true),
    onSuccess: (result) => {
      setDeployResult(
        `${result.templateName} 배포 완료 — ${result.totalCreated}개 에이전트 생성`,
      );
      setConfirmTemplate(null);
      queryClient.invalidateQueries({ queryKey: queryKeys.runtime.agents(workdir) });
      queryClient.invalidateQueries({ queryKey: queryKeys.runtime.orgChart(workdir) });
    },
  });

  const exportMutation = useMutation({
    mutationFn: () => exportAgents(workdir),
    onSuccess: (agents) => {
      const blob = new Blob([JSON.stringify(agents, null, 2)], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "team-export.json";
      a.click();
      URL.revokeObjectURL(url);
    },
  });

  const generateMutation = useMutation({
    mutationFn: (instruction: string) => generateTeam(instruction),
    onSuccess: (result) => {
      setGeneratedTeam(result);
    },
  });

  const importMutation = useMutation({
    mutationFn: (agents: unknown[]) => importAgents(workdir, agents, true),
    onSuccess: (result) => {
      setDeployResult(`팀 가져오기 완료 — ${result.totalCreated}개 에이전트 생성`);
      setImportFile(null);
      queryClient.invalidateQueries({ queryKey: queryKeys.runtime.agents(workdir) });
      queryClient.invalidateQueries({ queryKey: queryKeys.runtime.orgChart(workdir) });
    },
  });

  const autoComposeMutation = useMutation({
    mutationFn: () => autoComposeTeamDeploy(workdir, true),
    onSuccess: (result) => {
      setDeployResult(
        `자동 팀 구성 배포 완료 — ${result.totalCreated}개 에이전트 생성`,
      );
      setAutoComposePreview(null);
      queryClient.invalidateQueries({ queryKey: queryKeys.runtime.agents(workdir) });
      queryClient.invalidateQueries({ queryKey: queryKeys.runtime.orgChart(workdir) });
    },
  });

  const handleAutoCompose = async () => {
    setAutoComposeLoading(true);
    try {
      const preview = await autoComposeTeamPreview(workdir);
      setAutoComposePreview(preview);
    } catch (err) {
      setDeployResult(`자동 분석 실패: ${(err as Error)?.message ?? "알 수 없는 오류"}`);
    } finally {
      setAutoComposeLoading(false);
    }
  };

  const handleImportFile = async () => {
    if (!importFile) return;
    try {
      const text = await importFile.text();
      const parsed = JSON.parse(text);
      const agents = Array.isArray(parsed) ? parsed : parsed.agents ?? [];
      importMutation.mutate(agents);
    } catch {
      setDeployResult("JSON 파싱 실패. 올바른 팀 JSON 파일인지 확인해 주세요.");
    }
  };

  const templates = templatesQuery.data?.templates ?? [];
  const categories = ["all", ...new Set(templates.map((t) => t.category))];
  const filtered =
    activeCategory === "all"
      ? templates
      : templates.filter((t) => t.category === activeCategory);

  const isBusy = deployMutation.isPending || exportMutation.isPending || importMutation.isPending || generateMutation.isPending || autoComposeMutation.isPending || autoComposeLoading;

  return (
    <div className="team-template-gallery-overlay" onClick={onClose}>
      <div
        className="team-template-gallery"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="ttg-header">
          <h3>팀 템플릿 갤러리</h3>
          <button type="button" className="ttg-close" onClick={onClose}>
            ×
          </button>
        </div>

        {/* Auto-compose: project-analysis-based team */}
        <div className="ttg-auto-compose">
          {!autoComposePreview ? (
            <button
              className="button ttg-auto-compose-btn"
              disabled={isBusy}
              onClick={handleAutoCompose}
            >
              {autoComposeLoading ? "프로젝트 분석 중..." : "프로젝트 분석 기반 자동 팀 구성"}
            </button>
          ) : (
            <div className="ttg-auto-compose-preview">
              <div className="ttg-auto-compose-analysis">
                <strong>프로젝트 분석 결과</strong>
                <div className="ttg-auto-compose-tags">
                  {autoComposePreview.analysis.detectedLanguages.map((lang) => (
                    <span key={lang} className="ttg-badge">{lang}</span>
                  ))}
                  {autoComposePreview.analysis.detectedFrameworks.map((fw) => (
                    <span key={fw} className="ttg-badge">{fw}</span>
                  ))}
                  {autoComposePreview.analysis.hasTesting && (
                    <span className="ttg-badge">테스트</span>
                  )}
                  {autoComposePreview.analysis.isPolyglot && (
                    <span className="ttg-badge">폴리글랏</span>
                  )}
                </div>
                <p style={{ margin: "4px 0 0", fontSize: 12, opacity: 0.7 }}>
                  스택: {autoComposePreview.analysis.stackSummary}
                </p>
              </div>
              <div className="ttg-card-agents" style={{ marginTop: 8 }}>
                {autoComposePreview.agents.map((a, i) => (
                  <div key={i} className="ttg-confirm-agent">
                    <span className={`ttg-agent-chip ${a.orgLevel}`}>
                      {a.orgLevel === "orchestrator" ? "🎯" : "⚡"} {a.displayName}
                      <span className="ttg-agent-type">{a.type}</span>
                    </span>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>
                      {a.reason}
                    </span>
                  </div>
                ))}
              </div>
              <div className="ttg-generated-actions" style={{ marginTop: 8 }}>
                <button
                  className="button"
                  disabled={isBusy}
                  onClick={() => autoComposeMutation.mutate()}
                >
                  {autoComposeMutation.isPending ? "배포 중..." : `이 팀으로 배포 (${autoComposePreview.agents.length}명)`}
                </button>
                <button
                  className="button secondary"
                  onClick={() => setAutoComposePreview(null)}
                >
                  취소
                </button>
              </div>
              {autoComposeMutation.error && (
                <p className="ttg-error" style={{ marginTop: 4 }}>
                  {(autoComposeMutation.error as Error)?.message ?? "배포 실패"}
                </p>
              )}
            </div>
          )}
        </div>

        {/* Auto-compose summary in recommendation banner */}
        {!autoComposePreview && recommendQuery.data?.autoComposedTeam && (
          <div className="ttg-recommend-banner" style={{ marginBottom: 8 }}>
            <div className="ttg-recommend-content">
              <span className="ttg-recommend-icon">🤖</span>
              <div>
                <strong>자동 분석: {recommendQuery.data.autoComposedTeam.analysis.stackSummary}</strong>
                <p style={{ margin: 0, fontSize: 11, opacity: 0.8 }}>
                  {recommendQuery.data.autoComposedTeam.agents.map((a) => a.displayName).join(", ")}
                  {" "}({recommendQuery.data.autoComposedTeam.agents.length}명)
                </p>
              </div>
            </div>
            <button
              className="button ttg-recommend-deploy"
              disabled={isBusy}
              onClick={handleAutoCompose}
            >
              자동 구성
            </button>
          </div>
        )}

        {/* Natural language team builder */}
        <div className="ttg-nl-builder">
          <div className="ttg-nl-input-row">
            <input
              className="ttg-nl-input"
              type="text"
              placeholder="원하는 팀을 설명하세요 (예: 'React 앱 개발 팀', 'SNS 마케팅 캠페인 팀')"
              value={nlInput}
              onChange={(e) => setNlInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && nlInput.trim() && !isBusy) {
                  generateMutation.mutate(nlInput.trim());
                }
              }}
              disabled={isBusy}
            />
            <button
              className="button ttg-nl-btn"
              disabled={!nlInput.trim() || isBusy}
              onClick={() => generateMutation.mutate(nlInput.trim())}
            >
              {generateMutation.isPending ? "생성 중..." : "AI 팀 생성"}
            </button>
          </div>
          {generateMutation.error && (
            <p className="ttg-error" style={{ marginTop: 4 }}>
              {(generateMutation.error as Error)?.message ?? "팀 생성 실패"}
            </p>
          )}
          {generatedTeam && (
            <div className="ttg-generated-preview">
              <div className="ttg-generated-header">
                <strong>{generatedTeam.generatedTemplate.nameKo ?? generatedTeam.generatedTemplate.name}</strong>
                <span className="ttg-card-badge">AI 생성</span>
              </div>
              <p className="ttg-card-desc">{generatedTeam.generatedTemplate.description}</p>
              <div className="ttg-card-agents">
                {generatedTeam.generatedTemplate.agents.map((a, i) => (
                  <span key={i} className={`ttg-agent-chip ${a.orgLevel}`}>
                    {a.displayName}
                    <span className="ttg-agent-type">{a.type}</span>
                  </span>
                ))}
              </div>
              <div className="ttg-generated-actions">
                <button
                  className="button"
                  disabled={isBusy}
                  onClick={() => {
                    // Import the generated team directly
                    const agents = generatedTeam.generatedTemplate.agents.map((a) => ({
                      type: a.type,
                      display_name: a.displayName,
                      persona_summary: a.personaSummary,
                      org_level: a.orgLevel,
                      role_name: a.roleName,
                      primary_goal: a.primaryGoal,
                    }));
                    importMutation.mutate(agents);
                    setGeneratedTeam(null);
                    setNlInput("");
                  }}
                >
                  이 팀으로 배포
                </button>
                <button
                  className="button secondary"
                  onClick={() => setGeneratedTeam(null)}
                >
                  취소
                </button>
              </div>
            </div>
          )}
        </div>

        {/* Category filter */}
        <div className="ttg-categories">
          {categories.map((cat) => (
            <button
              key={cat}
              className={`ttg-cat-btn ${activeCategory === cat ? "active" : ""}`}
              onClick={() => setActiveCategory(cat)}
            >
              {CATEGORY_LABELS[cat] ?? cat}
            </button>
          ))}
        </div>

        {/* Project-aware recommendation banner */}
        {topRecommendation && (
          <div className="ttg-recommend-banner">
            <div className="ttg-recommend-content">
              <span className="ttg-recommend-icon">🎯</span>
              <div>
                <strong>추천: {topRecommendation.templateNameKo ?? topRecommendation.templateName}</strong>
                <p style={{ margin: 0, fontSize: 11, opacity: 0.8 }}>
                  {topRecommendation.reason}
                  {recommendQuery.data?.projectLanguages?.length
                    ? ` (감지된 언어: ${recommendQuery.data.projectLanguages.join(", ")})`
                    : ""}
                </p>
              </div>
            </div>
            <button
              className="button ttg-recommend-deploy"
              disabled={isBusy}
              onClick={() => {
                const tpl = templates.find((t) => t.id === topRecommendation.templateId);
                if (tpl) setConfirmTemplate(tpl);
              }}
            >
              바로 배포
            </button>
          </div>
        )}

        {/* Template cards */}
        <div className="ttg-cards">
          {filtered.map((t) => (
            <div key={t.id} className="ttg-card">
              <div className="ttg-card-header">
                <span className="ttg-card-icon">{ICON_MAP[t.icon ?? ""] ?? "📦"}</span>
                <div>
                  <strong>{t.nameKo ?? t.name}</strong>
                  <span className="ttg-card-badge">{CATEGORY_LABELS[t.category] ?? t.category}</span>
                </div>
              </div>
              <p className="ttg-card-desc">{t.description}</p>
              <div className="ttg-card-agents">
                {t.agentsPreview.map((a, i) => (
                  <span key={i} className={`ttg-agent-chip ${a.orgLevel}`}>
                    {a.displayName}
                    <span className="ttg-agent-type">{a.agentType}</span>
                  </span>
                ))}
              </div>
              <button
                className="button ttg-deploy-btn"
                disabled={isBusy}
                onClick={() => setConfirmTemplate(t)}
              >
                {deployMutation.isPending && confirmTemplate?.id === t.id
                  ? "배포 중..."
                  : `배포 (${t.agentCount}명)`}
              </button>
            </div>
          ))}
        </div>

        {/* Export / Import row */}
        <div className="ttg-io-row">
          <button
            className="button secondary"
            disabled={isBusy}
            onClick={() => exportMutation.mutate()}
          >
            {exportMutation.isPending ? "내보내기 중..." : "현재 팀 내보내기"}
          </button>
          <label className="button secondary ttg-import-label">
            팀 가져오기
            <input
              type="file"
              accept=".json"
              style={{ display: "none" }}
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file) {
                  setImportFile(file);
                  e.target.value = "";
                }
              }}
            />
          </label>
          {importFile && (
            <span className="ttg-import-info">
              {importFile.name}
              <button
                className="button"
                disabled={isBusy}
                onClick={handleImportFile}
                style={{ marginLeft: 4, padding: "2px 8px", fontSize: 11 }}
              >
                {importMutation.isPending ? "가져오는 중..." : "확인"}
              </button>
            </span>
          )}
        </div>

        {/* Result message */}
        {deployResult && (
          <p
            className="ttg-result"
            onClick={() => setDeployResult(null)}
            title="클릭하여 닫기"
          >
            {deployResult}
          </p>
        )}
        {(deployMutation.error || importMutation.error) && (
          <p className="ttg-error">
            {(deployMutation.error as Error)?.message ??
              (importMutation.error as Error)?.message ??
              "오류가 발생했습니다."}
          </p>
        )}

        {/* Confirm dialog */}
        {confirmTemplate && (
          <div className="ttg-confirm-overlay" onClick={() => setConfirmTemplate(null)}>
            <div className="ttg-confirm" onClick={(e) => e.stopPropagation()}>
              <p>
                <strong>{confirmTemplate.nameKo ?? confirmTemplate.name}</strong> 팀을 배포하면
                기존 에이전트가 모두 교체됩니다. 계속하시겠습니까?
              </p>
              <div className="ttg-confirm-agents">
                {confirmTemplate.agentsPreview.map((a, i) => (
                  <div key={i} className="ttg-confirm-agent">
                    <span className={`ttg-agent-chip ${a.orgLevel}`}>
                      {a.orgLevel === "orchestrator" ? "🎯" : "⚡"} {a.displayName}
                    </span>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>
                      {a.agentType} / {a.roleName}
                    </span>
                  </div>
                ))}
              </div>
              <div className="ttg-confirm-actions">
                <button
                  className="button"
                  disabled={isBusy}
                  onClick={() => deployMutation.mutate(confirmTemplate.id)}
                >
                  배포
                </button>
                <button
                  className="button secondary"
                  disabled={isBusy}
                  onClick={() => setConfirmTemplate(null)}
                >
                  취소
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
