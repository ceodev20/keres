import { useEffect, useState } from "react";
import { FlaskConical, Loader2, Sparkles } from "lucide-react";

import { verifyScriptSource, generateScriptSource } from "../services/humanRecording";
import { providerStatus as fetchProviderStatus } from "../services/agent";
import { Button } from "./ui";

/**
 * Authoring editor for Script steps (AI-authored scripts over fixed
 * Rust primitives). The verify gate runs the candidate against live inputs
 * BEFORE it can be added: only a verified script becomes a step, so replay
 * trusts it and costs zero model calls. Editing the source after a verify
 * invalidates the proof — the parent gates adding on `verifiedFor === source`.
 *
 * Variable bridge (script ↔ browser): earlier steps' live values arrive via
 * `varValues` and ride both directions — verify executes with them in scope
 * and generate sends a name+preview catalog so the AI uses real variable
 * names instead of inventing them. What verifies here is what replays.
 */
export interface ScriptFragment {
  source: string;
  variable: string;
  hash: string | null;
  verifiedFor: string | null;
}

const STARTER = `// Script: parse once, read fields. Runs at replay with zero model calls.
// Variables from earlier steps are listed above as "In scope:" — copy that
// EXACT name into the script; any other variable name does not exist.
// Pick selectors from what the value actually holds (Generate tells the AI
// the real tag counts), never from a guessed class name.
// Element maps carry tag/text/html/attrs: read link.text directly, and
// extract_attribute(link, "href") for links ("" when absent).
// NOTE: Rhai string calls MUTATE in place and return nothing —
// copy-then-mutate:  let clean = raw; clean.replace("$", ""); clean.trim();
// (there is no string to_upper(); use make_upper() the same way).
// This is Rhai, NOT JavaScript: NO C-style for(;;) — use for/in or while.
// Primitives: parse_html, extract_text, extract_table, parse_json,
// stringify_json, regex_*, random_*, write_csv, append_csv, parse_csv,
// read_file, write_file, append_file, file_exists, list_files,
// http_get, http_post, current_time, format_date, log, fail.

let links = parse_html(page_source, "a[href]");
let rows = [];
for link in links {
    let name = link.text;
    name.trim();
    let url = extract_attribute(link, "href");
    if name.len() > 0 && url.len() > 0 { rows.push(#{"name": name, "url": url}); }
}
rows
`;

/** Generate ships the live values as-is: the Rust side summarizes each one
 * structurally (tag counts, real hrefs, JSON keys) so the model chooses real
 * selectors instead of guessing. A 120-char slice here is what made models
 * conclude the page was "truncated" and invent class names. */
