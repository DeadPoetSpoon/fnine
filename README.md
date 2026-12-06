# Fnine

A self-hosted EPUB reading service written in Rust. Upload, manage, and read your ebooks right in the browser — no database required.

## Features

- **EPUB Upload** — Supports EPUB 2 and EPUB 3 formats. Metadata (title, author, cover) is extracted automatically.
- **Online Reader** — Clean chapter-by-chapter reading experience with a built-in table of contents sidebar. Untitled spine parts inherit the previous chapter's title with numbered, localized continuation labels.
- **Publisher Endnotes** — Compact superscript markers stay attached to their preceding text. Select a marker to open its actual text in an accessible popup, including separate note documents, CSS-styled superscripts, and locally grouped circled-number notes without links.
- **Manual Reading Progress** — Select the pushpin to save your current position, or the adjacent jump icon to restore the latest saved position. The latest manual save wins across devices. Scrolling, switching chapters, and leaving the page never save progress.
- **Bookmarks** — Select the star to save a named location, defaulting to the chapter title and chapter percentage. Manage names and deletions in book details; the reader's paginated list shows bookmark links only.
- **Annotations & Notes** — Highlight text, choose a color, and attach personal notes to any passage.
- **Library Controls** — Continue reading, sort by title/author/upload/last-read, and filter unread, reading, or finished books.
- **Annotation Editing** — Edit notes/colors in a paginated list with compact mobile controls.
- **Manual Completion** — Confirm that a book is finished, or undo that status, independently of its saved reading position.
- **Multi-language** — English and Chinese (中文) UI. Easy to add more.
- **Themes** — Light, dark, and sepia reading themes; saved language/theme settings apply by default.
- **Custom Fonts** — Upload your own `.ttf` or `.woff2` font files for the reader.
- **No Database** — All data is persisted as plain TOML files on disk. Zero configuration, easy to back up.
- **In-memory Caching** — Chapter content and book lists are cached in memory for fast responses.
- **Docker Ready** — Multi-stage Dockerfile with `cargo-chef` for efficient builds. Compressed final image based on Alpine.

## Screenshots

*Screenshots coming soon.*

## Quick Start

### With Docker

```bash
docker run -d \
  --name fnine \
  -p 127.0.0.1:3000:3000 \
  -v fnine-data:/app/data \
  ghcr.io/deadpoetspoon/fnine:latest
```

### From Source

**Prerequisites:** Rust 1.96+ (edition 2024).

```bash
git clone https://github.com/DeadPoetSpoon/fnine.git
cd fnine
cargo run --locked --release
```

The server will start at `http://127.0.0.1:3000`. Run from the repository root so the `static/` assets are available.

## Configuration

Fnine is configured via environment variables:

| Variable        | Default    | Description                  |
| --------------- | ---------- | ---------------------------- |
| `FNINE_HOST`    | `127.0.0.1`  | IP address to bind to (container default: `0.0.0.0`) |
| `FNINE_PORT`    | `3000`     | Port to listen on            |
| `FNINE_DATA_DIR`| `./data`   | Directory for persistent data |

## Reading and Storage Guarantees

Version 0.8.0 keeps existing resume positions and removes automatic progress saving and the farthest-position shortcut. Previously inferred finished states must be confirmed manually. Bookmarks and annotations do not overwrite saved progress. Lists show 10 items per page; bookmarks and annotations have independent page controls. An untitled first spine item is named “Cover” if it contains readable text, otherwise it is skipped without changing stored chapter indices. Markdown note export has been removed.

Fnine is a **text-first** reader: paragraphs, entities, Unicode, navigation labels, and note text are supported. Publisher CSS, illustrations, equations, and rich note formatting are not reproduced. Broken note targets show an explicit unavailable message; Fnine never retrieves external note URLs or renders uploaded HTML directly.

Only **one process** may use a data directory. Requests coordinate TOML mutations with cache access; saves use unique, synced temporary files and atomic replacement. Import/deletion journals are recovered at startup. This is not a distributed database or a promise of multi-file transactional snapshots.

