import { zodResolver } from "@hookform/resolvers/zod";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo } from "react";
import { useForm } from "react-hook-form";

import { createAgent } from "@/features/agent-management/api/agents-api";
import type { AgentType, OrgLevel } from "@/features/agent-management/model/types";
import {
  type AgentFormValues,
  agentFormSchema,
} from "@/features/agent-management/schema/agent-form-schema";
import {
  getRuntimeAgentGuidelines,
  getRuntimeProviders,
} from "@/features/runtime-control/api/runtime-api";
import type { RuntimeAgentGuidelineRole } from "@/features/runtime-control/model/runtime-types";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { getFieldErrorMessage } from "@/shared/lib/zod/error-map";

type AgentCreateFormProps = {
  onSuccess: () => void;
};

const defaultValues: AgentFormValues = {
  type: "codex",
  displayName: "",
  personaSummary: "",
  orgLevel: "worker",
  roleName: "",
  primaryGoal: "",
  modelOverride: "",
  domain: "",
};

const DOMAIN_OPTIONS = [
  { value: "", label: "자동 (없음)" },
  { value: "development", label: "개발 (Development)" },
  { value: "marketing", label: "마케팅 (Marketing)" },
  { value: "business", label: "사업 (Business)" },
  { value: "data", label: "데이터 (Data)" },
  { value: "content", label: "콘텐츠 (Content)" },
] as const;

const providerOptions: AgentType[] = ["codex", "claude", "gemini"];
const preferredProviderByOrgLevel: Record<OrgLevel, AgentType> = {
  orchestrator: "claude",
  worker: "codex",
};

function resolveRecommendedProvider(
  orgLevel: OrgLevel,
  providerStatusMap: Map<AgentType, { creatable: boolean; reason?: string }>,
) {
  const preferred = preferredProviderByOrgLevel[orgLevel];
  if (providerStatusMap.get(preferred)?.creatable) {
    return preferred;
  }

  return (
    providerOptions.find((provider) => providerStatusMap.get(provider)?.creatable) ||
    preferred
  );
}

const fallbackGuidelineRoles: RuntimeAgentGuidelineRole[] = [
  {
    roleName: "strategy-orchestrator",
    orgLevel: "orchestrator",
    sourcePath: "docs/agents/roles/strategy-orchestrator.md",
  },
  {
    roleName: "implementation-worker",
    orgLevel: "worker",
    sourcePath: "docs/agents/roles/implementation-worker.md",
  },
  {
    roleName: "data-analyst",
    orgLevel: "worker",
    sourcePath: "docs/agents/roles/data-analyst.md",
  },
];

