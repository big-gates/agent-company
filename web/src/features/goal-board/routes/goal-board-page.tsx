import { GoalBoardDnd } from "@/features/goal-board/ui/goal-board-dnd";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

export function GoalBoardPage() {
  usePageTitle("목표 보드");

  return (
    <PageShell
      title="Goal Board"
      description="dnd-kit 기반으로 목표 카드를 상태 칸반 간 이동할 수 있습니다."
    >
      <GoalBoardDnd />
    </PageShell>
  );
}
