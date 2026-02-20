import { z } from "zod";

export const logFilterSchema = z.object({
  keyword: z.string().max(40).optional(),
  level: z.enum(["all", "info", "warning", "error"]),
});
