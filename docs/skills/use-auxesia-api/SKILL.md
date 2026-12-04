---
name: use-auxesia-api
description: Use when querying an Auxesia documentation site over HTTP or MCP to search pages, read Markdown, or retrieve published skills and their supporting files.
---

# Use the Auxesia documentation API

Start at the requested documentation site. Its homepage and `/llms.txt` identify the documentation tools. For HTTP clients, read `/_auxesia/openapi.json` for the site's operation names, parameters, and response schemas. An external product API listed on the homepage has its own contract.

If the user requests MCP, use the connected Auxesia MCP server. A new client connects to `/mcp` with Streamable HTTP. Use `tools/list` after initialization. The HTTP and MCP interfaces share these six tool names.

| Tool | Arguments | Use it to |
| --- | --- | --- |
| `read_guidance` | None | Read the site title and agent instructions. |
| `search_docs` | `query`, optional `limit` and `offset` | Find pages and their canonical URLs. |
| `read_doc` | `path` | Read a page's title, URL, and Markdown. |
| `list_skills` | None | Find skill slugs, pages, and archive URLs. |
| `get_skill` | `name` | Read the instructions and list supporting files. Pass the slug from `list_skills`. |
| `read_skill_file` | `name`, `path` | Read a text file. Use its path from `get_skill`. |

## Search and read over HTTP

Set `site` to the documentation origin without a trailing slash. This example uses a local server and requires `curl` and `jq`.

```sh
site=http://127.0.0.1:8080
api="$site/_auxesia/api"
curl -fsS "$api/read_guidance"
matches=$(curl -fsSG "$api/search_docs" --data-urlencode 'query=installation' --data 'limit=3')
printf '%s\n' "$matches" | jq '.results[] | {title, url, excerpt}'
```

Select a matching URL. If the result list is empty, try a different query. Pass the returned URL as a query parameter, including its leading slash.

```sh
page=$(printf '%s\n' "$matches" | jq -er '.results[0].url')
curl -fsSG "$api/read_doc" --data-urlencode "path=$page" | jq -r '.markdown'
```

For more results, increase `offset` by the number returned. Stop at `total`. Each request accepts a `limit` from 1 to 50.

## Retrieve a skill

Call `list_skills` and select a slug. Call `get_skill` with that slug as `name`. Read only the supporting files needed for the task. For a complete download, follow the skill's `archive` URL.

If an HTTP call fails, read the JSON fields `error` and `suggestion`. With curl, use `--fail-with-body` to retain that response. If `read_doc` reports an ambiguous path, fetch the returned page URL directly with `Accept: text/markdown`.
