---
navbar: HTTP
title: HTTP reference
description: Understand page representations, directory routes, redirects, static files, and discovery responses.
---

# HTTP reference

Auxesia serves documentation at its source paths, including the `.md` suffix.
For example, `guides/install.md` becomes `/guides/install.md`.
A `.md` URL returns HTML by default.

## HTML and Markdown

The `Accept` header selects the page representation.
An absent or empty header selects HTML.

```sh
curl http://127.0.0.1:8080/guides/install.md
curl -H 'Accept: text/markdown' http://127.0.0.1:8080/guides/install.md
```

HTML responses use `text/html; charset=utf-8`.
Markdown responses use `text/markdown; charset=utf-8`.
For source pages, Markdown responses contain the exact original bytes, including frontmatter and line endings.
Generated directory listings return generated Markdown.
Page responses include `Vary: Accept`, including a `406` response.

For each representation, the most specific matching media range determines its quality:

1. An exact `text/html` or `text/markdown` range.
2. The `text/*` range.
3. The `*/*` range.

The highest quality wins among ranges with equal specificity.
Auxesia then compares the qualities of the two representations.
If the Markdown quality is greater than the HTML quality, Markdown wins.
A tie selects HTML.
If both qualities are zero, Auxesia returns `406 Not Acceptable`.

| `Accept` | Result |
| --- | --- |
| `*/*` | HTML |
| `text/markdown` | Original Markdown |
| `text/html;q=0.5, text/markdown;q=0.9` | Original Markdown |
| `text/html;q=0, text/*;q=1` | Markdown, because the exact HTML range excludes HTML |
| `application/json` | `406 Not Acceptable` |

Quality defaults to `1`.
Invalid qualities and qualities outside `0` through `1` count as zero.
Qualities use thousandth precision.
Media types and parameter names are case-insensitive.
Auxesia accepts an optional `charset=utf-8` parameter, including a quoted value.
Other parameters prevent that media range from matching.

## Methods and status codes

Documentation routes accept `GET` and `HEAD`.
A `HEAD` response has the same status and representation headers as `GET`, with an empty body.
Its `Content-Length` describes the corresponding `GET` body.
Other methods return `405 Method Not Allowed` with `Allow: GET, HEAD`.

Unknown documentation routes return `404 Not Found`. When Markdown wins content negotiation, the error body links to `/` and `/llms.txt`. These responses include `Vary: Accept`.
Invalid percent escapes, invalid UTF-8 paths, and unsafe path components return `400 Bad Request`.
Unsafe components include `.` and `..`, or decoded slashes, backslashes, and null characters.

The MCP routes use different method rules:

| Route | Methods | Other methods |
| --- | --- | --- |
| `/mcp` | `POST`, `GET`, `HEAD`, `DELETE` | `405` with `Allow: POST,GET,HEAD,DELETE` |
| `/mcp/sse` | `GET`, `HEAD` | `405` with `Allow: GET,HEAD` |

