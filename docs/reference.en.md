# FNine reference

[Home](../README.md) · [简体中文](reference.zh.md)

This guide describes the current implementation. Private content encryption remains a [proposal](identity.en.md).

## Web library

`GET /` accepts `q`, `sort`, `status`, `page`, `lang` and `theme`. Search matches a case-insensitive substring of a title or author. Status counts reflect the search results. Web pages show 30 books each, starting at page 1. Changing the search, status or sort returns to the first page. REST and MCP lists still use 10 items per page.

The first page of All and Reading shows the most recently saved unfinished book when the search field is empty. The percentage indicates the position within the chapter. Select a cover or title for details, then use More to download or delete the book. In the reader, More lets you jump to the saved position, enter fullscreen or open reading settings.

## Reading and Storage Guarantees

Version 0.8.0 keeps existing resume positions and removes automatic progress saving and the farthest-position shortcut. Previously inferred finished states must be confirmed manually. Bookmarks and annotations do not overwrite saved progress. Bookmarks and annotations each have independent page controls with 10 items per page. An untitled first spine item is named “Cover” if it contains readable text, otherwise it is skipped without changing stored chapter indices. Markdown note export has been removed.

FNine is a **text-first** reader: paragraphs, entities, Unicode, navigation labels, and note text are supported. Publisher CSS, illustrations, equations, and rich note formatting are not reproduced. Broken note targets show an explicit unavailable message; FNine never retrieves external note URLs or renders uploaded HTML directly.

Only **one process** may use a data directory. Requests coordinate TOML mutations with cache access; saves use unique, synced temporary files and atomic replacement. Import/deletion journals are recovered at startup. This is not a distributed database or a promise of multi-file transactional snapshots.

On Unix, saves also sync the parent directory after replacement. Windows keeps file syncing and atomic replacement but skips this Unix directory operation, which otherwise causes saving to return an access-denied error.

Older books migrate on first reading. Original metadata/progress/annotations are backed up under `data/backups/`; uniquely located annotations are reattached, ambiguous annotations remain available with a review warning. A progress location that cannot be mapped safely resumes at the beginning of that chapter. Existing font filenames are migrated into an inventory with generated IDs.

Limits: 50 MiB EPUB multipart requests, 10 MiB font files (plus bounded multipart overhead), 256 KiB JSON/forms, 16 KiB per annotation quote/note, 16 MiB per expanded EPUB resource, 256 MiB total expansion, and 10,000 archive entries. Chapter caching is bounded to 64 MiB, navigation caching to 4 MiB, and parsing to two blocking jobs. Notes are text-only and bounded to 64 KiB each / 4 MiB per chapter.

## Private Deployment and Backups

Complete owner PIN setup locally before sharing access. Keep the default loopback publication or use a trusted private network/authenticated reverse proxy. Deliberate LAN access requires `FNINE_HOST=0.0.0.0` for source runs and an intentional host port binding for Docker.

The container runs as **root by default** for compatibility with existing data mounts; upgrading does not require changing ownership to UID `10001`. For optional non-root operation, add `--user fnine:fnine` to `docker run` before the image name. This account uses UID/GID `10001`; stop FNine and ensure the entire mounted data directory is writable by that identity before switching. Non-root operation limits container privileges but is not the default.

Mutation requests with a browser Origin must match the host and scheme; cross-site Fetch Metadata requests are rejected. Non-browser clients without Origin remain supported. A trusted HTTPS reverse proxy must preserve Host and set `X-Forwarded-Proto: https`. Keep the service on a trusted network.

To back up: stop FNine, copy the **entire** data directory (including EPUBs, fonts, TOML, journals, and migration backups), then restart. To restore: stop FNine, restore that complete copy, correct ownership, and restart one instance. Do not edit TOML behind a running instance or copy a live directory as if it were a consistent snapshot. The data directory must be trusted local storage, not writable by untrusted users.

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
npm ci
npm run icons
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

## Versioned REST and OpenAPI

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

After login, keep the cookie file containing `fnine_session` readable only by your user. The examples use `cookies.txt`. The API returns 401 if the session is missing or invalid.

```sh
curl -b cookies.txt https://YOUR-HOST.ts.net/api/v1/books
curl -b cookies.txt -X PUT https://YOUR-HOST.ts.net/api/v1/books/BOOK-ID/progress \
  -H 'Content-Type: application/json' -d '{"chapter":0,"position":0.5}'
curl -b cookies.txt -X PATCH https://YOUR-HOST.ts.net/api/v1/books/BOOK-ID/status \
  -H 'Content-Type: application/json' -d '{"finished":true}'
```

Creation returns 201, and deletion returns an empty 204. Errors use `{"error":"..."}`: 400 for invalid parameters, 400/422 for malformed JSON/fields, 415 for unsupported media types, 403 for cross-origin writes, 404 for missing objects, 405 for unsupported methods, 413 for bodies exceeding 256 KiB, and 500 for internal errors. Uploading/deleting books, fonts, and global settings are managed through the web UI. API bookmark/annotation deletion executes directly; callers provide their own confirmation UI.

### MCP

Configure a remote MCP server with **Streamable HTTP** at `https://YOUR-HOST.ts.net/mcp`. Send the original owner’s `fnine_session` cookie with each request. The client must be able to reach that Tailscale host. This version provides tools only, without stdio, Prompts, or Resources.

The 16 tools are `list_books`, `get_book`, `get_recent`, `get_toc`, `get_chapter`, `get_progress`, `save_progress`, `set_status`, `list_bookmarks`, `create_bookmark`, `rename_bookmark`, `delete_bookmark`, `list_annotations`, `create_annotation`, `edit_annotation`, and `delete_annotation`. Discover their input schemas through MCP; capabilities match the versioned REST API.

Example arguments: `get_chapter`: `{"book_id":"BOOK-ID","chapter":0,"lang":"en"}`; `save_progress`: `{"book_id":"BOOK-ID","input":{"chapter":0,"position":0.5}}`; `create_bookmark`: `{"book_id":"BOOK-ID","input":{"chapter":0,"position":0.5,"name":"My bookmark"}}`. Object tools use `bookmark_id` / `annotation_id`. Pagination and language arguments are at the top level, and write payloads use `input`.

Read tools carry read-only annotations. Delete tools carry destructive annotations and instruct clients to confirm with the user. Business failures return MCP tool error results. Web, REST, and MCP share validation, persistence, migrations, and cache invalidation. Only individual MCP business operations acquire the data lock; initialization, discovery, and persistent connections do not hold it.

Web, REST and MCP requests use login sessions. Browser writes must be same-origin. Clients without an `Origin` header also need a valid session.

Run browser regressions against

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

## Windows Edge

Windows Edge with:

```powershell
$env:FNINE_BROWSER = 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'
npm run test:browser
```

Browser tests use a temporary library and cover bilingual confirmation/cancellation for all four deletion types, PWA manifest/icons/install events, static-only caching, offline behavior, and local Swagger UI. Verify the native Edge installation window and actual Tailscale URL using the steps above.