On Unix, saves also sync the parent directory after replacement. Windows keeps file syncing and atomic replacement but skips this Unix directory operation, which otherwise causes saving to return an access-denied error.

Older books migrate on first reading. Original metadata/progress/annotations are backed up under `data/backups/`; uniquely located annotations are reattached, ambiguous annotations remain available with a review warning. A progress location that cannot be mapped safely resumes at the beginning of that chapter. Existing font filenames are migrated into an inventory with generated IDs.

Limits: 50 MiB EPUB multipart requests, 10 MiB font files (plus bounded multipart overhead), 256 KiB JSON/forms, 16 KiB per annotation quote/note, 16 MiB per expanded EPUB resource, 256 MiB total expansion, and 10,000 archive entries. Chapter caching is bounded to 64 MiB, navigation caching to 4 MiB, and parsing to two blocking jobs. Notes are text-only and bounded to 64 KiB each / 4 MiB per chapter.

## Private Deployment and Backups

There is **no authentication**: anyone able to reach the server can read, upload, edit, or delete data. Keep the default loopback publication or use a trusted private network/authenticated reverse proxy. Deliberate LAN access requires `FNINE_HOST=0.0.0.0` for source runs and an intentional host port binding for Docker.

The container runs as **root by default** for compatibility with existing data mounts; upgrading does not require changing ownership to UID `10001`. For optional non-root operation, add `--user fnine:fnine` to `docker run` before the image name. This account uses UID/GID `10001`; stop Fnine and ensure the entire mounted data directory is writable by that identity before switching. Non-root operation limits container privileges but is not the default.

Mutation requests with a browser Origin must match the host and scheme; cross-site Fetch Metadata requests are rejected. Non-browser clients without Origin remain supported. A trusted HTTPS reverse proxy must preserve Host and set `X-Forwarded-Proto: https`; never expose this unauthenticated service publicly merely because it has Origin checks.

