import { readFileSync } from "node:fs";

function fail(message) {
  console.error(`Cloud schema check failed: ${message}`);
  process.exit(1);
}

const model = readFileSync("src-tauri/src/tasks/model.rs", "utf8");
const taskMatch = /pub const TASK_SCHEMA_VERSION: u32 = (\d+);/.exec(model);
if (!taskMatch) fail("TASK_SCHEMA_VERSION was not found in src-tauri/src/tasks/model.rs");
const taskSchema = Number(taskMatch[1]);

const service = readFileSync("server/src/cloud/service.ts", "utf8");
const serverMatch = /export const CLOUD_TASK_SCHEMA_VERSION = (\d+);/.exec(service);
if (!serverMatch) fail("CLOUD_TASK_SCHEMA_VERSION was not found in server/src/cloud/service.ts");
const serverSchema = Number(serverMatch[1]);
if (serverSchema !== taskSchema) {
  fail(`server expects schema ${serverSchema}, desktop writes schema ${taskSchema}`);
}

const wrangler = readFileSync("server/wrangler.toml", "utf8");
const configured = [...wrangler.matchAll(/^KERES_CLOUD_RUNNER_SCHEMA\s*=\s*"(\d+)"/gm)].map(
  (match) => Number(match[1]),
);
if (configured.length < 2) {
  fail("KERES_CLOUD_RUNNER_SCHEMA must be set for both staging and production");
}
for (const value of configured) {
  if (value < taskSchema) {
    fail(`configured runner schema ${value} is older than task schema ${taskSchema}`);
  }
}

console.log(`Cloud schema integrity: OK (desktop=${taskSchema}, server=${serverSchema})`);
