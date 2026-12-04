use auxesia::{content, render};
use render::Route;
use serde_json::Value;
use std::fs;
use tempfile::tempdir;

#[test]
fn homepage_and_markdown_expose_the_configured_identity() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join(".auxesia.yaml"),
        r#"
publicOrigin: https://docs.example.com:8080/
description: "Docs </script> & notes"
publisher: {name: Example, url: https://example.com}
product:
  name: Example storage
  keywords: [objects]
  resources:
    - {kind: repository, name: Source, url: https://example.com/repo}
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("README.md"),
        "---\ntitle: Start\n---\n# Start",
    )
    .unwrap();
    let site = render::build(content::build(dir.path()).unwrap()).unwrap();
    for path in ["/", "/README.md"] {
        let Route::Page { html, .. } = &site.routes[path] else {
            panic!()
        };
        assert!(html.contains(r#"<link rel="canonical" href="https://docs.example.com:8080/">"#));
    }
    let Route::Page { html, .. } = &site.routes["/"] else {
        panic!()
    };
    let doc = scraper::Html::parse_document(html);
    let script = doc
        .select(&scraper::Selector::parse("script[type='application/ld+json']").unwrap())
        .next()
        .unwrap();
    let json: Value = serde_json::from_str(&script.text().collect::<String>()).unwrap();
    assert_eq!(json["description"], "Docs </script> & notes");
    assert_eq!(json["publisher"]["name"], "Example");
    let Route::Blob { bytes, .. } = &site.routes["/llms.txt"] else {
        panic!()
    };
    for link in [
        "/_auxesia/openapi.json",
        "/.well-known/ard.json",
        "https://example.com/repo",
    ] {
        assert!(
            html.contains(link) && std::str::from_utf8(bytes).unwrap().contains(link),
            "{link}"
        );
    }
}

#[test]
fn invalid_config_reports_the_field() {
    for (yaml, field) in [
        ("publicOrigin: https://example.com/path", "publicOrigin"),
        ("publicOrigin: https://user@example.com", "publicOrigin"),
        ("publicOrigin: 'https://example.com?'", "publicOrigin"),
        ("publicOrigin: file:///etc", "publicOrigin"),
        (
            "product: {name: Site, resources: [{kind: cli, name: Tool, url: 'javascript:run()'}]}",
            "url",
        ),
        ("publisher: {name: '', url: https://example.com}", "name"),
    ] {
        let root = tempdir().unwrap();
        fs::write(root.path().join(".auxesia.yaml"), yaml).unwrap();
        let err = content::build(root.path()).unwrap_err();
        assert!(err.to_string().contains(field), "{err}");
    }
}

#[test]
fn long_page_urls_require_an_owner_sitemap() {
    let root = tempdir().unwrap();
    fs::write(
        root.path().join(".auxesia.yaml"),
        "publicOrigin: https://docs.example.com",
    )
    .unwrap();
    let mut dir = root.path().to_owned();
    for _ in 0..4 {
        dir.push("ø".repeat(100));
    }
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("page.md"), "---\ntitle: Page\n---\n").unwrap();
    let site = content::build(root.path()).unwrap();
    let error = render::build(site).expect_err("overlong escaped URLs need an owner sitemap");
    assert!(
        error
            .errors
            .iter()
            .any(|e| e.contains("2048") && e.contains("sitemap.xml"))
    );
    fs::write(root.path().join("sitemap.xml"), "<sitemapindex/>").unwrap();
    render::build(content::build(root.path()).unwrap()).unwrap();
}