To back up: stop Fnine, copy the **entire** data directory (including EPUBs, fonts, TOML, journals, and migration backups), then restart. To restore: stop Fnine, restore that complete copy, correct ownership, and restart one instance. Do not edit TOML behind a running instance or copy a live directory as if it were a consistent snapshot. The data directory must be trusted local storage, not writable by untrusted users.

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
npm ci
npx playwright install chromium
npm run test:browser
```

Browser tests use an installed `/usr/bin/chromium` when available; set `FNINE_BROWSER` to override it. Font-loading checks use an installed DejaVu, Liberation, or iA Writer TTF; set `FNINE_TEST_FONT` to a valid TTF path otherwise. Node/Playwright are development-only and are not required by the server. Synthetic EPUB fixtures cover EPUB 2/3 endnotes, reciprocal numeric links, CSS superscripts, repeated local circled markers, and misprinted labels with explicit list values. Ambiguous or missing note bodies are reported as unavailable rather than guessed.

To audit local EPUBs containing notes without changing library data, and optionally test their popups in an isolated Chromium test library:

```bash
FNINE_TEST_BOOKS=data/books cargo test --locked --offline local_epub_endnote_regression -- --ignored --nocapture
FNINE_TEST_BOOKS=data/books npm run test:browser
```

The audit checks every spine chapter for unresolved references and unchanged chapter text/coordinates. It expects each EPUB in the directory to contain at least one recognizable note. The browser check opens a real note popup from each EPUB; original files and library records remain untouched.

## Project Structure

```
fnine/
├── src/
│   ├── main.rs           # Entry point, router setup
│   ├── config.rs         # Environment configuration
│   ├── state.rs          # Shared application state
│   ├── error.rs          # Unified error type
│   ├── cache/
│   │   └── mod.rs        # In-memory cache
│   ├── db/
│   │   ├── mod.rs
│   │   ├── store.rs      # Generic TOML-backed persistent store
│   │   ├── books.rs      # Book data model
│   │   ├── progress.rs   # Reading progress data model
│   │   ├── annotations.rs# Annotation data model
│   │   └── settings.rs   # User settings data model
│   ├── epub/
│   │   ├── mod.rs
│   │   └── parser.rs     # EPUB metadata & chapter extraction
│   ├── handlers/
│   │   ├── mod.rs
│   │   ├── library.rs    # Home, upload form, book detail, cover image
│   │   ├── reader.rs     # Reader page with chapter navigation
│   │   ├── api_books.rs  # Upload / delete book API
│   │   ├── api_progress.rs  # Save reading progress API
│   │   ├── api_annotations.rs# CRUD annotations API
│   │   └── api_settings.rs  # Settings page & font upload
│   └── i18n/
│       ├── mod.rs
│       ├── translations.rs  # Translation loading & flattening
│       ├── en.toml          # English translations
│       └── zh.toml          # Chinese translations
├── templates/
│   ├── base.html            # Base layout with nav
│   ├── index.html           # Library home (book grid)
│   ├── upload.html          # Upload form
│   ├── book_detail.html     # Book detail with annotations
│   ├── reader.html          # Online reader
│   ├── settings.html        # Settings page
│   └── components/
│       └── book_card.html   # Reusable book card component
├── static/
│   ├── css/                 # Stylesheets
│   └── js/                  # Client-side JavaScript
├── data/                    # Default data directory (mounted as volume in Docker)
│   ├── books/               # Stored EPUB files
│   ├── covers/              # Extracted cover images
│   ├── fonts/               # User-uploaded fonts
│   ├── fonts.toml           # Font inventory (generated IDs and display names)
│   ├── staging/             # Bounded upload staging
│   ├── imports/             # Recoverable import journals
│   ├── deletions/           # Recoverable deletion journals
│   ├── backups/             # Legacy normalization backups
│   ├── annotations/         # Per-book annotation TOML files
│   ├── bookmarks/           # Per-book bookmark TOML files
│   ├── books.toml           # Book metadata index
│   ├── progress.toml        # Reading progress per book
│   └── settings.toml        # User settings
├── Dockerfile               # Multi-stage Docker build
├── Cargo.toml               # Rust dependencies
└── .github/workflows/       # CI/CD pipelines
    ├── ci.yml               # Format, lint, build, test
    └── docker.yml            # Build & push Docker image
