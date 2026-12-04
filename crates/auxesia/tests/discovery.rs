use auxesia::{render::Route, snapshot};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, io::Cursor, sync::Arc};

fn blob<'a>(snap: &'a auxesia::render::Snapshot, path: &str) -> &'a [u8] {
    let Route::Blob { bytes, .. } = &snap.routes[path] else {
        panic!("{path}")
    };
    bytes
}
fn json(snap: &auxesia::render::Snapshot, path: &str) -> Value {
    serde_json::from_slice(blob(snap, path)).unwrap()
}

#[test]
fn discovery_follows_snapshot_contents_and_archive_format() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    fs::create_dir_all(dir.join("skills/package")).unwrap();
    fs::write(
        dir.join("skills/package/SKILL.md"),
        "---\nname: package\ndescription: Run tasks.\n---\nHello",
    )
    .unwrap();
    fs::write(dir.join("skills/package/data"), "help").unwrap();
    fs::write(
        dir.join("skills/legacy.md"),
        "---\nname: Legacy Title\n---\nOld skill",
    )
    .unwrap();
    fs::write(
        dir.join("skills/hidden.md"),
        "---\nname: hidden\ndescription: Hidden.\nindex: false\n---\nHidden",
    )
    .unwrap();
    fs::write(
        dir.join("skills/simple.md"),
        "---\nname: simple\ndescription: Simple skill.\n---\nRead this",
    )
    .unwrap();
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\nHome").unwrap();
    fs::create_dir(dir.join("guide")).unwrap();
    fs::write(
        dir.join("guide/README.md"),
        "---\ntitle: Hidden guide\nindex: false\n---\nHidden",
    )
    .unwrap();
    fs::write(dir.join("a & b.md"), "---\ntitle: Escaped URL\n---\nHello").unwrap();
    let before = snapshot::load(dir, None).unwrap();
    assert!(!before.snapshot.routes.contains_key("/sitemap.xml"));
    fs::write(
        dir.join(".auxesia.yaml"),
        "publicOrigin: https://docs.example.com\nproduct:\n  name: Product\n  resources:\n    - {kind: mcp, name: Product MCP, url: https://product.example/mcp}\n    - {kind: openapi, name: Product API, url: https://product.example/openapi.yaml}\n",
    )
    .unwrap();
    let configured = snapshot::load(dir, Some(&before)).unwrap();
    assert!(configured.errors.is_empty(), "{:?}", configured.errors);
    let s = &configured.snapshot;
    assert!(
        configured
            .warnings
            .iter()
            .any(|w| w.contains("/skills/legacy: omitted"))
    );
    assert!(s.routes.contains_key("/skills/legacy.skill"));
    let sitemap = std::str::from_utf8(blob(s, "/sitemap.xml")).unwrap();
    let xml = roxmltree::Document::parse(sitemap).unwrap();
    assert!(
        xml.root_element()
            .has_tag_name(("http://www.sitemaps.org/schemas/sitemap/0.9", "urlset"))
    );
    let locations: Vec<_> = xml
        .descendants()
        .filter(|node| node.has_tag_name("loc"))
        .filter_map(|node| node.text())
        .collect();
    assert!(locations.contains(&"https://docs.example.com/a%20%26%20b.md"));
    assert_eq!(
        locations
            .iter()
            .filter(|url| **url == "https://docs.example.com/")
            .count(),
        1
    );
    for alias in ["index.md", "guide/", "hidden", ".skill"] {
        assert!(!sitemap.contains(alias), "{sitemap}");
    }
    assert!(
        std::str::from_utf8(blob(s, "/robots.txt"))
            .unwrap()
            .contains("Sitemap: https://docs.example.com/sitemap.xml")
    );
    let entries = json(s, "/.well-known/ard.json");
    // Select the manifest definition; the upstream root validates one entry by default.
    let mut schema: Value = serde_json::from_str(include_str!("schemas/ard-entry.json")).unwrap();
    schema["$ref"] = "#/$defs/ArdManifest".into();
    let validator = jsonschema::validator_for(&schema).unwrap();
    validator.validate(&entries).unwrap();
    let external = entries["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["displayName"] == "Product MCP")
        .unwrap();
    assert_eq!(
        external["data"]["mcpServers"]["product"]["url"],
        "https://product.example/mcp"
    );
    assert!(external.get("url").is_none());
    let api = entries["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["displayName"] == "Product API")
        .unwrap();
    assert_eq!(api["url"], "https://product.example/openapi.yaml");
    let mut schema: Value =
        serde_json::from_str(include_str!("schemas/mcp-server-card.json")).unwrap();
    schema["$ref"] = "#/$defs/ServerCard".into();
    jsonschema::validator_for(&schema)
        .unwrap()
        .validate(&json(s, "/mcp/server-card.json"))
        .unwrap();
    let card = &entries["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "application/mcp-server-card+json")
        .unwrap()["url"];
    assert_eq!(card, "https://docs.example.com/mcp/server-card.json");
    assert_eq!(
        json(s, "/mcp/server-card.json")["remotes"][0]["url"],
        "https://docs.example.com/mcp"
    );
    assert_eq!(
        blob(s, "/mcp/server-card"),
        blob(s, "/mcp/server-card.json")
    );
    let skills = json(s, "/.well-known/agent-skills/index.json");
    assert_eq!(
        skills["$schema"],
        "https://schemas.agentskills.io/discovery/0.2.0/schema.json"
    );
    let list = skills["skills"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    for skill in list {
        let path = url::Url::parse(skill["url"].as_str().unwrap()).unwrap();
        let bytes = blob(s, path.path());
        assert_eq!(
            skill["digest"],
            format!("sha256:{:x}", Sha256::digest(bytes))
        );
        if skill["type"] == "archive" {
            let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
            assert!(archive.by_name("SKILL.md").is_ok());
            assert!(archive.by_name("data").is_ok());
        } else {
            assert_eq!(bytes, fs::read(dir.join("skills/simple.md")).unwrap());
        }
    }
    fs::write(dir.join("robots.txt"), "User-agent: *\nDisallow: /").unwrap();
    fs::write(dir.join("sitemap.xml"), "<custom/>").unwrap();
    let custom = snapshot::load(dir, Some(&configured)).unwrap();
    let path = "/_auxesia/agent-skills/package.zip";
    assert!(std::ptr::eq(blob(s, path), blob(&custom.snapshot, path)));
    assert_eq!(blob(&custom.snapshot, "/sitemap.xml"), b"<custom/>");
    assert_eq!(
        blob(&custom.snapshot, "/robots.txt"),
        b"User-agent: *\nDisallow: /"
    );
    fs::write(dir.join("skills/package/data"), "additional help").unwrap();
    let updated = snapshot::load(dir, Some(&custom)).unwrap();
    assert_ne!(blob(&updated.snapshot, path), blob(&custom.snapshot, path));
    assert_ne!(
        json(&updated.snapshot, "/.well-known/agent-skills/index.json"),
        skills
    );
    fs::write(dir.join(".auxesia.yaml"), "publicOrigin: broken").unwrap();
    let invalid = snapshot::load(dir, Some(&updated)).unwrap();
    assert!(Arc::ptr_eq(&invalid.snapshot, &updated.snapshot));
}
