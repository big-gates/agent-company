import { zodResolver } from "@hookform/resolvers/zod";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useForm } from "react-hook-form";

import { createAgent } from "@/features/agent-management/api/agents-api";
import {
  type AgentFormValues,
  agentFormSchema,
} from "@/features/agent-management/schema/agent-form-schema";
import { useAgentEditorStore } from "@/features/agent-management/store/agent-editor-store";
import { queryKeys } from "@/shared/api/query-keys";
import { getFieldErrorMessage } from "@/shared/lib/zod/error-map";

type AgentCreateFormProps = {
  onSuccess: () => void;
};

const defaultValues: AgentFormValues = {
  type: "codex",
  displayName: "",
  personaSummary: "",
  roleName: "",
  primaryGoal: "",
};

export function AgentCreateForm({ onSuccess }: AgentCreateFormProps) {
  const queryClient = useQueryClient();
  const { setPanelOpen } = useAgentEditorStore();

  const form = useForm<AgentFormValues>({
    resolver: zodResolver(agentFormSchema),
    defaultValues,
  });

  const mutation = useMutation({
    mutationFn: createAgent,
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: queryKeys.agents.list() });
      form.reset(defaultValues);
      setPanelOpen(false);
      onSuccess();
    },
  });

  const submit = form.handleSubmit(async (values) => {
    await mutation.mutateAsync(values);
  });

  return (
    <form className="form-grid" onSubmit={submit}>
      <div className="form-field">
        <label htmlFor="type">Agent Type</label>
        <select id="type" {...form.register("type")}>
          <option value="codex">codex</option>
          <option value="claude">claude</option>
          <option value="gemini">gemini</option>
        </select>
      </div>

      <div className="form-field">
        <label htmlFor="displayName">Display Name</label>
        <input id="displayName" {...form.register("displayName")} />
        <span className="error">
          {getFieldErrorMessage(form.formState.errors.displayName)}
        </span>
      </div>

      <div className="form-field">
        <label htmlFor="roleName">Role Name</label>
        <input id="roleName" {...form.register("roleName")} />
        <span className="error">
          {getFieldErrorMessage(form.formState.errors.roleName)}
        </span>
      </div>

      <div className="form-field">
        <label htmlFor="personaSummary">Persona Summary</label>
        <textarea id="personaSummary" rows={3} {...form.register("personaSummary")} />
        <span className="error">
          {getFieldErrorMessage(form.formState.errors.personaSummary)}
        </span>
      </div>

      <div className="form-field">
        <label htmlFor="primaryGoal">Primary Goal</label>
        <textarea id="primaryGoal" rows={2} {...form.register("primaryGoal")} />
        <span className="error">
          {getFieldErrorMessage(form.formState.errors.primaryGoal)}
        </span>
      </div>

      <div className="row">
        <button className="button" type="submit" disabled={mutation.isPending}>
          {mutation.isPending ? "생성 중..." : "에이전트 생성"}
        </button>
        <button
          className="button secondary"
          type="button"
          onClick={() => setPanelOpen(false)}
        >
          취소
        </button>
      </div>
    </form>
  );
}