```

## Technology Stack

| Component     | Crate / Technology            |
| ------------- | ----------------------------- |
| Web Framework | [axum](https://crates.io/crates/axum) 0.8 |
| Templating    | [askama](https://crates.io/crates/askama) 0.16 |
| EPUB Parsing  | [rbook](https://crates.io/crates/rbook) 0.7 |
| Async Runtime | [tokio](https://crates.io/crates/tokio) 1.52 |
| Serialization | [serde](https://crates.io/crates/serde) + [toml](https://crates.io/crates/toml) |
| Middleware    | [tower-http](https://crates.io/crates/tower-http) 0.7 |
| Logging       | [tracing](https://crates.io/crates/tracing) 0.1 |
| IDs           | [uuid](https://crates.io/crates/uuid) 1.23 (v4) |
| Timestamps    | [chrono](https://crates.io/crates/chrono) 0.4 |

## API Overview

### Edge app and Tailscale HTTPS

Fnine is installable as an Edge PWA. Open the library using your existing Tailscale HTTPS URL and select **Install app** when it appears in the navigation, or install through Edge's **Apps** menu. Launching it from the Start menu opens a standalone window. Use a browser-trusted HTTPS certificate; localhost/loopback HTTP also works for development, while ordinary LAN HTTP does not provide full PWA support.

The Service Worker caches application static assets and an offline notice only. It does not cache book content, library pages, API data, or writes. Offline navigation shows the notice; saving still requires a connection and reports failure. Reload after reconnecting. Static assets prefer fresh network responses.

If your Tailscale certificate/proxy already serves working HTTPS reads and writes, keep that deployment. Fnine continues listening on HTTP, with TLS terminated by Tailscale Serve. For a new deployment, run the following on the Fnine host (for Docker, use its published host port):

```sh
tailscale serve --bg http://127.0.0.1:3000
tailscale serve status
```

Use the HTTPS URL shown in the status output. Other HTTPS proxies must preserve the original `Host` and set `X-Forwarded-Proto: https`. To verify the actual deployment, upload a test EPUB over HTTPS, save progress, create/edit/delete bookmarks and annotations, and reload to check persistence. Install from Edge, relaunch, and verify reading and saving in the app window. Existing working Serve configurations do not need to be replaced.

### Versioned REST and OpenAPI

The new JSON API lives under `/api/v1`. Its generated OpenAPI document is at `/openapi.json`, with interactive Swagger UI at `/docs/`. Documentation assets are bundled and do not require a CDN. Existing page routes and legacy API responses remain compatible.

| Method | Path under `/api/v1` | Operation |
| --- | --- | --- |
| GET | `/books` | List books with `page`, `sort`, `status` |
| GET | `/recent` | Last-read book, falling back to latest upload |
| GET | `/books/{id}` | Metadata and relative cover/reader URLs |
| GET | `/books/{id}/toc` | Table of contents; optional `lang=zh` or `en` |
| GET | `/books/{id}/chapters/{chapter}` | Canonical plain text and EPUB notes; optional `lang` |
| GET / PUT | `/books/{id}/progress` | Read/save progress; GET returns `null` if none is saved |
| PATCH | `/books/{id}/status` | Set finished status without changing position |
| GET / POST | `/books/{id}/bookmarks` | Paginated list/create |
| PATCH / DELETE | `/books/{id}/bookmarks/{bid}` | Rename/delete |
| GET / POST | `/books/{id}/annotations` | Paginated list/create, optional `chapter` filter |
| PATCH / DELETE | `/books/{id}/annotations/{aid}` | Edit/delete |

Lists return `{items, page, page_size, total, pages}`, with 10 items per page. Pages start at 1 and clamp to the last page. Book `sort` accepts `uploaded` (default), `last_read`, `title`, `author`; `status` accepts `all` (default), `unread`, `reading`, `finished`. API language defaults to `zh` independently of web settings. Use original zero-based EPUB spine indices from the TOC. Positions are normalized UTF-16 offsets (0–1) in canonical chapter text, not byte offsets. EPUB notes are returned separately and do not contribute to text positions.

```sh
curl https://YOUR-HOST.ts.net/api/v1/books
curl -X PUT https://YOUR-HOST.ts.net/api/v1/books/BOOK-ID/progress \
  -H 'Content-Type: application/json' -d '{"chapter":0,"position":0.5}'
curl -X PATCH https://YOUR-HOST.ts.net/api/v1/books/BOOK-ID/status \
  -H 'Content-Type: application/json' -d '{"finished":true}'
```

Creation returns 201, and deletion returns an empty 204. Errors use `{"error":"..."}`: 400 for invalid parameters, 400/422 for malformed JSON/fields, 415 for unsupported media types, 403 for cross-origin writes, 404 for missing objects, 405 for unsupported methods, 413 for bodies exceeding 256 KiB, and 500 for internal errors. Uploading/deleting books, fonts, and global settings are managed through the web UI. API bookmark/annotation deletion executes directly; callers provide their own confirmation UI.

### MCP

Configure a remote MCP server with **Streamable HTTP** at `https://YOUR-HOST.ts.net/mcp`. No token is required. The client must be able to reach that Tailscale host. This version provides tools only, without stdio, Prompts, or Resources.

The 16 tools are `list_books`, `get_book`, `get_recent`, `get_toc`, `get_chapter`, `get_progress`, `save_progress`, `set_status`, `list_bookmarks`, `create_bookmark`, `rename_bookmark`, `delete_bookmark`, `list_annotations`, `create_annotation`, `edit_annotation`, and `delete_annotation`. Discover their input schemas through MCP; capabilities match the versioned REST API.

