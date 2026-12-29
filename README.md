<p align="center"><img src="static/icons/fnine.svg" width="112" height="112" alt="FNine 四九 icon"></p>

# FNine

**A simple, self-hosted family bookshelf.**

[English](README.md) · [简体中文](README_zh.md)

Current version: **0.14.0**.

Put your EPUBs on a shelf, open a book, and leave a bookmark where you want to return. FNine runs in your browser, installs as an Edge app, and stores its records in local TOML files without a database server.

## The name

FNine comes from **four nine — 四九**, the book attendant in *The Butterfly Lovers* (梁山伯与祝英台). His loyalty and plain-spoken sincerity shape the project: a dependable place for the family's books, with simple, direct actions. The ink-green and warm-white mark combines four book spines with a loop and returning tail that suggest 9, an abstract echo of 四九.

## Philosophy

A digital bookshelf should follow the familiar logic of a physical one: put books away, find them, read, and mark a place. FNine favors explicit actions and a small set of useful features. Reading progress is saved when you choose to save it.

**Set the owner name and a 4–32 digit PIN locally before sharing access.** Setup also appears after an upgrade if the owner has no PIN. Sign in and open Settings to add adult and child accounts. Each user has separate reading progress and preferences.

## Features

- Choose or drop an EPUB 2/3 file to import its metadata and cover. Books without cover images use a jacket based on the title and author.
- Search the library by title or author, filter by reading status, and sort results with 30 books per page.
- A text-first chapter reader with a table of contents and footnote/endnote popups.
- Manual progress saving, named bookmarks, editable highlights and notes, and independent finished status.
- Chinese and English interfaces with a live preview of light, dark and sepia themes, custom TTF/WOFF2 fonts and font size.
- Confirmation before deleting books, bookmarks, annotations, or fonts.
- Edge PWA installation, versioned REST/OpenAPI, and remote MCP tools.
- Local file storage and Docker images for Linux amd64 and arm64.

Reading requires a connection. Publisher CSS, illustrations, equations, and complex layouts are not reproduced. Scrolling, changing chapters, and leaving the reader do not save progress automatically.

## Quick start

### Docker

```sh
docker run -d \
  --name fnine \
  -p 127.0.0.1:3000:3000 \
  -v fnine-data:/app/data \
  ghcr.io/deadpoetspoon/fnine:latest
```

Open <http://127.0.0.1:3000>. This binds the host port to loopback. For a local image built from your checkout, run `docker build -t fnine .` and replace the image name above with `fnine`.

The image checks `GET /health` on the container's `FNINE_PORT` every 30 seconds after startup. A live HTTP server returns `200 OK` with the plain text `ok`. This probe skips library and storage checks. Run `docker inspect --format '{{.State.Health.Status}}' fnine` to see the result.

### Source

Requires Rust **1.96+**, edition 2024.

```sh
git clone https://github.com/DeadPoetSpoon/fnine.git
cd fnine
cargo run --locked --release
```

Run from the repository root so `static/` is available. Node.js is only needed for development tools and browser tests.

## Configuration

| Variable | Default | Purpose |
| --- | --- | --- |
| `FNINE_HOST` | `127.0.0.1` | Bind IP; the container uses `0.0.0.0` internally |
| `FNINE_PORT` | `3000` | HTTP port |
| `FNINE_DATA_DIR` | `./data` | Persistent data directory; `/app/data` in Docker |

Use one process per data directory. Source-based LAN access requires an explicit bind address; Docker also requires an intentional host port binding. See the [reference](docs/reference.en.md) for non-root operation, limits, and migration details.

## Forgotten PIN

For a member account, ask the owner to open **Settings → Users → Edit**, enter a new PIN under **Reset PIN**, and save.

**If you forgot the owner PIN**, stop FNine and run `fnine reset-pin` in a terminal on the server with the same system user and `FNINE_DATA_DIR` as the service. Enter the new 4–32 digit PIN twice. Input is hidden. Keep the PIN out of command-line arguments.

For a source installation, run this from the repository root, then start the server as usual.

```sh
cargo run --locked --release -- reset-pin
```

For the Docker setup above, first check that the deployed image includes the command. This temporary container reuses the original image and data volume.

```sh
docker stop fnine
docker run --rm -it --network none --volumes-from fnine $(docker inspect --format '{{.Image}}' fnine) fnine reset-pin
docker start fnine
```

Only the owner PIN changes. Books, accounts, reading records and preferences are preserved. Everyone must sign in again after restart. If the data directory is locked, stop the instance using it first.

## Edge PWA and HTTPS

Open FNine in Edge using trusted HTTPS and select **Install app** when available, or use Edge's Apps menu. It launches in a standalone window. Localhost/loopback HTTP works for local development; ordinary LAN HTTP does not provide full PWA support.

The PWA caches static assets and an offline notice only. It does not cache books or API data, queue writes, or provide offline reading.

Keep an existing working Tailscale certificate/proxy setup. For a new Tailscale Serve setup, run on the FNine host:

```sh
tailscale serve --bg http://127.0.0.1:3000
tailscale serve status
```

Use the HTTPS URL shown in the output. FNine itself continues to serve HTTP. Other HTTPS proxies must preserve `Host` and set `X-Forwarded-Proto: https`. After deployment, save progress and create/edit/delete a test bookmark over HTTPS, reload, and verify persistence.

## OpenAPI and MCP

| Entry point | Purpose |
| --- | --- |
| `/api/v1` | JSON API for library queries and reading records |
| `/openapi.json` | Generated OpenAPI specification |
| `/docs/` | Interactive Swagger UI with bundled assets |
| `/mcp` | Remote MCP using Streamable HTTP; 16 tools |

REST requests require a valid `fnine_session` cookie. This example uses a cookie file saved at login.

```sh
curl -b cookies.txt http://127.0.0.1:3000/api/v1/books
```

Configure your MCP client to use `https://YOUR-HOST.ts.net/mcp` and send the original owner’s session cookie. See the [API and MCP reference](docs/reference.en.md#versioned-rest-and-openapi) for routes, parameters, tool names, and examples.

## Access and backups

**Use a trusted network or an authenticating proxy.** Child accounts can sign in without a PIN if none is set. HTTPS protects data in transit. Protect stored EPUBs, records and backups separately.

To back up, stop FNine, copy the **entire** data directory, then restart. To restore, stop it, restore the complete copy with suitable ownership, and start one instance. Do not edit TOML under a running instance or treat a live directory copy as a consistent snapshot.

## Development and verification

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
npm ci
npm run icons
npx playwright install chromium
npm run test:browser
```

Browser regressions use a temporary library. Set `FNINE_BROWSER` to use an installed browser and `FNINE_TEST_FONT` if a test font is unavailable. See [verification details](docs/reference.en.md#verification) for Windows Edge and local EPUB checks.

The path-based SVG sources are under `static/icons/`. `npm run icons` reproducibly renders regular and maskable PNGs with `@resvg/resvg-js`; it needs no installed fonts. See the [brand guide](docs/brand.md).

## Contributing

Use [GitHub issues](https://github.com/DeadPoetSpoon/fnine/issues) for bugs and focused proposals. Include reproduction steps, browser/server versions, and relevant logs; remove private book content and credentials. For code changes, describe the user-facing behavior and run the relevant checks above.

## License

[MIT](LICENSE.txt).
