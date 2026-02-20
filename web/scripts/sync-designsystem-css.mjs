import { copyFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const webRoot = path.resolve(fileURLToPath(new URL("..", import.meta.url)));
const sourcePath = path.resolve(webRoot, "../designsystem/dist/web/material3.css");
const targetPath = path.resolve(webRoot, "src/app/styles/material3.css");

await copyFile(sourcePath, targetPath);

console.log(`Synced design token CSS to ${path.relative(webRoot, targetPath)}`);