export function AgentCreateForm({ onSuccess }: AgentCreateFormProps) {
  const queryClient = useQueryClient();
  const { workdir } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();

  const form = useForm<AgentFormValues>({
    resolver: zodResolver(agentFormSchema),
    defaultValues,
  });

  const providersQuery = useQuery({
    queryKey: queryKeys.runtime.providers(),
    queryFn: getRuntimeProviders,
    staleTime: 30_000,
    refetchOnWindowFocus: false,
  });

  const guidelineQuery = useQuery({
    queryKey: queryKeys.runtime.agentGuidelines(normalizedWorkdir || "none"),
    queryFn: () => getRuntimeAgentGuidelines(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 60_000,
    refetchOnWindowFocus: false,
  });

  const providerStatusMap = useMemo(() => {
    const map = new Map<AgentType, { creatable: boolean; reason?: string }>();
    for (const item of providersQuery.data?.providers ?? []) {
      map.set(item.provider, {
        creatable: item.creatable,
        reason: item.reason,
      });
    }
    return map;
  }, [providersQuery.data?.providers]);

  const orgLevelOptions = useMemo<OrgLevel[]>(() => {
    const fromServer = guidelineQuery.data?.orgLevels;
    if (fromServer && fromServer.length > 0) {
      return fromServer;
    }
    return ["orchestrator", "worker"];
  }, [guidelineQuery.data?.orgLevels]);

  const selectedOrgLevel = form.watch("orgLevel");
  const selectedRoleName = form.watch("roleName");

  const roleOptions = useMemo(() => {
    const allRoles = guidelineQuery.data?.roles ?? fallbackGuidelineRoles;
    const filtered = allRoles.filter((role) => role.orgLevel === selectedOrgLevel);
    return filtered.length > 0 ? filtered : allRoles;
  }, [guidelineQuery.data?.roles, selectedOrgLevel]);

  const selectedRole = useMemo(
    () => roleOptions.find((role) => role.roleName === selectedRoleName),
    [roleOptions, selectedRoleName],
  );

  useEffect(() => {
    if (!providersQuery.data) {
      return;
    }

    const current = form.getValues("type");
    const currentStatus = providerStatusMap.get(current);
    const dirtyType = !!form.formState.dirtyFields.type;
    const recommended = resolveRecommendedProvider(selectedOrgLevel, providerStatusMap);

    if (currentStatus?.creatable && dirtyType) {
      return;
    }
    if (current === recommended && currentStatus?.creatable) {
      return;
    }

    form.setValue("type", recommended, {
      shouldDirty: false,
      shouldTouch: true,
      shouldValidate: true,
    });
    form.clearErrors("type");
  }, [
    form,
    providerStatusMap,
    providersQuery.data,
    selectedOrgLevel,
    form.formState.dirtyFields.type,
  ]);

  useEffect(() => {
    if (!guidelineQuery.data) {
      return;
    }

    const currentOrgLevel = form.getValues("orgLevel");
    if (!orgLevelOptions.includes(currentOrgLevel)) {
      form.setValue("orgLevel", orgLevelOptions[0] ?? "worker", {
        shouldDirty: true,
        shouldTouch: true,
        shouldValidate: true,
      });
    }
  }, [form, guidelineQuery.data, orgLevelOptions]);

  useEffect(() => {
    const currentRole = form.getValues("roleName");
    if (roleOptions.length === 0) {
      return;
    }

    const hasCurrentRole = roleOptions.some((role) => role.roleName === currentRole);
    if (!hasCurrentRole) {
      form.setValue("roleName", roleOptions[0]!.roleName, {
        shouldDirty: true,
        shouldTouch: true,
        shouldValidate: true,
      });
    }
  }, [form, roleOptions]);

  const mutation = useMutation({
    mutationFn: (values: AgentFormValues) => createAgent(normalizedWorkdir, values),
    onSuccess: async () => {
      await queryClient.invalidateQueries({
        queryKey: queryKeys.agents.list(normalizedWorkdir || "none"),
      });
      await queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.orgChart(normalizedWorkdir || "none"),
      });
      await queryClient.invalidateQueries({
        queryKey: ["runtime", "scaling-status", normalizedWorkdir || "none"],
      });
      form.reset({
        ...defaultValues,
        orgLevel: orgLevelOptions[0] ?? "worker",
        roleName: roleOptions[0]?.roleName ?? "",
        modelOverride: "",
        domain: "",
      });
      onSuccess();
    },
  });

  const submit = form.handleSubmit(async (values) => {
    if (!normalizedWorkdir) {
      return;
    }

    const status = providerStatusMap.get(values.type);
    if (status && !status.creatable) {
      form.setError("type", {
        type: "validate",
        message: `${values.type} provider는 현재 설치되어 있지 않습니다.`,
      });
      return;
    }

    await mutation.mutateAsync(values);
  });

  return (
    <form className="form-grid" onSubmit={submit}>
      <div className="form-field">
        <label htmlFor="type">Agent Type (Provider)</label>
        <select id="type" className="agent-type-select" {...form.register("type")}>
          {providerOptions.map((provider) => {
            const status = providerStatusMap.get(provider);
            return (
              <option
                key={provider}
                value={provider}
                disabled={status ? !status.creatable : false}
              >
                {provider}
              </option>
            );
          })}
        </select>
        <span style={{ fontSize: "12px", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
          기본 전략: orchestrator=claude(기획/리스크), worker=codex(코딩). 필요 시 변경 가능.
        </span>
        <span className="error">{getFieldErrorMessage(form.formState.errors.type)}</span>
      </div>

      <div className="form-field">
        <label htmlFor="displayName">Display Name</label>
        <input id="displayName" {...form.register("displayName")} />
        <span className="error">
          {getFieldErrorMessage(form.formState.errors.displayName)}
        </span>
      </div>

      <div className="form-field">
        <label htmlFor="orgLevel">Org Level</label>
        <select id="orgLevel" {...form.register("orgLevel")}>
          {orgLevelOptions.map((level) => (
            <option key={level} value={level}>
              {level}
            </option>
          ))}
        </select>
        <span className="error">
          {getFieldErrorMessage(form.formState.errors.orgLevel)}
        </span>
      </div>

      <div className="form-field">
        <label htmlFor="roleName">Role Name</label>
        <select id="roleName" {...form.register("roleName")}>
          {roleOptions.length === 0 ? (
            <option value="" disabled>
              선택 가능한 역할이 없습니다.
            </option>
          ) : (
            roleOptions.map((role) => (
              <option key={`${role.orgLevel}:${role.roleName}`} value={role.roleName}>
                {role.roleName}
              </option>
            ))
          )}
        </select>
        <span className="error">
          {getFieldErrorMessage(form.formState.errors.roleName)}
        </span>
      </div>

      <div className="form-field">
        <label htmlFor="personaSummary">Persona Summary</label>
        <textarea
          id="personaSummary"
          className="vertical-resize-textarea"
          rows={3}
          {...form.register("personaSummary")}
        />
        <span className="error">
          {getFieldErrorMessage(form.formState.errors.personaSummary)}
        </span>
      </div>

      <div className="form-field">
        <label htmlFor="primaryGoal">Primary Goal</label>
        <textarea
          id="primaryGoal"
          className="vertical-resize-textarea"
          rows={2}
          {...form.register("primaryGoal")}
        />
        <span className="error">
          {getFieldErrorMessage(form.formState.errors.primaryGoal)}
        </span>
      </div>

      {/* P4: Domain Specialization */}
      <div className="form-field">
        <label htmlFor="domain">Domain (전문 분야)</label>
        <select id="domain" {...form.register("domain")}>
          {DOMAIN_OPTIONS.map((opt) => (
            <option key={opt.value} value={opt.value}>
              {opt.label}
            </option>
          ))}
        </select>
        <span style={{ fontSize: "12px", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
          도메인을 선택하면 해당 분야 전문 지식이 시스템 프롬프트에 자동 주입됩니다.
        </span>
      </div>

      {/* Phase 59: Per-role Model Override */}
      <div className="form-field">
        <label htmlFor="modelOverride">Model Override (Phase 59)</label>
        <input
          id="modelOverride"
          placeholder="예: claude-opus-4-5  (비워두면 자동 선택)"
          {...form.register("modelOverride")}
        />
        <span style={{ fontSize: "12px", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
          비워두면 역할 기반 자동 선택 (orchestrator=opus, worker=sonnet). 수동 지정 시 모든 단계에 적용됨.
        </span>
      </div>

      <div className="row">
        <button
          className="button"
          type="submit"
          disabled={mutation.isPending || !normalizedWorkdir || roleOptions.length === 0}
        >
          {mutation.isPending ? "생성 중..." : "에이전트 생성"}
        </button>
      </div>
    </form>
  );
}
