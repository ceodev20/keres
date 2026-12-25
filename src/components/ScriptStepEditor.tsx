import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from "react";
import { Loader2, Sparkles, Undo2 } from "lucide-react";

import {
  verifyScriptSource,
  generateScriptSource,
  mappedFilePreview,
  type MappedPreview,
} from "../services/humanRecording";
import { providerStatus as fetchProviderStatus } from "../services/agent";
import { Button } from "./ui";
import { WorkspaceFilePicker } from "./WorkspaceFilePicker";
import type { ScriptBatchSpec } from "../types";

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
  /** Plain-language request that produced the script (shown as the step label). */
  summary?: string;
  source: string;
  variable: string;
  hash: string | null;
  verifiedFor: string | null;
  batch?: ScriptBatchSpec | null;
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
// extract_items returns each item's real fields: title, name, url, description,
// price, rating, review_count, seller, image, votes, comments, date, author.
// name is the seller/author when the card has one, otherwise the title. It
// also falls back to schema.org ItemList/Product data when CSS is ambiguous.
// Map the request to the fields the page actually has - votes are not
// rating, and comments are not review_count (those are shop-review fields).
// A header-only result is not success: fix the page/container or fail.
// Primitives: parse_html, extract_items, extract_text, extract_table,
// parse_json, stringify_json, regex_* (incl. extract_all/captures/captures_all/split),
// text_* (clean/split/join/replace/slug), url_* (shape/segments/query),
// filter_rows, dedupe_rows, select_columns, sort_rows, pluck_column,
// count_by, flatten, to_number, to_float, to_int, sort_rows_numeric,
// first_rows, random_*, write_csv, append_csv, parse_csv, write_pdf,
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
    initialBatch?: ScriptBatchSpec | null;
    variables: string[];
    /** Live values of earlier steps — verify runs with these in scope. */
    varValues: Record<string, string>;
    /** Live recorder page: authoring can prove browser/page recipes. */
    sessionId?: string | null;
    pageId?: string | null;
    /** Profile in context: generation may attach its running browser. */
    profileId?: string | null;
    onChange: (fragment: ScriptFragment) => void;
  }
