# Keres Backend Platform (Stage 27)

**Isolation rule (hard): this directory NEVER compiles with the main app.**

- The desktop app builds from root `package.json` (`src/`), Rust from
  `src-tauri/Cargo.toml`. Neither references `server/`.
- `server/` has its own `package.json`, `tsconfig.json`, and test runner.
  Root `tsc`, `vite build`, `eslint`, and `tauri build` all ignore it
  (see root `eslint.config.js`, `.prettierignore`, `vite.config.ts`).
- The only contract between desktop and backend is HTTPS + `openapi.yaml`
  (mirrors `api/AUTH_API.md` §2–§4). No shared source imports.
- Secrets (Supabase service key, Cloudflare token, DB password) travel via
  environment variables / `wrangler secret` / `.dev.vars` only. Never commit
  them. `opencode_input.txt` stays gitignored.

## Layout

```text
server/
├── package.json + tsconfig.json + vitest.config.ts (isolated toolchain)
├── wrangler.toml (Worker boundary; no secrets inside)
├── .dev.vars.example (local dev only; real .dev.vars is gitignored)
├── src/ (Worker: router + auth/entitlements/devices/security/supabase)
├── supabase/migrations/ (service-data schema + RLS; no workspace tables)
├── openapi.yaml (HTTP contract; mirrors api/AUTH_API.md)
├── scripts/deploy.md (Supabase link/push + wrangler deploy runbook)
└── test/ (endpoint + contract tests, run from server/ only)
```

## Commands (run from `server/`)

- `npm install` — install the isolated toolchain
- `npm test` — contract + unit tests (no network, no secrets)
- `npm run typecheck` — `tsc --noEmit -p .`
- `npm run deploy:db` — `supabase db push` (needs `SUPABASE_ACCESS_TOKEN`)
- `npm run deploy:worker` — `wrangler deploy` (needs `CLOUDFLARE_API_TOKEN`)
