# CLI — agents, tasks, schedules, AI providers

## Agents

```bash
keres agent list
keres agent create "Watcher" --helper --profile "Client A" \
  --provider google --model gemini-2.5-flash
keres agent get "Watcher"
keres agent run "Watcher" --goal "Check the inbox" [--wait]
keres agent cancel <EXECUTION_ID>
keres agent pause <EXECUTION_ID>
keres agent resume <EXECUTION_ID>
keres agent executions "Watcher"
keres agent memory "Watcher" [--add "note"|--clear]
keres agent delete "Watcher"
```

Providers: `openai`, `anthropic`, `google`, `deepseek`, `openrouter`, `xai`,
`groq`, `mistral`, `together`, `fireworks`, `ollama_cloud`, `ollama_local`,
`lmstudio`, `vllm`, `openai_compatible`.

## Tasks

```bash
keres task list [--status draft|ready|running|scheduled|failed]
keres task create "Daily report" --agent "Watcher" --goal "Summarize inbox"
keres task create "Replay nairaland" --recording hrec_123
keres task get "Daily report"
keres task validate "Daily report"
keres task run "Daily report"
keres task pause / resume / cancel / rearm "Daily report"
keres task duplicate "Daily report"
keres task attempts "Daily report"
keres task deliveries "Daily report"
```

## Schedules

Human presets are the default; cron is available for advanced users.

```bash
keres schedule list
keres schedule set --task "Daily report" --every daily --at 09:00 \
  --timezone "Africa/Lagos"
keres schedule preview --task "Daily report" --count 5
keres schedule pause --task "Daily report"
keres schedule resume --task "Daily report"
keres schedule clear --task "Daily report"
```

Options: `--every daily|weekday|weekend|weekly|monthly|once|interval`,
`--at HH:MM`, `--days mon,wed,fri`, `--date 15`, `--once-at ISO`,
`--interval-ms N`, `--cron "0 9 * * *"`.

## AI providers

```bash
keres provider status
keres provider setup google --api-key "..."     # prefer env/stdin in scripts
keres provider model google gemini-2.5-flash
keres provider default google
keres provider test google
```

Keys are stored in the OS keyring and are never printed. For scripts, pass the
key through `KERES_PROVIDER_KEY` or stdin where supported.
