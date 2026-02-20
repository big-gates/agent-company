import {
  type GoalCard,
  type GoalStatus,
  seedGoals,
} from "@/features/goal-board/model/goal";
import { createImmerStore } from "@/shared/state/create-store";

export const GOAL_STATUSES: GoalStatus[] = ["todo", "in_progress", "blocked", "done"];

type GoalBoardColumns = Record<GoalStatus, GoalCard[]>;

type MoveGoalInput = {
  activeId: string;
  fromStatus: GoalStatus;
  toStatus: GoalStatus;
  overId?: string;
};

type GoalBoardState = {
  columns: GoalBoardColumns;
  moveGoal: (input: MoveGoalInput) => void;
};

function createInitialColumns() {
  return GOAL_STATUSES.reduce((acc, status) => {
    acc[status] = seedGoals
      .filter((goal) => goal.status === status)
      .map((goal) => ({ ...goal }));
    return acc;
  }, {} as GoalBoardColumns);
}

const initialColumns = createInitialColumns();

export const useGoalBoardStore = createImmerStore<GoalBoardState>((set) => ({
  columns: initialColumns,
  moveGoal: ({ activeId, fromStatus, toStatus, overId }) => {
    set((state) => {
      const fromColumn = state.columns[fromStatus];
      const activeIndex = fromColumn.findIndex((goal) => goal.id === activeId);

      if (activeIndex < 0) {
        return;
      }

      const [activeGoal] = fromColumn.splice(activeIndex, 1);

      if (!activeGoal) {
        return;
      }

      const targetColumn = state.columns[toStatus];
      const targetIndex = overId
        ? targetColumn.findIndex((goal) => goal.id === overId)
        : targetColumn.length;
      const insertIndex = targetIndex < 0 ? targetColumn.length : targetIndex;

      if (fromStatus !== toStatus) {
        activeGoal.status = toStatus;
      }

      targetColumn.splice(insertIndex, 0, activeGoal);
    });
  },
}));
