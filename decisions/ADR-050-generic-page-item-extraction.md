# ADR-050 — Generic Page Item Extraction

**Status:** Accepted  
**Date:** November 2026  
**Supersedes:** nothing; extends ADR-049.

## Context

The Script step worked on Jumia because its cards are semantic and the page's
markup is regular. Fiverr failed for a different reason: its cards are outside
the page's `<main>` landmark and its category page contains class names such as
`category-page` and `gig-header`. The old chrome detector matched those words
as **substrings** and discarded the card subtree as navigation. The catalog
therefore reported only "1 of 284 links in main", the model saw a furniture-heavy
page, and it produced an all-links sweep. Generated class names (`_15macpw0`)
made the selector worse.

Fixing Fiverr with a Fiverr-specific selector would repeat the same mistake on
the next site. The Script tool must read a listing page from structure that is
common to shops, marketplaces, directories, forums and search results.

## Decision

1. **Chrome detection is token-aware, not substring-based.** A class/id token
   marks chrome only when it is a strong navigation token (`nav`, `menu`,
   `sidebar`, `cookie`, ...) or a qualified site container (`site-header`,
   `page-footer`, `category-rail`). `category-page`, `gig-header` and
   `card-footer` are content. Broad words such as `category`, `header`,
   `footer`, `search`, `banner` and `promo` are deliberately not enough on
   their own.
2. **Repeated containers are detected before landmarks.** A repeated card/row
   signature with enough text and links is the strongest evidence of a listing.
   `<main>` remains useful evidence, never the sole authority: Fiverr's cards
   are outside its only main landmark.
3. **Nested cards are counted once.** A card that nests a same-class wrapper
   (`div.basic-gig-card > div.basic-gig-card`) is one item, not two. This keeps
   the catalog and the model's row count from doubling.
