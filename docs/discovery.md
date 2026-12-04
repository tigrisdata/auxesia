---
title: Publish a discoverable docs site
navbar: Publish for discovery
description: Set the public address of your site and find its documentation tools from a fresh client.
---

# Publish a discoverable docs site

Add the public origin to `.auxesia.yaml` in your documentation root. Use the address that readers use, including the port if necessary.

```yaml
publicOrigin: https://docs.example.com
```

Auxesia uses this value for canonical page URLs, the sitemap, and agent discovery documents. Each published snapshot describes its own pages, skills, and tools. You can also use the HTTP tools, OpenAPI description, MCP endpoint, and `/llms.txt` on a local site with the default configuration.

## Identify the product

A documentation site can describe a product that runs on another host. Set the product name and add links to the resources that the product owner publishes.

```yaml
publicOrigin: https://docs.example.com
description: Installation and API documentation for Example Storage.
publisher:
  name: Example Engineering
  url: https://example.com
product:
  name: Example Storage
  keywords: [object storage, storage API]
  resources:
    - kind: repository
      name: Source code
      url: https://github.com/example/storage
    - kind: openapi
      name: Storage API specification
      url: https://api.example.com/openapi.json
    - kind: mcp
      name: Storage management tools
      url: https://api.example.com/mcp
```

Readers can follow the product links on the homepage. Agents can find them in `/llms.txt`. Auxesia publishes its own documentation tools automatically. For example, the site's `search_docs` tool searches the documentation. The storage management server in this example belongs to the product.

For an SDK, CLI, or directory listing, publish the package or register the listing first. Then add its URL to `product.resources`. Search engines decide when to index a public site and where to rank it.

## Find and call a documentation tool

Use these commands with `curl` and `jq`. Set `site` to the root URL without a trailing slash. Read the homepage links and the agent guide to find the OpenAPI description.

```sh
site=https://docs.example.com
curl -fsS "$site/" | grep -oE 'href="[^"]+"' | grep -E 'llms|openapi|ard'
curl -fsS "$site/llms.txt"
```

Get the OpenAPI description from the link. Select the operation by its ID and use the advertised path to run a search.

```sh
spec=$(curl -fsS "$site/_auxesia/openapi.json")
search_path=$(printf '%s' "$spec" | jq -er '.paths | to_entries[] | select(.value.get.operationId == "search_docs") | .key')
curl -fsSG "$site$search_path" --data-urlencode 'query=installation' --data 'limit=3'
```

The result contains a total count and a list of matches. Each match has a title, a URL, and an excerpt. To read a matching page, send a GET request to its URL with `Accept: text/markdown`.

For an MCP client, get the catalog from `/.well-known/ard.json` and follow the documentation server entry. Use the address in the server card to initialize the client. See [MCP clients](/mcp.md) for setup instructions.

## Verify a deployment

Request `/robots.txt` and follow the sitemap URL. Check that a listed page opens at the public origin. If you publish skills, open `/.well-known/agent-skills/index.json` and follow a skill's retrieval link. To check Markdown error handling, request a missing page with `curl -i -H 'Accept: text/markdown'` and check for status `404` and a link to the homepage.

After you deploy a change, run a fresh audit against the public hostname:

```sh
npx ax audit docs.example.com --force
```

Compare the direct HTTP results with the individual audit checks. See the [HTTP reference](/reference/http.md) for media types and route ownership.
