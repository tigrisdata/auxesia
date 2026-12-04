---
name: configure-auxesia
description: Use when editing an Auxesia site's .auxesia.yaml to configure branding, published content, product links, or public discovery.
---

# Configure an Auxesia site

Find the documentation root in the Auxesia command or container mount. Read its existing `.auxesia.yaml` before editing it. If the file is absent, create it in that root. Keep settings outside the requested change.

## Choose the settings

| Request | What to change |
| --- | --- |
| Brand the site | Set `title`, `subtitle`, or the Markdown `footer`. For `stylesheet` and `favicon`, use paths to published files relative to the documentation root. |
| Introduce the site to agents | Set `llms.header`. Check the result at `/llms.txt`. |
| Exclude a draft folder | Add its root-relative path to `ignore`. To keep a page accessible but omit it from navigation, set `index: false` in its frontmatter. Search can still return that page. |
| Publish canonical URLs and discovery documents | Set `publicOrigin` to the reader-facing HTTP or HTTPS origin. Include the port if needed. Omit credentials, path segments, query, and fragment. |
| Identify a product | Set `description`, `publisher`, or `product` using the owner's details. Add official links under `product.resources`. |

For example, a site behind a reverse proxy can use the following settings. Replace the example values with the site's actual details.

```yaml
title: Example Storage documentation
publicOrigin: https://docs.example.com
publisher:
  name: Example Engineering
  url: https://example.com
product:
  name: Example Storage
  resources:
    - kind: openapi
      name: Storage API specification
      url: https://api.example.com/openapi.json
```

Use `repository`, `openapi`, `mcp`, `sdk`, `cli`, or `listing` for the resource kind. Auxesia already advertises its own documentation API and MCP server.

## Check the result

Request the changed page or discovery file. Auxesia checks for edits on a request. For a public origin change, inspect `/sitemap.xml` and the connection URL in `/mcp/server-card.json`. Compare the host with the reader-facing address.

If a request still shows old values, inspect the server log. An invalid update leaves the previous snapshot in service. Correct the reported YAML field or file path, then repeat the request.