4. **`extract_items(html[, container_selector])` is the high-level listing
   primitive.** It detects the strongest repeated container, then reads each
   item's own fields:
   - `title` (heading, semantic name/title, link title attribute, or the
     strongest anchor);
   - `url` (title anchor preferred, otherwise the most detail-shaped href);
   - `price` (semantic price, price-like class, or currency pattern);
   - `rating` (semantic rating, rating/star class, or `4.9` shape);
   - `review_count` (semantic count, count class, parenthesized count such as
     Fiverr's `( 72 )`, or a bare numeric count element);
   - `description`, `seller`, `image` when actually present.
5. **The local extractor is a fallback, not a second truth.** When every AI
   provider fails, Generate builds a small Rhai recipe from `extract_items`,
   maps the requested columns, and runs the same dry-run proof and source
   grounding gate as an AI draft. The result is labeled **Local page analysis**
   and is never accepted unverified.
6. **Promptless coverage is not claimed.** The extractor covers repeated item
   listings. A page with no repeated container still needs a real selector, and
   a request for fields the page does not contain returns empty values rather
   than invented data.

## Consequences

- A listing works without knowing a site's class names and without an AI
  provider; the same recipe shape works on Jumia and Fiverr.
- Fiverr's review count is read from `rating-count-number`, not guessed from
  the rating.
- Generated CSS classes are still rejected as selector evidence. Local
  extraction uses structure and semantics, not a build hash.
- The primitive surface is additive: `SCRIPT_PRIMITIVES_VERSION = 6`;
  existing v1-v5 scripts keep their meaning.
- The local extractor cannot promise semantic perfection. It promises that
  every emitted value exists in the item's own region and that a failed proof
  writes and sends nothing.

## Alternatives rejected

- **Fiverr-specific selectors.** They fix one deployment and fail the next.
- **Trust `<main>` alone.** Many sites put cards outside the landmark or split
  the page into multiple landmarks.
- **Another model call to choose selectors.** It adds cost, latency and a
  second source of hallucination; the structural analyzer is deterministic.
- **Letting the model write an all-links fallback.** A flat link dump is not a
  card extraction and is explicitly rejected by ADR-049.

## Update (Nov-03): item signals, generic fields and the table gate

The `reddit_test1` run showed a second failure mode: the page's repeated
containers included a sort/filter rail and dialog furniture, and the merchant
field vocabulary (`rating`/`review_count`) leaked into a forum request. Two
classes of mistake had to be closed without adding a Reddit rule:

1. **Choose containers by item signals, not by repeat count.** A candidate
   must contain a title-like link, a detail-shaped URL, a date or a count.
   Candidates are scored by quality, precision (`quality * 2 >= matches`) and
   richness, so a broad `div.flex` wrapper cannot outrank the real post unit.
   Semantic `data-testid`/custom-element/class tokens (`post`, `card`, `item`,
   `result`) are candidates; utility classes are not item evidence.
2. **Chrome detection ignores layout utilities.** Whole class tokens are
   matched exactly; compound chrome (`site-header`, `main-nav`, `category-rail`)
   is matched from plain class/id components, but tokens with CSS arbitrary
   values (`min-h-[calc(...)]`, `xs:[&.flex-sidebar]:...`) are skipped.
   Layout state like `flex-nav-expanded` is not navigation. This prevents one
   Tailwind class from hiding the entire content tree.
3. **The field vocabulary is engine-agnostic.** `extract_items` now reads
   `votes` (votes/points/upvotes/score), `comments` (comments/replies),
   `date` (time[datetime]/timestamp attributes) and `author`, alongside the
   commerce fields. Aliases (`score`, `upvotes`, `comment_count`,
   `date_posted`, `posted`) keep recipes simple. Relative URLs resolve against
   `<base>`, canonical or `og:url`. The catalog prints field coverage and a
   sample, and the guide maps votes/comments/date explicitly instead of
   reusing product-review fields.
4. **The proof gate understands the CSV shape.** An array-of-arrays output
   with a header row is now validated like object rows: incomplete rows,
   columns empty in every row, a same-path/short-label/query-only navigation
   rail, and ungrounded values are rejected. Grounding checks both markup
   attributes (href, datetime) and readable text (titles split by inline
   highlight spans). Playback runs the same gate before writing, so a stale
   bad script fails with "regenerate it" instead of writing a bad CSV.

The extractor remains site-agnostic: the real Reddit fixture is read through
the same `extract_items` primitive that reads cards on a shop page, and no
selectors or column names are keyed to `reddit.com`.

## Update 2 (Nov-04): empty results are failures, and schema.org is a fallback

A header-only CSV was accepted as a successful run, so an Upwork profile that
was actually showing a Cloudflare challenge produced an empty file and no
error. The extractor also had one shot at structural detection.

1. **A challenge/consent/login shell is a page state, not an empty listing.**
   `page_state_problem` reports a solve-it-in-the-browser error from strong
   title/visible-text evidence. It does not flag a normal page that merely
   embeds a Turnstile widget.
2. **No data rows means no successful extraction.** The gate recognises empty
   arrays, header-only tables, blank data rows and empty objects. It rejects
   them when the page state, repeated-item evidence, field coverage or request
   says this is a listing. Playback proves the script in dry-run before any
   file write, so a rejected proof leaves no empty CSV. A non-listing empty
   answer remains valid.
3. **Extraction is a portfolio, not one selector.** Repeated structural
   containers, semantic `article`/row/list elements, and schema.org
   `ItemList`/`Product`/`Article` payloads are scored by title/url/field
   completeness; the best candidate wins. This is how a page with generated
   class names or an ambiguous wrapper can still be read without a site rule.
4. **`name` and `title` are distinct.** `name` is the seller/author when the
   card exposes one (including a profile link), otherwise the title. A
   marketplace script requesting `name, title, rating, price, url` now gets
   seller and service/headline separately; a forum still gets title/author.

The rule remains structural and site-agnostic: JSON-LD is a standards-based
fallback, not an Upwork/Reddit exception. The real Reddit fixture and the
synthetic Upwork-style/business-card fixtures pass through the same primitive.
