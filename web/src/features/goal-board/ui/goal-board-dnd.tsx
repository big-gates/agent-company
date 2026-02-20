import {
  DndContext,
  DragOverlay,
  type DragEndEvent,
  type DragStartEvent,
  useDroppable,
} from "@dnd-kit/core";
import {
  SortableContext,
  useSortable,
  verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { useMemo, useState } from "react";

import { type GoalCard, type GoalStatus } from "@/features/goal-board/model/goal";
import {
  GOAL_STATUSES,
  useGoalBoardStore,
} from "@/features/goal-board/store/goal-board-store";
import { useDefaultDndSensors } from "@/shared/lib/dnd/sensors";
import { cn } from "@/shared/utils/cn";

const STATUS_LABELS: Record<GoalStatus, string> = {
  todo: "To Do",
  in_progress: "In Progress",
  blocked: "Blocked",
  done: "Done",
};

type ColumnProps = {
  status: GoalStatus;
  goals: GoalCard[];
};

type GoalItemProps = {
  goal: GoalCard;
  status: GoalStatus;
};

function GoalItem({ goal, status }: GoalItemProps) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } =
    useSortable({
      id: goal.id,
      data: {
        type: "goal",
        status,
      },
    });

  const style = {
    transform: CSS.Transform.toString(transform),
    transition: isDragging ? "none" : transition,
    touchAction: "none",
  };

  return (
    <li
      ref={setNodeRef}
      style={style}
      className={cn("goal-item", isDragging && "dragging")}
      {...attributes}
      {...listeners}
    >
      <strong>{goal.title}</strong>
      <p>{goal.owner}</p>
      <span className="badge">{goal.priority}</span>
    </li>
  );
}

function GoalColumn({ status, goals }: ColumnProps) {
  const { setNodeRef } = useDroppable({
    id: `column-${status}`,
    data: {
      type: "column",
      status,
    },
  });

  return (
    <article className="goal-column" ref={setNodeRef}>
      <h4>{STATUS_LABELS[status]}</h4>
      <SortableContext items={goals.map((goal) => goal.id)} strategy={verticalListSortingStrategy}>
        <ul className="goal-items">
          {goals.map((goal) => (
            <GoalItem key={goal.id} goal={goal} status={status} />
          ))}
        </ul>
      </SortableContext>
    </article>
  );
}

export function GoalBoardDnd() {
  const sensors = useDefaultDndSensors();
  const { columns, moveGoal } = useGoalBoardStore();
  const [activeGoalId, setActiveGoalId] = useState<string | null>(null);

  const activeGoal = useMemo(() => {
    if (!activeGoalId) {
      return null;
    }

    for (const status of GOAL_STATUSES) {
      const found = columns[status].find((goal) => goal.id === activeGoalId);
      if (found) {
        return found;
      }
    }

    return null;
  }, [activeGoalId, columns]);

  const handleDragStart = (event: DragStartEvent) => {
    setActiveGoalId(String(event.active.id));
  };

  const handleDragEnd = (event: DragEndEvent) => {
    setActiveGoalId(null);

    const { active, over } = event;

    if (!over) {
      return;
    }

    const fromStatus = active.data.current?.status as GoalStatus | undefined;

    if (!fromStatus) {
      return;
    }

    const overType = over.data.current?.type as "goal" | "column" | undefined;

    let toStatus: GoalStatus | undefined;
    let overId: string | undefined;

    if (overType === "column") {
      toStatus = over.data.current?.status as GoalStatus | undefined;
    }

    if (overType === "goal") {
      toStatus = over.data.current?.status as GoalStatus | undefined;
      overId = String(over.id);
    }

    if (!toStatus) {
      return;
    }

    moveGoal({
      activeId: String(active.id),
      fromStatus,
      toStatus,
      overId,
    });
  };

  return (
    <DndContext
      sensors={sensors}
      onDragStart={handleDragStart}
      onDragEnd={handleDragEnd}
      onDragCancel={() => setActiveGoalId(null)}
    >
      <div className="goal-board">
        {GOAL_STATUSES.map((status) => (
          <GoalColumn key={status} status={status} goals={columns[status]} />
        ))}
      </div>

      <DragOverlay>
        {activeGoal ? (
          <div className="goal-item">
            <strong>{activeGoal.title}</strong>
            <p>{activeGoal.owner}</p>
            <span className="badge">{activeGoal.priority}</span>
          </div>
        ) : null}
      </DragOverlay>
    </DndContext>
  );
}
