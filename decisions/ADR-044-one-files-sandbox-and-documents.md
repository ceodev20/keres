# ADR-044: One Files Sandbox, and Documents as First-Class Data

**Status:** Accepted
**Date:** October 2026
**Related:** ADR-043 (Rhai script steps), `src-tauri/src/documents/mod.rs`, `src-tauri/src/human/script.rs`, `src-tauri/src/commands/files.rs`, `src-tauri/src/storage/mod.rs`
**Owner directive:** "any files the script created is not being saved in the keres files sandbox directory we already have… the script should also support a primitive that lets us get any documents data like pdf, excel, markdown, etc."

## Context

Two problems showed up in the Script tool (ADR-043):

1. **A script's files were invisible.** Script steps wrote into
   `human_recordings/script_files/`, a private directory that the Files
   page never browsed. A user who asked a script to "save the results"
   could not open, share, or even find the file. Two sandboxes for one
   user's files is a bug, not a design.

2. **Scripts could only read text.** A script could read a `.csv` it had
   written, but not a PDF, a spreadsheet, a Word document, or a Markdown
   file. The Files page could preview those (through ad-hoc per-format
   code in the IPC layer) while the script engine could not — so the
   knowledge of "how to read a document" lived in the wrong place and
   existed twice.

## Decisions

### D1 — ONE saved-files sandbox

`StoragePaths::ai_files_dir` (`<data>/ai_files`) is the single root for
every user-facing file: the Files page, recorder uploads, agent
workspace tooling, and Script steps. It is created once, in
`StoragePaths`, and read from there — no subsystem recomputes the path.

The Script engine's `ScriptCtx.files_root` now points at that root, so
the sandbox resolver (`agent::workspace::resolve_sandboxed`) is
unchanged and still the only way a path becomes a real file: absolute
paths, `..`, and symlink escapes remain structural refusals.

Scripts gained folder operations (`create_dir`, `delete_file`,
`delete_dir`, `rename_file`, `copy_file`, `move_file`, `list_dir`,
`file_size`, `path_exists`) so a recipe can manage a small tree, not
just drop one file.

### D2 — Documents are a subsystem, not a special case

`src-tauri/src/documents/mod.rs` owns "what is in this file" for every
format Keres reads:

| family       | formats                         | result                           |
| ------------ | ------------------------------- | -------------------------------- |
| documents    | pdf, docx, odt, pptx, epub, rtf | text (+ page count for pdf)      |
| spreadsheets | xlsx, xlsm, xls, ods, csv, tsv  | header + rows (+ sheet names)    |
| prose        | markdown                        | text + headings + links + tables |
| structured   | json, xml, yaml, toml           | raw text (+ parsed json)         |
| markup       | html                            | visible text + title + links     |
| plain        | txt, log, anything else         | the text itself                  |

`read_document(path)` is the generic door — it detects the format and
returns a map with only the fields that carry data. The Files page, the
agent tools, and the Script engine all call it, so a PDF reads the same
way everywhere. Nothing in the module touches the filesystem outside the
path it is handed: the callers own the sandbox.

New dependencies, §26 justification each:

- **`pdf-extract 0.12`** (MIT): page-aware PDF text extraction. Pure
  Rust, actively maintained (Sept 2026). Rejected: hand-rolling a PDF
  parser (xref streams, CID fonts, ToUnicode CMaps — weeks of work and
  a permanent bug farm), and shelling out (no shell, §15).
- **`pulldown-cmark 0.13`** (MIT): CommonMark parsing for headings,
  links, and tables. Pure Rust, no dependencies beyond `bitflags`/
  `memchr`/`unicase`.

`calamine`, `csv`, `zip`, `scraper`, and `serde_json` were already
dependencies — spreadsheets, delimited text, office archives, HTML, and
JSON cost nothing new.

### D3 — Writing is a first-class half of the document surface

Reading without writing is a half-feature: "update the price in row 3
of the spreadsheet" is a request users make constantly. The Script
engine therefore also offers:

- `write_spreadsheet(path, columns, rows)` — writes `.xlsx` when the
  path says so, otherwise `.csv`.
- `write_json(path, value)`, `write_markdown(path, content)`.
- `update_cell(path, row, column, value)` — row index into the data
  rows, column by index **or** by name.
- `set_cell(path, column, value, match_column, match_value)` — the
  find-and-update form.
- `append_row(path, cells)`.

Each table editor reads the table, changes it, and writes it back with
the header intact. An edited `.xlsx` is rewritten, so cell formatting is
not preserved — stated plainly in the AI guidance rather than discovered
by surprise. A `.csv` keeps everything it had.

### D4 — One way to prove a script; no second button

The authoring gate (ADR-043 D4) stays: a script is proved against live
inputs before it becomes a step. What changed is the shape. Generate
already proves what it writes, so a separate "Verify" button was a
second way to do the same thing — and the way users forgot. The Add
button now proves the script itself (through an editor ref) and refuses
to store an unproven one. The editor shows proof state, not a button.

`SCRIPT_PRIMITIVES_VERSION` moves 2 → 3. The bump is additive (new
primitives only), so `SCRIPT_MIN_COMPATIBLE_VERSION` stays 1 and v1/v2
scripts keep their exact meaning.

## Consequences

- A file a script writes is a file the user can open. One tree, one
  resolver, one mental model.
- A recipe can read a PDF, a spreadsheet, a Word file, a Markdown file,
  or a JSON file without knowing which one it is, and can update a
  spreadsheet in place.
- The Files page and the script engine can no longer disagree about
  what a file contains: they call the same reader.
- An edited `.xlsx` loses formatting. Documented in the guide and in
  this ADR; a future "edit cells in place" would need a real XLSX
  editor, which is deliberately not in scope.
