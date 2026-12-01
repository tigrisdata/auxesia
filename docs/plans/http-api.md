# HTTP API for MCP tools

## Intent

Agents that cannot connect an MCP client must be able to use every MCP tool over plain HTTP. `/llms.txt` must tell them how.

## Goals

- One `GET`/`HEAD` route per MCP tool at `/_auxesia/api/<tool_name>`. Arguments are query parameters.
- A new `read_guidance` tool, on both MCP and HTTP. It returns the site title, `llms.header`, and the built-in agent guidance.
- MCP and HTTP share one implementation, so their behavior stays the same.
- `/llms.txt` gets an `## API` section that lists each endpoint, its parameters, and an example.

## Non-goals

- No `POST` or JSON request bodies. The tools only read data.
- No change to `/_auxesia/search.json`. It stays for the browser search dialog.

## Approaches

1. **Shared tool module, one route per tool (chosen).** Same naming as MCP, so the `/llms.txt` instructions are simple.
2. One route with a `tool` parameter. This is less discoverable and gives worse 404s.
3. JSON-RPC over HTTP. This duplicates MCP and gives no benefit.

## Design

- `src/tools.rs` holds the tool logic in a `call(state, name, args) -> Result<Output, Error>` function. `Error` has a message, an optional suggestion, and a kind (`Invalid`, `NotFound`, `UnknownTool`, or `Internal`).
- MCP keeps its current output shapes. `get_skill` stays two text blocks and `read_skill_file` stays plain text.
- HTTP responses are always JSON:
  - `get_skill` returns the summary, `files`, and `instructions` (the `SKILL.md` text).
  - `read_skill_file` returns `{name, path, text}`.
- Every response under `/_auxesia/api`, errors included, is JSON. Errors are `{"error", "suggestion"?}`, with status 400, 403, 404, 405, or 500.
- The API uses the same loopback `Origin` check as MCP, to stop DNS-rebinding attacks.
- `read_doc` over HTTP first decodes `path` as an encoded query value. It also tries the value as a pasted `search_docs` URL. If the two readings name different pages, the request fails with 400.
- Query parameters are strings. `limit` and `offset` are parsed as nonnegative integers. An empty value selects the default.
- `GUIDANCE` and the MCP instructions mention the API and `read_guidance`.