On these routes, a request without an `mcp-session-id` header returns `400 Bad Request`.
The only exception is a `POST` with an `initialize` message.
See [MCP](/reference/mcp.md#http-methods-and-status-codes) for all MCP status codes.

## Directory routes and redirects

For a directory route, Auxesia selects the first available page in this order:

1. `index.md`.
2. `README.md`.
3. A generated directory listing.

These filenames are case-sensitive.
The root directory route is `/`.
Other directory routes end with `/`, such as `/guides/`.
The corresponding path without `/` returns `307 Temporary Redirect`.
Redirects preserve the query string.

Skill pages use `/skills/SLUG` as their canonical URL. The `/skills/SLUG.md` URL redirects there for both standalone skills and bundles.
Bundle aliases also return `307 Temporary Redirect` to `/skills/SLUG`:

- `/skills/SLUG/`
- `/skills/SLUG/SKILL.md`

The `/skills/` listing exists for sites without skills.
See [Skills](/reference/skills.md) for archive routes and bundle layout.

## Static files and discovery

Eligible files that are not page sources retain their relative paths.
Auxesia serves their captured bytes with a MIME type based on the filename.
Unknown extensions use `application/octet-stream`.
Files inside the root `static/` folder are also static files, including Markdown and HTML.
For example, `static/logo.svg` is available at `/static/logo.svg`.
The folder and its subfolders have no directory routes or discovery entries.

Supporting Markdown files inside skill bundles are static files.
They do not use page negotiation.
The `.skill` downloads use `application/zip` and an attachment filename.

When `favicon` is configured, generated icons use `/_auxesia/gen/` URLs.
See [Favicon configuration](/reference/configuration.md#favicon) for the generated filenames and sizes.

Auxesia generates `/llms.txt` as `text/plain; charset=utf-8`.
It includes the site title, `llms.header`, agent guidance, documentation links, skill links, and archive links.
It also has an `API` section that tells agents how to use the [tool API](#tool-api).
Pages with `index: false` do not appear in this file.
The source tree cannot define `llms.txt` or files beneath `_auxesia/` because these routes are reserved.
The `/mcp` and `/mcp/sse` routes are also reserved for the [MCP endpoint](/reference/mcp.md).

Root HTML contains hidden agent guidance about `/llms.txt`, Markdown requests, skills, downloads, and the MCP endpoint.
The guidance does not appear in the original Markdown response.

### Discovery documents

The homepage and `/llms.txt` link to the documentation tools. With `publicOrigin` set, Auxesia adds absolute canonical links to documentation HTML. The homepage exposes configured site and product metadata as JSON-LD.

| Route | Media type | Contents |
| --- | --- | --- |
| `/_auxesia/openapi.json` | `application/json` | OpenAPI 3.1 description of the six read-only HTTP tools. Available with the default configuration. |
| `/.well-known/ard.json` | `application/json` | Catalog of supported resources for agents. |
| `/mcp/server-card` and `/mcp/server-card.json` | `application/json` | Identity, version, and connection address of the documentation MCP server. |
| `/.well-known/agent-skills/index.json` | `application/json` | Index of published skills with retrieval links. |
| `/sitemap.xml` | `application/xml` | Absolute canonical URLs of listed pages, directory landing pages, and skills. |
| `/robots.txt` | `text/plain` | Crawler instructions with the sitemap URL. |

Set `publicOrigin` to generate the catalog, server card, skill index, sitemap, and crawler instructions. Auxesia serves an eligible source `robots.txt` or `sitemap.xml` at the root in preference to the generated response. When you supply `robots.txt`, include your own `Sitemap:` directive.

The skill index uses version 0.2.0 of the Agent Skills Discovery format. To include a listed skill, set the frontmatter `name` to its slug. Use 1 to 64 lowercase ASCII letters, digits, or hyphens. Put hyphens between letters or digits and use only one hyphen at a time. Supply a description of 1 to 1024 characters. A skill that does not meet these conditions can still be read through the existing skill routes and tools.

The index links to `/_auxesia/agent-skills/SLUG/SKILL.md` for a skill without supporting files. For a skill with supporting files, it links to `/_auxesia/agent-skills/SLUG.zip`. This ZIP has `SKILL.md` at the archive root. The existing `/skills/SLUG.skill` download keeps its enclosing skill folder.

The generated sitemap omits aliases, static files, downloads, and pages with `index: false`. Each absolute URL must contain fewer than 2,048 characters. A generated sitemap can contain up to 50,000 URLs and 52,428,800 bytes (50 MiB). If a generated sitemap exceeds a limit, Auxesia rejects the candidate snapshot. Supply your own `sitemap.xml` to override the generator. For a large site, publish a sitemap index at this path and put the individual sitemaps beside it. Use their absolute URLs in the index.

Both server-card paths serve the same JSON document. An MCP client can append `/server-card` to the documentation MCP endpoint to retrieve its card.

Auxesia generates the specific discovery URLs under `/.well-known/`. Source files in dot-prefixed directories remain excluded.

## Search

Search runs on the Auxesia server with an in-memory Tantivy index.
It needs no external search service or browser search engine.
The search form on each page works without JavaScript.
With JavaScript, the form opens a search dialog. Ctrl/Cmd+K also opens it.
Escape closes the dialog and restores focus.

| Route | Result |
| --- | --- |
| `/_auxesia/search` | An HTML results page with pagination. |
| `/_auxesia/search.json` | JSON with `results` and `total`. Each result contains `title`, `url`, and `excerpt`. |

Both routes accept `GET` and `HEAD` with these query parameters:

| Parameter | Meaning |
| --- | --- |
| `q` | Words or double-quoted phrases, up to 512 Unicode characters. |
| `limit` | Results per response, from 1 to 50. The default is 10. |
| `offset` | Number of results to skip. The default is 0. |

```sh
curl --get http://127.0.0.1:8080/_auxesia/search.json \
  --data-urlencode 'q="access policies"' --data 'limit=5'
```

All words and phrases must match. Searches ignore letter case and do not use stemming.
Other punctuation separates words. Boolean operators, field selectors, and typo correction are not supported.
Title matches have more weight than heading matches. Heading matches have more weight than body matches.
Results with equal scores sort by URL.
An empty query returns no results. Invalid pagination, long queries, and unclosed quotes return `400`.

Search includes all published pages, even pages with `index: false`.
It also includes generated directory listings and skill pages.
It excludes ignored files, static files, and skill supporting files.
Directory aliases share one result, which uses the directory URL.
Result excerpts contain plain text. The browser displays them as text.

## Tool API

Each [MCP tool](/reference/mcp.md#tools) is also an HTTP endpoint at `/_auxesia/api/TOOL`.
Agents without an MCP client can use these endpoints.
The endpoints accept `GET` and `HEAD`.
The tool arguments are query parameters.
The `limit` and `offset` parameters are integers. All other parameters are strings.

| Route | Parameters | Result |
| --- | --- | --- |
| `/_auxesia/api/read_guidance` | None | `title`, `header` (the `llms.header` value), and `guidance`. |
| `/_auxesia/api/list_skills` | None | An array with the slug, name, description, page URL, and archive URL of each listed skill. |
| `/_auxesia/api/get_skill` | `name` | The skill summary, the supporting `files`, and the `SKILL.md` text in `instructions`. |
| `/_auxesia/api/read_skill_file` | `name`, `path` | `name`, `path`, and the file `text`. |
| `/_auxesia/api/search_docs` | `query`, optional `limit` and `offset` | `results` and `total`, the same as `/_auxesia/search.json`. |
| `/_auxesia/api/read_doc` | `path` | `title`, canonical `url`, and original `markdown`. |

```sh
curl --get http://127.0.0.1:8080/_auxesia/api/read_skill_file \
  --data-urlencode 'name=install-auxesia' --data-urlencode 'path=references/checks.md'
```

All responses under `/_auxesia/api`, including errors, use `application/json; charset=utf-8`.
The endpoints use the same rules and the same live snapshot as the MCP tools.
If a call fails, the response contains `error` and an optional `suggestion`:

| Status | Cause |
| --- | --- |
| `400 Bad Request` | An argument is missing or not valid, a parameter occurs more than once, the path is not valid, or a skill file is not UTF-8 text. |
| `403 Forbidden` | The `Origin` header is not a loopback origin. |
| `404 Not Found` | The tool, skill, skill file, or page does not exist. |
| `405 Method Not Allowed` | The method is not `GET` or `HEAD`. The response has `Allow: GET, HEAD`. |
| `500 Internal Server Error` | The server failed. A changed request does not correct this. |

An empty `limit` or `offset` value selects the default.
A parameter that occurs more than once returns `400`, even if a value is empty.

A `read_doc` path is a URL, so the query string encodes it a second time.
The endpoint also accepts a `search_docs` URL without the second encoding.
In rare cases, the two readings of a path name two different pages.
Then the endpoint returns `400` and does not select a page.
To read the page, request its URL with `Accept: text/markdown`.

The tool API uses the same `Origin` check as the [MCP endpoint](/reference/mcp.md#security).
Requests without an `Origin` header are accepted.

## URLs and caching

Generated navigation, stylesheet, and download links are root-relative. The public discovery documents use the configured `publicOrigin`.
Auxesia does not rewrite URLs in the Markdown body.
Relative body URLs resolve against the page URL in the browser.
A bundle page adds a base URL of `/skills/SLUG/` for its supporting files.

Every documentation response includes `Cache-Control: no-store`.
This includes static files, redirects, and errors.
MCP responses do not include this header.
The MCP event stream uses `Cache-Control: no-cache`.
See [Operations](/reference/operations.md) for refresh and snapshot behavior.
