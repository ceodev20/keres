import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from "react";
import { Loader2, Sparkles } from "lucide-react";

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
 * There is deliberately NO separate "Verify" button: Generate already proves
 * the script it writes, and a hand-edited script is proved by the Add button
 * itself (the parent calls `verify()` through the ref before storing the
 * step). One button, one proof, no redundant way to do the same thing.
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

/** The outcome of a proof run. */
export interface ScriptProof {
  ok: boolean;
  /** SHA-256 of the rendered output when the proof held. */
  hash: string | null;
  /** Honest reason when the proof failed. */
  error: string | null;
}

/** Imperative surface the parent uses to prove a script before storing it. */
export interface ScriptStepEditorHandle {
  /** Proves the current source. Resolves with the proof outcome. */
  verify: () => Promise<ScriptProof>;
}

const STARTER = `// Script: parse once, read fields. Runs at replay with zero model calls.
// Variables from earlier steps are listed above as "In scope:" — copy that
// EXACT name into the script; any other variable name does not exist.
// Pick selectors from what the value actually holds (Generate tells the AI
// the real tag counts), never from a guessed class name.
// Element maps carry tag/text/html/attrs: read link.text directly, and
// extract_attribute(link, "href") for links ("" when absent).
// NOTE: Rhai's native string calls MUTATE in place and return nothing —
// copy-then-mutate:  let clean = raw; clean.replace("$", ""); clean.trim();
// PREFER the non-mutating text_* tools below: text_trim, text_replace,
// text_split, text_join, text_upper, slugify, slug_to_title, strip_html_tags.
// This is Rhai, NOT JavaScript: NO C-style for(;;) — use for/in or while.
// Primitives: parse_html, extract_text, extract_table, parse_json,
// stringify_json, regex_* (incl. extract_all/captures/captures_all/split),
// text_* (clean/split/join/replace/slug), url_* (shape/segments/query),
// filter_rows, dedupe_rows, select_columns, sort_rows, pluck_column,
// count_by, flatten, random_*, write_csv, append_csv, parse_csv,
// read_file, write_file, append_file, file_exists, list_files,
// read_document, read_spreadsheet, read_json_file, write_markdown,
// write_spreadsheet, write_json, update_cell, set_cell, append_row,
// create_dir, list_dir, rename_file, copy_file, move_file, delete_file,
// http_get, http_post, current_time, format_date, log, fail.
//
// No variables in scope? That is fine for data cleaning: read a saved file
// by name, e.g.  let rows = parse_csv("todays_topics.csv");  and filter it.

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
export const ScriptStepEditor = forwardRef<
  ScriptStepEditorHandle,
  {
    initialSource?: string;
    initialVariable?: string;
    initialHash?: string | null;
    variables: string[];
    /** Live values of earlier steps — verify runs with these in scope. */
    varValues: Record<string, string>;
    onChange: (fragment: ScriptFragment) => void;
  }
>(function ScriptStepEditor(
  { initialSource, initialVariable, initialHash, variables, varValues, onChange },
  ref,
) {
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
  // The source the imperative `verify` must prove: the latest keystroke,
  // never a stale closure.
  const sourceRef = useRef(source);
  sourceRef.current = source;
  // AI disclosure: Generate calls a connected provider (and may take a
  // minute across self-repair attempts); the proof runs on this machine and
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

  // The fragment the parent currently holds. Refs keep `emit` stable so the
  // imperative `verify` never closes over a stale hash/source.
  const fragRef = useRef<ScriptFragment>({ source, variable, hash, verifiedFor });
  fragRef.current = { source, variable, hash, verifiedFor };

  const emit = useCallback(
    (next: Partial<ScriptFragment>) => {
      onChange({ ...fragRef.current, ...next });
    },
    [onChange],
  );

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

  const verify = useCallback(async (): Promise<ScriptProof> => {
    const current = sourceRef.current;
    if (!current.trim() || verifying) {
      return { ok: false, hash: null, error: "there is no script to prove yet" };
    }
    setVerifying(true);
    setError(null);
    setOutput(null);
    try {
      const result = await verifyScriptSource(current, varValues);
      if (result.ok) {
        setOutput(result.output ?? "");
        setHash(result.hash ?? null);
        setVerifiedFor(current);
        emit({ hash: result.hash ?? null, verifiedFor: current });
        return { ok: true, hash: result.hash ?? null, error: null };
      }
      const reason = result.error ?? "Verification failed.";
      setError(reason);
      setVerifiedFor(null);
      emit({ verifiedFor: null });
      return { ok: false, hash: null, error: reason };
    } catch (e) {
      const reason = String((e as Error)?.message ?? e).slice(0, 300);
      setError(reason);
      setVerifiedFor(null);
      emit({ verifiedFor: null });
      return { ok: false, hash: null, error: reason };
    } finally {
      setVerifying(false);
    }
  }, [verifying, varValues, emit]);

  // The parent proves the script when the step is stored — no second button.
  useImperativeHandle(ref, () => ({ verify }), [verify]);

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
          setError("Draft loaded but did not verify — it is proved again when you add the step.");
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
            ? `Generate uses AI (${aiNames!.join(", ")}). The proof runs on this machine and is always free.`
            : "Generate needs AI — no provider connected. Connect one under Workflows → AI providers. The proof runs on this machine and is always free."}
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
      ) : (
        <p className="text-[11px] text-faint" data-testid="script-no-scope">
          No run variables — fine for data cleaning: read a saved file by name (e.g.{" "}
          <code>parse_csv(&quot;data.csv&quot;)</code>).
        </p>
      )}
      <div className="flex items-start gap-2">
        <textarea
          value={request}
          onChange={(e) => setRequest(e.target.value)}
          rows={2}
          placeholder="Describe in plain English, e.g. clean data.csv into only topic rows"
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
      <div className="flex items-center gap-2" data-testid="script-proof">
        {verified ? (
          <span className="text-[11px] font-medium text-green-700 dark:text-green-400">
            Verified — output hash {hash?.slice(0, 12)}…
          </span>
        ) : verifying ? (
          <span className="text-[11px] text-faint">Proving the script…</span>
        ) : (
          <span className="text-[11px] text-faint">
            {hash
              ? "Edited since it was proved — it is proved again when you add the step."
              : "Not proved yet — it is proved when you add the step."}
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
});
