export type DashboardCompoundFollowUpSuggestion = {
  summary: string;
  directiveDraft: string;
};

export type DashboardCompoundFollowUpQueryState = {
  enabled: boolean;
  refetchInterval: false | number;
};

export type DashboardAutoFollowUpControlState = {
  canApplyFollowUpDraft: boolean;
  canEnableAutoFollowUp: boolean;
};
