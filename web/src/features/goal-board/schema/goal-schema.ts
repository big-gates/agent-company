import { z } from "zod";

export const goalStatusSchema = z.enum(["todo", "in_progress", "blocked", "done"]);
