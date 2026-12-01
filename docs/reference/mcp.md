---
navbar: MCP
title: MCP reference
description: Connect an MCP client to search documentation, read pages, and use published skills.
---

# MCP reference

Auxesia serves a Model Context Protocol (MCP) endpoint at `/mcp`.
An MCP client, such as Claude Code, can use this endpoint to search documentation, read pages, and find skills.
The endpoint is always on and read-only.
Auxesia never runs a skill or a script from a skill bundle.

## Connect a client

1. Start Auxesia. See [Getting started](/getting-started.md).
2. Add the endpoint to your MCP client. For Claude Code, use this command:

   ```sh
   claude mcp add --transport http auxesia http://127.0.0.1:8080/mcp
   ```

3. Tell the agent to list the Auxesia skills.

The endpoint uses the Streamable HTTP transport.
It accepts the protocol versions `2024-11-05`, `2025-03-26`, `2025-06-18`, and `2025-11-25`.

## Tools

The server advertises tools only. It has no prompts and no resources.
All tools have the `readOnlyHint` annotation.

| Tool              | Arguments                              | Result                                                                                  |
| ----------------- | -------------------------------------- | --------------------------------------------------------------------------------------- |
| `read_guidance`   | None                                   | JSON with the site `title`, the `llms.header` value as `header`, and the agent `guidance`.  |
| `list_skills`     | None                                   | A JSON array with the slug, name, description, page URL, and archive URL of each skill. |
| `get_skill`       | `name`                                 | The original `SKILL.md` text, then a JSON summary with the list of supporting files.    |
| `read_skill_file` | `name`, `path`                         | The text of one file from the skill bundle.                                             |
| `search_docs`     | `query`, optional `limit` and `offset` | JSON with `results` and `total`. Results contain `title`, `url`, and `excerpt`.         |
| `read_doc`        | `path`                                 | JSON with `title`, canonical `url`, and original `markdown`, including frontmatter.     |

The `name` argument is the skill slug, such as `install-auxesia`.
The `path` argument is relative to the skill folder, such as `references/checks.md`.
The `get_skill` result gives the exact `path` values.

`list_skills` does not show skills with `index: false`, the same as `/llms.txt`.
`get_skill` and `read_skill_file` accept these hidden skills by slug, the same as their direct URLs.

## Search and read documentation

Call `search_docs` with words or double-quoted phrases. Then pass a result URL to `read_doc`.
Search includes all published pages, including pages hidden from navigation with `index: false`.
It excludes ignored files, static files, and skill supporting files.
Use `read_skill_file` for supporting files.

All words and phrases must match. Searches ignore letter case and do not use stemming.
Title and heading matches receive more weight than body matches.
The website and MCP use the same index and ranking.

Queries can contain up to 512 Unicode characters.
The default `limit` is 10, with a permitted range from 1 to 50.
The default `offset` is 0. It must be a nonnegative integer.
An empty query returns no results.
Unclosed quotes and invalid pagination produce a tool error.

The `read_doc` path is a site-relative URL, such as `/getting-started.md`.
Known page aliases resolve to the canonical page URL.
URL-encode special characters in paths, as search results do.
External URLs, query strings, fragments, and non-page resources produce a tool error.
The tool returns generated Markdown for directory listings.

## HTTP API

Each tool is also available over HTTP at `/_auxesia/api/TOOL`, with the arguments in the query string.
See [Tool API](/reference/http.md#tool-api).

## Errors

A tool result with `isError: true` tells the agent how to correct the call.
These conditions cause this result:

- The skill slug does not exist.
- The file path is not in the skill bundle.
- A required argument is missing or is not a string.
- The file is not UTF-8 text. The message gives the URL of the `.skill` archive.

An unknown tool name causes the JSON-RPC error `-32602`.

## Live content

Each tool call refreshes the documentation snapshot, the same as an HTTP request.
An edit to a skill shows in the next tool call without a restart.
If an edit is not valid, the tools use the last valid snapshot.

## Security

The endpoint rejects a request with status `403` if its `Origin` header is not a loopback origin.
This check stops DNS-rebinding attacks from web pages.
Clients that do not send `Origin`, such as command-line agents, are accepted.
The [tool API](/reference/http.md#tool-api) uses the same check.

The source tree cannot define the `/mcp` and `/mcp/sse` routes because the MCP endpoint uses them.
For example, a top-level file named `mcp.md` or a top-level `mcp/` folder causes a build error.