Example arguments: `get_chapter`: `{"book_id":"BOOK-ID","chapter":0,"lang":"en"}`; `save_progress`: `{"book_id":"BOOK-ID","input":{"chapter":0,"position":0.5}}`; `create_bookmark`: `{"book_id":"BOOK-ID","input":{"chapter":0,"position":0.5,"name":"My bookmark"}}`. Object tools use `bookmark_id` / `annotation_id`. Pagination and language arguments are at the top level, and write payloads use `input`.

Read tools carry read-only annotations. Delete tools carry destructive annotations and instruct clients to confirm with the user. Business failures return MCP tool error results. Web, REST, and MCP share validation, persistence, migrations, and cache invalidation. Only individual MCP business operations acquire the data lock; initialization, discovery, and persistent connections do not hold it.

Web, REST, and MCP remain unauthenticated and use your trusted private network or authenticating proxy. No cross-origin CORS access is enabled. Browser writes must be same-origin; programmatic clients without `Origin` can call directly.

Run browser regressions against Windows Edge with:

```powershell
$env:FNINE_BROWSER = 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'
npm run test:browser
```

Browser tests use a temporary library and cover bilingual confirmation/cancellation for all four deletion types, PWA manifest/icons/install events, static-only caching, offline behavior, and local Swagger UI. Verify the native Edge installation window and actual Tailscale URL using the steps above.

### Legacy routes

| Method | Path                                  | Description                |
| ------ | ------------------------------------- | -------------------------- |
| `GET`  | `/`                                   | Library home page          |
| `GET`  | `/upload`                             | Upload form                |
| `POST` | `/upload`                             | Upload an EPUB file        |
| `GET`  | `/book/{id}`                          | Book detail page           |
| `GET`  | `/book/{id}/download`                 | Download the original EPUB |
| `POST` | `/book/{id}/delete`                   | Delete a book              |
| `GET`  | `/book/{id}/read`                     | Redirect to last chapter   |
| `GET`  | `/book/{id}/read/{chapter}`           | Read a specific chapter    |
| `GET`  | `/covers/{id}`                        | Serve cover image          |
| `GET`  | `/settings`                           | Settings page              |
| `POST` | `/settings`                           | Save settings              |
| `POST` | `/settings/fonts`                     | Upload a font file         |
| `POST` | `/settings/fonts/delete`              | Delete a font file         |
| `POST` | `/api/progress`                       | Manually save reading progress |
| `POST` | `/api/book/{id}/status`               | Set manual finished status |
| `GET`  | `/api/book/{id}/bookmarks?page=1`      | Bookmarks, 10 per page      |
| `POST` | `/api/book/{id}/bookmarks`             | Add a bookmark             |
| `PATCH` | `/api/book/{id}/bookmarks/{bid}`      | Rename a bookmark          |
| `DELETE` | `/api/book/{id}/bookmarks/{bid}`     | Delete a bookmark          |
| `GET`  | `/api/recent`                          | Last-read book (JSON)       |
| `GET`  | `/api/book/{id}/annotations`          | List annotations; optional `chapter` filter |
| `POST` | `/api/book/{id}/annotations`          | Create annotation          |
| `POST` | `/api/book/{id}/annotations/{aid}`    | Delete annotation          |
| `PATCH` | `/api/book/{id}/annotations/{aid}`   | Edit note and highlight color |

`POST /api/progress` accepts `{ "book_id": "UUID", "chapter": 0, "position": 0.5 }`; chapter indices are the original zero-based EPUB spine indices and positions are normalized UTF-16 text offsets. `POST /api/book/{id}/status` accepts `{ "finished": true }` or `false` and does not move the reading position.

Bookmark creation accepts `{ "chapter": 0, "position": 0.5, "name": "Optional name" }`; renaming accepts `{ "name": "New name" }`. Empty names use the localized chapter title and chapter percentage. Names allow up to 200 characters. Bookmark queries return `{ "items": [], "page": 1, "page_size": 10, "total": 0, "pages": 1 }`. Book details use `annotation_page` and `bookmark_page`; pages start at 1 and requests beyond the last page fall back to the last valid page.

## License

MIT
