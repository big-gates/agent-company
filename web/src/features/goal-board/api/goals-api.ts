import { seedGoals, type GoalCard } from "@/features/goal-board/model/goal";

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

export async function listGoalCards(): Promise<GoalCard[]> {
  await wait(100);
  return seedGoals.map((goal) => ({ ...goal }));
}