>(function ScriptStepEditor(
  {
    initialSource,
    initialVariable,
    initialHash,
    initialBatch,
    variables,
    varValues,
    sessionId,
    pageId,
    profileId,
    onChange,
  },
  ref,
) {
  const [source, setSource] = useState(initialSource ?? STARTER);
  const [variable, setVariable] = useState(initialVariable ?? "");
  // A new variable is one input, not a select and an input both showing the
  // same name (the duplicate the owner saw). The select switches between an
  // existing variable and the "new variable" input.
  const usingNewVariable = variable === "" || !variables.includes(variable);
  const [verifying, setVerifying] = useState(false);
  const [generating, setGenerating] = useState(false);
  const [request, setRequest] = useState("");
  const [output, setOutput] = useState<string | null>(null);
  const [hash, setHash] = useState<string | null>(initialHash ?? null);
  const [verifiedFor, setVerifiedFor] = useState<string | null>(
    initialHash && initialSource ? initialSource : null,
  );
  const [error, setError] = useState<string | null>(null);
  // Refinement history is lightweight: prompts + status, never full source.
  // The source editor is the canonical memory; history only resolves phrases
  // like "do that for every row".
  const [history, setHistory] = useState<Array<{ prompt: string; status: string; error?: string }>>(
    [],
  );
  const [undoStack, setUndoStack] = useState<string[]>([]);
  const [batch, setBatch] = useState<ScriptBatchSpec | null>(initialBatch ?? null);
  const [batchPicking, setBatchPicking] = useState(false);
  const [batchPreview, setBatchPreview] = useState<MappedPreview | null>(null);
  const [batchSample, setBatchSample] = useState<Record<string, string>>({});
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
  const fragRef = useRef<ScriptFragment>({
    summary: request,
    source,
    variable,
    hash,
    verifiedFor,
    batch,
  });
  fragRef.current = { summary: request, source, variable, hash, verifiedFor, batch };

  const emit = useCallback(
    (next: Partial<ScriptFragment>) => {
      onChange({ ...fragRef.current, ...next });
    },
    [onChange],
  );

  const changeSource = (next: string) => {
    const nextVerifiedFor = next === verifiedFor ? verifiedFor : null;
    setSource(next);
    setError(null);
    // Any edit after a verify invalidates the proof (hash stays for display).
    if (verifiedFor !== null && next !== verifiedFor) setVerifiedFor(null);
    // Keep the imperative proof/emitter ref current immediately: generation
    // emits source and hash in two steps, and a stale ref would overwrite the
    // drafted source with the previous one.
    fragRef.current = { ...fragRef.current, source: next, verifiedFor: nextVerifiedFor };
    emit({ source: next, verifiedFor: nextVerifiedFor });
  };

  const changeVariable = (next: string) => {
    setVariable(next);
    emit({ variable: next });
  };
  const changeBatch = (next: ScriptBatchSpec | null) => {
    setBatch(next);
    fragRef.current = { ...fragRef.current, batch: next };
    emit({ batch: next });
    if (!next?.filePath) {
      setBatchPreview(null);
      setBatchSample({});
    }
  };
  const previewBatchFile = useCallback(async (next: ScriptBatchSpec) => {
    if (!next.filePath.trim()) return;
    try {
      const format = next.format || next.filePath.split(".").pop()?.toLowerCase() || "csv";
      const preview = await mappedFilePreview({
        path: next.filePath,
        format,
        mode: "rows",
        mapping: next.columnMap ?? {},
        rowVar: next.rowVar || "row",
      });
      setBatchPreview(preview);
      setBatchSample(preview.sample ?? {});
    } catch {
      setBatchPreview(null);
      setBatchSample({});
    }
  }, []);
  useEffect(() => {
    if (initialBatch?.filePath) {
      void previewBatchFile(initialBatch);
    }
  }, [initialBatch, previewBatchFile]);

  const verify = useCallback(async (): Promise<ScriptProof> => {
    const current = sourceRef.current;
    if (!current.trim() || verifying) {
      return { ok: false, hash: null, error: "there is no script to prove yet" };
    }
    setVerifying(true);
    setError(null);
    setOutput(null);
    try {
      const result = await verifyScriptSource(
        current,
        { ...varValues, ...batchSample },
        undefined,
        sessionId,
        pageId,
      );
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
  }, [verifying, varValues, batchSample, sessionId, pageId, emit]);

  // The parent proves the script when the step is stored — no second button.
  useImperativeHandle(ref, () => ({ verify }), [verify]);

  const verified = verifiedFor !== null && verifiedFor === source;
  const refinable = source.trim().length > 0 && source !== STARTER;
  const rememberSource = (previous: string) => {
    if (!previous.trim() || previous === STARTER) return;
    setUndoStack((stack) => [...stack.slice(-4), previous]);
  };
  const undo = () => {
    const previous = undoStack[undoStack.length - 1];
    if (!previous) return;
    setUndoStack((stack) => stack.slice(0, -1));
    changeSource(previous);
    setError(null);
  };
  const startOver = () => {
    if (source !== STARTER) {
      rememberSource(source);
    }
    setSource(STARTER);
    setRequest("");
    setError(null);
    setOutput(null);
    setHash(null);
    setVerifiedFor(null);
    setHistory([]);
    emit({ source: STARTER, hash: null, verifiedFor: null, summary: "" });
  };
  const generate = async () => {
    if (!request.trim() || generating) return;
    const latestSource = sourceRef.current;
    const refining = latestSource.trim().length > 0 && latestSource !== STARTER;
    const requestText = request.trim();
    setGenerating(true);
    setError(null);
    emit({ summary: requestText });
    try {
      const result = await generateScriptSource(
        requestText,
        { ...varValues, ...batchSample },
        sessionId,
        pageId,
        profileId,
        {
          currentSource: refining ? latestSource : undefined,
          mode: refining ? "refine" : "create",
          history: history.slice(-6),
          lastError: error?.slice(0, 2000) ?? undefined,
          batchMode: batch !== null,
        },
      );
      if (result.error || !result.source) {
        const reason = result.error ?? "The AI returned no script - try rephrasing.";
        setError(reason);
        setHistory((turns) => [
          ...turns.slice(-5),
          { prompt: requestText, status: "failed", error: reason.slice(0, 500) },
        ]);
      } else {
        rememberSource(latestSource);
        changeSource(result.source);
        setHistory((turns) => [
          ...turns.slice(-5),
          {
            prompt: requestText,
            status: result.verified ? "verified" : result.syntaxOk ? "draft" : "syntax error",
            error: result.syntaxOk ? undefined : (result.syntaxError ?? undefined),
          },
        ]);
        if (result.verified && result.hash) {
          // Proven against the live variables during generation: one click done.
          setOutput(result.output ?? "");
          setHash(result.hash);
          setVerifiedFor(result.source);
          emit({ hash: result.hash, verifiedFor: result.source });
        } else if (!result.syntaxOk) {
          setError(
            `Draft loaded, but it does not parse yet (${result.syntaxError ?? "syntax error"}) - describe the fix and generate again, or edit by hand.`,
          );
        } else {
          setError("Draft loaded but did not verify - it is proved again when you add the step.");
        }
      }
    } catch (e) {
      const reason = String((e as Error)?.message ?? e).slice(0, 300);
      setError(reason);
      setHistory((turns) => [
        ...turns.slice(-5),
        { prompt: requestText, status: "failed", error: reason },
      ]);
    } finally {
      setGenerating(false);
    }
  };
  return (
    <div className="space-y-2">
      <p className="text-[11px] text-muted">
        {refinable
          ? "Refine the current draft in plain English. The AI already sees the code, so describe only the next change - no need to paste the script back."
          : "Describe what you want in plain English - the AI writes the script and proves it against your live values, so Generate usually finishes verified. Only a verified script can be added."}
      </p>
      {source.includes("browser_refresh_sniff") || source.includes("http_get_sniffed") ? (
        <p className="text-[11px] text-faint" data-testid="script-transport-note">
          Profile cookies and request headers are captured by the browser transport and stay in
          Rust. They are intentionally never written into the script source. A browser tab is
          required when a challenge or cookie refresh is needed.
        </p>
      ) : null}
      <p className="text-[11px] text-faint" data-testid="script-ai-note">
        {aiReady === null
          ? "Checking AI providers…"
          : aiReady
            ? `Generate uses AI (${aiNames!.join(", ")}). The proof runs on this machine and is always free.`
            : "No AI provider connected. Generate will try the local page extractor; connect one under Workflows → AI providers for custom scripts. The proof runs on this machine and is always free."}
      </p>
      {variables.some((name) => name.startsWith("trigger.")) ? (
        <p className="text-[11px] text-faint" data-testid="script-trigger-scope">
          Event data is available as <code>trigger.field</code> and <code>payload.field</code> at
          runtime. Use <code>trigger_get("path", "default")</code> for optional fields.
        </p>
      ) : null}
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
          {sessionId && pageId ? (
            <>
              {" "}
              A live page is attached: <code>page_source</code> is filled automatically, and{" "}
              <code>browser_visit(url)</code> can open a site with the profile&apos;s cookies and
              challenge clearance.
            </>
          ) : null}
        </p>
      )}
      <div
        className="rounded-xl border border-line bg-surface2/40 px-3 py-2"
        data-testid="script-batch"
      >
        <label className="flex cursor-pointer items-center gap-2 text-xs text-text">
          <input
            type="checkbox"
            checked={batch !== null}
            onChange={(e) => {
              if (e.target.checked) {
                changeBatch({
                  filePath: "",
                  format: "",
                  rowVar: "row",
                  columnMap: {},
                  limit: null,
                  outputPath: null,
                });
              } else {
                changeBatch(null);
              }
            }}
            className="accent-brand-500"
          />
          Run this recipe once for each row in a saved file
        </label>
        {batch ? (
          <div className="mt-2 space-y-2">
            <div className="flex flex-wrap items-center gap-2">
              <Button
                size="sm"
                variant="secondary"
                type="button"
                onClick={() => setBatchPicking(true)}
              >
                Choose rows file...
              </Button>
              <span
                className="min-w-0 flex-1 truncate text-[10px] text-muted"
                title={batch.filePath}
              >
                {batch.filePath || "No file chosen - CSV, Excel, JSON or TXT"}
              </span>
            </div>
            {batchPreview ? (
              <p className="text-[10px] text-faint">
                {batchPreview.totalRows} row{batchPreview.totalRows === 1 ? "" : "s"} - each pass
                fills {batchPreview.boundVars.join(", ") || "row"}. The body returns one row; the
                runtime builds the array and writes the output file.
              </p>
            ) : null}
            <div className="grid grid-cols-2 gap-2">
              <label className="text-[10px] text-muted">
                Limit rows (empty = all)
                <input
                  value={batch.limit ?? ""}
                  onChange={(e) => {
                    const value = e.target.value.replace(/[^\d]/g, "");
                    changeBatch({ ...batch, limit: value ? Number(value) : null });
                  }}
                  className="mt-1 w-full rounded-lg border border-line bg-surface px-2 py-1 text-xs"
                />
              </label>
              <label className="text-[10px] text-muted">
                Output file (empty = variable only)
                <input
                  value={batch.outputPath ?? ""}
                  onChange={(e) => changeBatch({ ...batch, outputPath: e.target.value || null })}
                  placeholder="results.json"
                  className="mt-1 w-full rounded-lg border border-line bg-surface px-2 py-1 text-xs"
                />
              </label>
            </div>
          </div>
        ) : null}
      </div>
      {batchPicking ? (
        <WorkspaceFilePicker
          title="Choose the rows file"
          onPick={(absolute) => {
            setBatchPicking(false);
            if (!batch) return;
            const ext = absolute.split(".").pop()?.toLowerCase() ?? "csv";
            const base = absolute.split(/[\\/]/).pop() ?? "rows";
            const stem = base.replace(/\.[^.]+$/, "");
            const next = {
              ...batch,
              filePath: absolute,
              format: ext,
              outputPath: batch.outputPath || `${stem}_results.json`,
            };
            changeBatch(next);
            void previewBatchFile(next);
          }}
          onClose={() => setBatchPicking(false)}
        />
      ) : null}
      <div className="flex items-start gap-2">
        <textarea
          value={request}
          onChange={(e) => {
            setRequest(e.target.value);
            emit({ summary: e.target.value });
          }}
          rows={2}
          placeholder={
            refinable
              ? 'Describe the next change, e.g. "now do every row and keep date and author"'
              : "Describe in plain English, e.g. clean data.csv into only topic rows"
          }
          aria-label={
            refinable ? "Describe the script change" : "Describe the script in plain English"
          }
          className="min-w-0 flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-xs"
        />
        <Button
          size="sm"
          onClick={() => void generate()}
          disabled={!request.trim() || generating}
          title={
            aiReady === false
              ? "No AI provider - generation will try the local extractor"
              : refinable
                ? "Refine the current draft with AI (the current code is sent automatically)"
                : "Generate with AI (may take a minute while it proves the script)"
          }
        >
          {generating ? (
            <>
              <Loader2 size={13} className="animate-spin" /> Writing…
            </>
          ) : (
            <>
              <Sparkles size={13} /> {refinable ? "Refine" : "Generate"}
            </>
          )}
        </Button>
      </div>
      {refinable ? (
        <div className="flex flex-wrap gap-1.5" data-testid="script-refine-chips">
          {[
            "Do this for every row",
            "Keep only title, url and content",
            "Add the post date and author",
            "Use HTTP; browser only on challenge",
          ].map((chip) => (
            <button
              key={chip}
              type="button"
              onClick={() => setRequest((prev) => (prev.trim() ? `${prev.trim()} ${chip}` : chip))}
              className="rounded-full border border-line bg-surface px-2 py-1 text-[10px] text-muted hover:text-text"
            >
              {chip}
            </button>
          ))}
        </div>
      ) : null}
      {history.length ? (
        <details
          className="rounded-xl border border-line bg-surface2/40 px-3 py-2 text-[11px]"
          data-testid="script-history"
        >
          <summary className="cursor-pointer text-muted">
            Authoring history ({history.length})
          </summary>
          <ul className="mt-2 space-y-1">
            {history.map((turn, index) => (
              <li key={`${index}-${turn.prompt}`} className="text-faint">
                <span className="text-text">{turn.prompt}</span> - {turn.status}
                {turn.error ? `: ${turn.error.slice(0, 160)}` : ""}
              </li>
            ))}
          </ul>
        </details>
      ) : null}
      <textarea
        value={source}
        onChange={(e) => changeSource(e.target.value)}
        rows={10}
        spellCheck={false}
        placeholder="// Script over the registered primitives"
        className="w-full rounded-xl border border-line bg-surface px-3 py-2 font-mono text-xs"
      />
      <div className="flex flex-wrap items-center gap-2">
        {refinable ? (
          <Button
            size="sm"
            variant="ghost"
            type="button"
            onClick={() => {
              if (verified && !window.confirm("Start over and discard the verified script?"))
                return;
              startOver();
            }}
          >
            Start over
          </Button>
        ) : null}
        {undoStack.length ? (
          <Button size="sm" variant="ghost" type="button" onClick={undo}>
            <Undo2 size={12} /> Undo
          </Button>
        ) : null}
        {refinable ? (
          <span className="text-[10px] text-faint">The AI sees this exact draft.</span>
        ) : null}
      </div>
      <div className="flex items-center gap-2">
        <select
          value={usingNewVariable ? "__new__" : variable}
          onChange={(e) => changeVariable(e.target.value === "__new__" ? "" : e.target.value)}
          className="min-w-0 flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          aria-label="Save result into variable"
        >
          <option value="__new__">New variable…</option>
          {variables.map((v) => (
            <option key={v} value={v}>
              {v}
            </option>
          ))}
        </select>
        {usingNewVariable ? (
          <input
            value={variable}
            onChange={(e) => changeVariable(e.target.value)}
            placeholder="New variable name"
            aria-label="New variable name"
            className="min-w-0 flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
          />
        ) : null}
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
        <div
          role="alert"
          className="rounded-xl bg-red-50 px-3 py-2 text-xs text-red-800 dark:bg-red-950 dark:text-red-200"
        >
          <p>{error}</p>
          <button
            type="button"
            onClick={() => setRequest(`Fix this error: ${error.slice(0, 800)}`)}
            className="mt-1 font-medium underline"
          >
            Fix with AI
          </button>
        </div>
      ) : null}
      {output !== null && !error ? (
        <pre className="max-h-32 overflow-y-auto rounded-xl bg-surface px-3 py-2 font-mono text-[11px]">
          {output.slice(0, 2000)}
        </pre>
      ) : null}
    </div>
  );
});
