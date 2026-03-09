import type { RuntimeWorktreeItem } from "@/features/runtime-control/model/runtime-types";

export interface WorktreesSectionProps {
  worktreeRootLabel: string;
  runtimeWorktreeItems: RuntimeWorktreeItem[];
  isRefreshingWorktrees: boolean;
  onRefreshWorktrees: () => void;
  isDeleteAllWorktreesPending: boolean;
  onDeleteAllWorktrees: () => void;
  isDeleteWorktreePending: boolean;
  onDeleteWorktree: (key: string) => void;
}

export function scrollToApprovalInbox() {
  document
    .querySelector(".ceo-inbox-section")
    ?.scrollIntoView({ behavior: "smooth", block: "start" });
}

export function WorktreesSection({
  worktreeRootLabel,
  runtimeWorktreeItems,
  isRefreshingWorktrees,
  onRefreshWorktrees,
  isDeleteAllWorktreesPending,
  onDeleteAllWorktrees,
  isDeleteWorktreePending,
  onDeleteWorktree,
}: WorktreesSectionProps) {
  return (
    <div className="ceo-adv-section">
      <p className="ceo-adv-title">작업 워크트리</p>
      <p className="ceo-adv-hint">생성 위치: {worktreeRootLabel}</p>
      <div className="ceo-adv-actions">
        <button
          type="button"
          className="ceo-btn-ghost"
          onClick={onRefreshWorktrees}
          disabled={isRefreshingWorktrees}
        >
          {isRefreshingWorktrees ? "조회 중..." : "목록 새로고침"}
        </button>
        <button
          type="button"
          className="ceo-btn-danger"
          onClick={onDeleteAllWorktrees}
          disabled={isDeleteAllWorktreesPending || runtimeWorktreeItems.length === 0}
        >
          {isDeleteAllWorktreesPending ? "정리 중..." : "전체 삭제"}
        </button>
      </div>

      {runtimeWorktreeItems.length === 0 ? (
        <p className="ceo-adv-hint">현재 남아있는 작업 워크트리가 없습니다.</p>
      ) : (
        <div className="ceo-worktree-list">
          {runtimeWorktreeItems.map((item) => (
            <div key={item.key} className="ceo-worktree-item">
              <div className="ceo-worktree-meta">
                <code>{item.key}</code>
                <span>{item.branch || "-"}</span>
                <span>{item.head || "-"}</span>
              </div>
              <button
                type="button"
                className="ceo-btn-danger"
                onClick={() => onDeleteWorktree(item.key)}
                disabled={isDeleteWorktreePending}
              >
                삭제
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
