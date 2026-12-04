use crate::{
    config::ResourceKind,
    content::Site,
    render::{self, Route, Snapshot, insert},
    skills::Skill,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::Arc};

pub(crate) const ARD_PATH: &str = "/.well-known/ard.json";
const CARD: &str = "/mcp/server-card.json";
const OPENAPI: &str = "/_auxesia/openapi.json";
const SKILLS: &str = "/.well-known/agent-skills/index.json";
const SKILL_SCHEMA: &str = "https://schemas.agentskills.io/discovery/0.2.0/schema.json";
const CARD_SCHEMA: &str =
    "https://static.modelcontextprotocol.io/schemas/v1/server-card.schema.json";

fn blob(bytes: impl Into<Arc<[u8]>>, content_type: &str) -> Route {
    Route::Blob {
        bytes: bytes.into(),
        content_type: content_type.into(),
        download: None,
    }
}

fn json_blob(value: Value) -> Route {
    blob(value.to_string().into_bytes(), "application/json")
}

fn check_sitemap_limits(
    location_bytes: usize,
    urls: usize,
    xml_bytes: usize,
) -> Result<(), &'static str> {
    if location_bytes >= 2048 {
        return Err("an encoded URL must be shorter than 2048 characters");
    }
    if urls > 50_000 {
        return Err("a sitemap can contain at most 50000 URLs");
    }
    if xml_bytes > 52_428_800 {
        return Err("a sitemap can contain at most 52428800 bytes");
    }
    Ok(())
}

fn sitemap(site: &Site, routes: &BTreeMap<String, Route>, origin: &str) -> Result<Route, String> {
    const END: &str = "</urlset>\n";
    let mut urls = 0;
    let mut body = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for (path, route) in routes {
        if !matches!(route, Route::Page { .. }) || render::canonical_path(site, path) != path {
            continue;
        }
        let page = site
            .pages
            .get(path)
            .or_else(|| render::directory_page(site, path).map(|(_, p)| p));
        if page.is_some_and(|p| !p.index) {
            continue;
        }
        let location = format!("{origin}{}", render::url(path));
        body.push_str(&maud::html! { url { loc { (location) } } }.into_string());
        body.push('\n');
        urls += 1;
        // Both the normalized origin and encoded path are ASCII.
        check_sitemap_limits(location.len(), urls, body.len() + END.len()).map_err(|reason| {
            format!("Cannot generate /sitemap.xml while adding {path}: {reason}. Supply sitemap.xml in the documentation root to publish your own sitemap or sitemap index.")
        })?;
    }
    body.push_str(END);
    Ok(blob(body.into_bytes(), "application/xml"))
}

fn catalog(site: &Site, origin: &str, skill_entries: &[Value]) -> Value {
    let parsed = url::Url::parse(origin).expect("validated public origin");
    let host = parsed.host_str().unwrap();
    // The ARD publisher segment allows DNS characters only, including for IP origins.
    let publisher = if host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
    {
        host.to_owned()
    } else {
        format!("ip-{:x}", Sha256::digest(host.as_bytes()))
    };
    let urn = format!(
        "urn:air:{publisher}:auxesia{}",
        parsed.port().map(|p| format!("-{p}")).unwrap_or_default()
    );
    let mut entries = vec![
        json!({
            "identifier": format!("{urn}:mcp"),
            "displayName": "Documentation MCP server",
            "description": "Search and read this documentation and its skills.",
            "type": "application/mcp-server-card+json",
            "url": format!("{origin}{CARD}"),
            "representativeQueries": ["How do I search these docs?", "Which skills can I download?"]
        }),
        json!({
            "identifier": format!("{urn}:openapi"),
            "displayName": "Documentation HTTP API",
            "type": "application/vnd.oai.openapi+json",
            "url": format!("{origin}{OPENAPI}"),
            "representativeQueries": ["How do I read a page over HTTP?", "How can I list documentation skills?"]
        }),
    ];
    for skill in skill_entries {
        let slug = skill["name"].as_str().unwrap();
        let media_type = if skill["type"] == "archive" {
            "application/agent-skills+zip"
        } else {
            "application/agent-skills+md"
        };
        entries.push(json!({
            "identifier": format!("{urn}:skill-{slug}"),
            "displayName": slug,
            "type": media_type,
            "url": skill["url"],
            "description": skill["description"]
        }));
    }
    if let Some(product) = &site.config.product {
        for resource in &product.resources {
            let identity = Sha256::digest(resource.url.as_bytes());
            let entry = match resource.kind {
                ResourceKind::Openapi => {
                    json!({
                        "identifier": format!("{urn}:product-api-{identity:x}"),
                        "type": "application/vnd.oai.openapi",
                        "url": resource.url,
                        "displayName": resource.name
                    })
                }
                // A configured MCP URL identifies the service. Describe its connection inline
                // so clients never fetch a card from a URL that speaks JSON-RPC.
                ResourceKind::Mcp => {
                    json!({
                        "identifier": format!("{urn}:product-mcp-{identity:x}"),
                        "type": "application/json",
                        "data": {"mcpServers": {"product": {"url": resource.url}}},
                        "displayName": resource.name
                    })
                }
                _ => continue,
            };
            if !entries
                .iter()
                .any(|e| e["identifier"] == entry["identifier"])
            {
                entries.push(entry);
            }
        }
    }
    json!({"entries": entries})
}