export function ScriptStepEditor({
  initialSource,
  initialVariable,
  initialHash,
  variables,
  varValues,
  onChange,
}: {
  initialSource?: string;
  initialVariable?: string;
  initialHash?: string | null;
  variables: string[];
  /** Live values of earlier steps — verify runs with these in scope. */
  varValues: Record<string, string>;
  onChange: (fragment: ScriptFragment) => void;
}) {
  const [source, setSource] = useState(initialSource ?? STARTER);
  const [variable, setVariable] = useState(initialVariable ?? "");
  const [verifying, setVerifying] = useState(false);
  const [generating, setGenerating] = useState(false);
  const [request, setRequest] = useState("");
  const [output, setOutput] = useState<string | null>(null);
  const [hash, setHash] = useState<string | null>(initialHash ?? null);
  const [verifiedFor, setVerifiedFor] = useState<string | null>(
    initialHash && initialSource ? initialSource : null,
  );
  const [error, setError] = useState<string | null>(null);
  // AI disclosure: Generate calls a connected provider (and may take a
  // minute across self-repair attempts); Verify runs on this machine and
  // is always free. Users with no provider see why Generate can't run.
  const [aiNames, setAiNames] = useState<string[] | null>(null);
  useEffect(() => {
    let cancelled = false;
    fetchProviderStatus()
      .then((list) => {
        if (!cancelled) {
          setAiNames(list.filter((p) => p.configured).map((p) => p.displayName));
        }
      })
      .catch(() => {
        if (!cancelled) setAiNames([]);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  const aiReady = aiNames === null ? null : aiNames.length > 0;

  const emit = (
    next: Partial<ScriptFragment>,
    base?: { source: string; variable: string; hash: string | null; verifiedFor: string | null },
  ) => {
    const current = base ?? { source, variable, hash, verifiedFor };
    onChange({ ...current, ...next });
  };

  const changeSource = (next: string) => {
    setSource(next);
    setError(null);
    // Any edit after a verify invalidates the proof (hash stays for display).
    if (verifiedFor !== null && next !== verifiedFor) setVerifiedFor(null);
    emit({ source: next, verifiedFor: next === verifiedFor ? verifiedFor : null });
  };

  const changeVariable = (next: string) => {
    setVariable(next);
    emit({ variable: next });
  };

  const verify = async () => {
    if (!source.trim() || verifying) return;
    setVerifying(true);
    setError(null);
    setOutput(null);
    try {
      const result = await verifyScriptSource(source, varValues);
      if (result.ok) {
        setOutput(result.output ?? "");
        setHash(result.hash ?? null);
        setVerifiedFor(source);
        emit({ hash: result.hash ?? null, verifiedFor: source });
      } else {
        setError(result.error ?? "Verification failed.");
        setVerifiedFor(null);
        emit({ verifiedFor: null });
      }
    } catch (e) {
      setError(String((e as Error)?.message ?? e).slice(0, 300));
      setVerifiedFor(null);
      emit({ verifiedFor: null });
    } finally {
      setVerifying(false);
    }
  };

  const verified = verifiedFor !== null && verifiedFor === source;
  const generate = async () => {
    if (!request.trim() || generating) return;
    setGenerating(true);
    setError(null);
    try {
      const result = await generateScriptSource(request.trim(), varValues);
      if (result.error || !result.source) {
        setError(result.error ?? "The AI returned no script — try rephrasing.");
      } else {
        changeSource(result.source);
        if (result.verified && result.hash) {
          // Proven against the live variables during generation: one click done.
          setOutput(result.output ?? "");
          setHash(result.hash);
          setVerifiedFor(result.source);
          emit({ hash: result.hash, verifiedFor: result.source });
        } else if (!result.syntaxOk) {
          setError(
            `Draft loaded, but it does not parse yet (${result.syntaxError ?? "syntax error"}) — describe the fix and generate again, or edit by hand.`,
          );
        } else {
          setError(
            "Draft loaded but did not verify — press Verify now to see why, or generate again.",
          );
        }
      }
    } catch (e) {
      setError(String((e as Error)?.message ?? e).slice(0, 300));
    } finally {
      setGenerating(false);
    }
  };
  return (
    <div className="space-y-2">
      <p className="text-[11px] text-muted">
        Describe what you want in plain English — the AI writes the script and proves it against
        your live values, so Generate usually finishes verified. Only a verified script can be
        added.
      </p>
      <p className="text-[11px] text-faint" data-testid="script-ai-note">
        {aiReady === null
          ? "Checking AI providers…"
          : aiReady
            ? `Generate uses AI (${aiNames!.join(", ")}). Verify runs on this machine and is always free.`
            : "Generate needs AI — no provider connected. Connect one under Workflows → AI providers. Verify runs on this machine and is always free."}
      </p>
      {variables.length ? (
        <p className="text-[11px] text-faint" data-testid="script-scope">
          In scope:{" "}
          {variables
            .map((name) => {
              const size = varValues[name]?.length ?? 0;
              return size === 0
                ? `${name} (empty — run the extract first)`
                : `${name} (${size.toLocaleString()} chars)`;
            })
            .join(" · ")}
        </p>
      ) : null}
      <div className="flex items-start gap-2">
        <textarea
          value={request}
          onChange={(e) => setRequest(e.target.value)}
          rows={2}
          placeholder="Describe in plain English, e.g. extract products into products.csv"
          aria-label="Describe the script in plain English"
          className="min-w-0 flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-xs"
        />
        <Button
          size="sm"
          onClick={() => void generate()}
          disabled={!request.trim() || generating || aiReady === false}
          title={
            aiReady === false
              ? "Connect an AI provider first (Workflows → AI providers)"
              : "Generate with AI (may take a minute while it proves the script)"
          }
        >
          {generating ? (
            <>
              <Loader2 size={13} className="animate-spin" /> Writing…
            </>
          ) : (
            <>
              <Sparkles size={13} /> Generate
            </>
          )}
        </Button>
      </div>
      <textarea
        value={source}
        onChange={(e) => changeSource(e.target.value)}
        rows={10}
        spellCheck={false}
        placeholder="// Script over the registered primitives"
        className="w-full rounded-xl border border-line bg-surface px-3 py-2 font-mono text-xs"
      />
      <div className="flex items-center gap-2">
        <select
          value={variable}
          onChange={(e) => changeVariable(e.target.value)}
          className="min-w-0 flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          aria-label="Save result into variable"
        >
          <option value="">Save result into…</option>
          {variables.map((v) => (
            <option key={v} value={v}>
              {v}
            </option>
          ))}
        </select>
        <input
          value={variable}
          onChange={(e) => changeVariable(e.target.value)}
          placeholder="or new name"
          aria-label="New variable name"
          className="w-32 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
        />
      </div>
      <div className="flex items-center gap-2">
        <Button size="sm" onClick={() => void verify()} disabled={!source.trim() || verifying}>
          {verifying ? (
            <>
              <Loader2 size={13} className="animate-spin" /> Verifying…
            </>
          ) : (
            <>
              <FlaskConical size={13} /> Verify now
            </>
          )}
        </Button>
        {verified ? (
          <span className="text-[11px] font-medium text-green-700 dark:text-green-400">
            Verified — output hash {hash?.slice(0, 12)}…
          </span>
        ) : (
          <span className="text-[11px] text-faint">
            {hash ? "Edited since verify — verify again." : "Not verified yet."}
          </span>
        )}
      </div>
      {error ? (
        <p
          role="alert"
          className="rounded-xl bg-red-50 px-3 py-2 text-xs text-red-800 dark:bg-red-950 dark:text-red-200"
        >
          {error}
        </p>
      ) : null}
      {output !== null && !error ? (
        <pre className="max-h-32 overflow-y-auto rounded-xl bg-surface px-3 py-2 font-mono text-[11px]">
          {output.slice(0, 2000)}
        </pre>
      ) : null}
    </div>
  );
}