// skills::publish reuses the wrapped archive Arc when its inputs are unchanged.
fn discovery_archive(
    slug: &str,
    path: &str,
    files: &BTreeMap<String, crate::content::File>,
    previous: Option<&Snapshot>,
    routes: &BTreeMap<String, Route>,
) -> Result<Arc<[u8]>, zip::result::ZipError> {
    if let Some(previous) = previous
        && let Some(archive) = previous.archives.get(slug)
        && let Some(Route::Blob { bytes, .. }) = routes.get(&format!("/skills/{slug}.skill"))
        && Arc::ptr_eq(bytes, &archive.bytes)
        && let Some(Route::Blob { bytes, .. }) = previous.routes.get(path)
    {
        return Ok(bytes.clone());
    }
    crate::skills::pack("", files).map(Into::into)
}

fn skills_index(
    origin: &str,
    skills: &BTreeMap<String, Skill>,
    previous: Option<&Snapshot>,
    routes: &mut BTreeMap<String, Route>,
    warnings: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> Vec<Value> {
    let mut entries = Vec::new();
    for (slug, skill) in skills.iter().filter(|(_, s)| s.index) {
        let description = skill.description.as_deref().unwrap_or_default();
        if slug != &skill.name
            || slug.len() > 64
            || slug.starts_with('-')
            || slug.ends_with('-')
            || slug.contains("--")
            || !slug
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || description.trim().is_empty()
            || description.chars().count() > 1024
        {
            warnings.push(format!(
                "{}: omitted from Agent Skills discovery. Use the same lowercase skill name and slug \
                 (1–64 letters, digits or single interior hyphens) and a description of 1–1024 characters.",
                skill.page
            ));
            continue;
        }
        let (path, kind, mime, bytes) = if skill.files.len() == 1 {
            (
                format!("/_auxesia/agent-skills/{slug}/SKILL.md"),
                "skill-md",
                "text/markdown; charset=utf-8",
                skill.files["SKILL.md"].bytes.clone(),
            )
        } else {
            let path = format!("/_auxesia/agent-skills/{slug}.zip");
            let bytes = match discovery_archive(slug, &path, &skill.files, previous, routes) {
                Ok(bytes) => bytes,
                Err(err) => {
                    errors.push(format!(
                        "{}: cannot generate discovery archive: {err}",
                        skill.page
                    ));
                    continue;
                }
            };
            (path, "archive", "application/zip", bytes)
        };
        entries.push(json!({
            "name": slug,
            "type": kind,
            "description": description,
            "url": format!("{origin}{path}"),
            "digest": format!("sha256:{:x}", Sha256::digest(&bytes))
        }));
        insert(routes, path, blob(bytes, mime), errors);
    }
    entries
}

pub(crate) fn publish(
    site: &mut Site,
    skills: &BTreeMap<String, Skill>,
    previous: Option<&Snapshot>,
    routes: &mut BTreeMap<String, Route>,
    errors: &mut Vec<String>,
) {
    insert(
        routes,
        OPENAPI.into(),
        json_blob(crate::openapi::document()),
        errors,
    );
    let Some(origin) = site.config.public_origin.as_deref() else {
        return;
    };
    if !routes.contains_key("/sitemap.xml") {
        match sitemap(site, routes, origin) {
            Ok(route) => insert(routes, "/sitemap.xml".into(), route, errors),
            Err(error) => errors.push(error),
        }
    }
    if !routes.contains_key("/robots.txt") {
        insert(
            routes,
            "/robots.txt".into(),
            blob(
                format!("User-agent: *\nAllow: /\nSitemap: {origin}/sitemap.xml\n").into_bytes(),
                "text/plain; charset=utf-8",
            ),
            errors,
        );
    }
    let index = skills_index(origin, skills, previous, routes, &mut site.warnings, errors);
    insert(
        routes,
        ARD_PATH.into(),
        json_blob(catalog(site, origin, &index)),
        errors,
    );
    insert(
        routes,
        SKILLS.into(),
        json_blob(json!({
            "$schema": SKILL_SCHEMA,
            "skills": index
        })),
        errors,
    );
    let card = json!({
        "$schema": CARD_SCHEMA,
        "name": "com.tigrisdata/auxesia",
        "description": "Search and read documentation, skills, and supporting files.",
        "version": env!("CARGO_PKG_VERSION"),
        "websiteUrl": format!("{origin}/"),
        "remotes": [{"type": "streamable-http", "url": format!("{origin}/mcp")}]
    });
    let card = json_blob(card);
    insert(routes, "/mcp/server-card".into(), card.clone(), errors);
    insert(routes, CARD.into(), card, errors);
}

#[cfg(test)]
mod sitemap_tests {
    use super::check_sitemap_limits;

    #[test]
    fn accepts_protocol_limits_and_rejects_the_first_excess() {
        assert!(check_sitemap_limits(2047, 50_000, 52_428_800).is_ok());
        assert!(check_sitemap_limits(2048, 1, 100).is_err());
        assert!(check_sitemap_limits(100, 50_001, 2_000_000).is_err());
        assert!(check_sitemap_limits(100, 50_000, 52_428_801).is_err());
    }
}
