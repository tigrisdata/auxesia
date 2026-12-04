use auxesia::{content, render, server::App};
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use std::path::Path;
use tower::ServiceExt;

/// The shipped documentation is a real site fixture, including a downloadable skill.
#[tokio::test]
async fn serves_its_own_documentation_without_diagnostics() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let site = content::build(&root).unwrap();
    let snapshot = render::build(content::build(&root).unwrap()).unwrap();
    assert!(snapshot.warnings.is_empty(), "{:?}", snapshot.warnings);
    assert!(site.pages.contains_key("/getting-started.md"));
    assert!(site.pages.contains_key("/skills/install-auxesia"));
    assert!(!snapshot.routes.contains_key("/plans/auxesia-v1.md"));
    assert!(!snapshot.routes.contains_key("/plans/"));
    for page in site.pages.values() {
        let arena = comrak::Arena::new();
        let document = comrak::parse_document(&arena, &page.body, &comrak::Options::default());
        for node in document.descendants() {
            let data = node.data.borrow();
            let (comrak::nodes::NodeValue::Link(link) | comrak::nodes::NodeValue::Image(link)) =
                &data.value
            else {
                continue;
            };
            let target = link.url.split(['#', '?']).next().unwrap();
            if target.is_empty() || target.contains(':') || target.starts_with("//") {
                continue;
            }
            let target = percent_encoding::percent_decode_str(target)
                .decode_utf8()
                .unwrap();
            let mut parts: Vec<&str> = if target.starts_with('/') {
                vec![]
            } else {
                let mut parts: Vec<_> = page.source_path.split('/').collect();
                parts.pop();
                parts
            };
            for part in target.split('/') {
                match part {
                    "" | "." => {}
                    ".." => {
                        parts.pop();
                    }
                    value => parts.push(value),
                }
            }
            let route = format!(
                "/{}{}",
                parts.join("/"),
                if target.ends_with('/') && !parts.is_empty() {
                    "/"
                } else {
                    ""
                }
            );
            assert!(
                snapshot.routes.contains_key(&route),
                "{} links to missing route {route}",
                page.source_path
            );
        }
    }
    let app = App::open(&root, true).unwrap();
    for (path, page) in &site.pages {
        let response = app
            .router()
            .oneshot(
                Request::builder()
                    .uri(render::url(path))
                    .header("accept", "text/markdown")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(bytes.as_ref(), page.source.as_ref(), "{path}");
    }
    for (path, expected_type) in [
        ("/", "text/html; charset=utf-8"),
        ("/reference/", "text/html; charset=utf-8"),
        ("/llms.txt", "text/plain; charset=utf-8"),
        ("/skills/install-auxesia.skill", "application/zip"),
    ] {
        let response = app
            .router()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.headers()["content-type"], expected_type);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        if path == "/" {
            let html = std::str::from_utf8(&body).unwrap();
            assert!(html.contains("display: none"));
            assert!(!html.contains("auxesia-errors"));
        } else if path.ends_with(".skill") {
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(body)).unwrap();
            assert!(zip.by_name("install-auxesia/SKILL.md").is_ok());
            assert!(zip.len() >= 2);
        }
    }
}

/// Start with only a homepage and exercise the interfaces it advertises.
#[tokio::test]
async fn discovers_tools_and_retrieves_a_published_skill() {
    use scraper::{Html, Selector};
    use serde_json::{Value, json};
    use std::fs;

    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let root = tempfile::tempdir().unwrap();
    for path in [
        "README.md",
        "skills/configure-auxesia/SKILL.md",
        "skills/use-auxesia-api/SKILL.md",
        "skills/install-auxesia/SKILL.md",
        "skills/install-auxesia/references/checks.md",
    ] {
        let dest = root.path().join(path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(docs.join(path), dest).unwrap();
    }
    fs::write(
        root.path().join(".auxesia.yaml"),
        "title: Auxesia\npublicOrigin: https://docs.example.test\n",
    )
    .unwrap();
    let router = App::open(root.path(), false).unwrap().router();
    async fn read(router: &axum::Router, request: Request<Body>) -> Vec<u8> {
        let res = router.clone().oneshot(request).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        res.into_body().collect().await.unwrap().to_bytes().to_vec()
    }
    let get = |url: &str| Request::get(url).body(Body::empty()).unwrap();
    let body = read(&router, get("/")).await;
    let html = Html::parse_document(std::str::from_utf8(&body).unwrap());
    let links = html
        .select(&Selector::parse("[href]").unwrap())
        .filter_map(|node| node.attr("href"))
        .collect::<Vec<_>>();
    let link = |suffix: &str| {
        links
            .iter()
            .find(|url| url.ends_with(suffix))
            .unwrap_or_else(|| panic!("missing link to {suffix}"))
            .trim_start_matches("https://docs.example.test")
    };
    let spec: Value =
        serde_json::from_slice(&read(&router, get(link("/openapi.json"))).await).unwrap();
    let paths = spec["paths"].as_object().unwrap();
    let operation = |id: &str| {
        paths
            .iter()
            .find(|(_, path)| path["get"]["operationId"] == id)
            .unwrap()
            .0
    };
    let search: Value = serde_json::from_slice(
        &read(
            &router,
            get(&format!("{}?query=install", operation("search_docs"))),
        )
        .await,
    )
    .unwrap();
    assert!(search["total"].as_u64().unwrap() > 0);
    let skills: Value =
        serde_json::from_slice(&read(&router, get(operation("list_skills"))).await).unwrap();
    for slug in ["install-auxesia", "configure-auxesia", "use-auxesia-api"] {
        let skill = skills
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["slug"] == slug)
            .unwrap();
        let bytes = read(&router, get(skill["archive"].as_str().unwrap())).await;
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        assert!(archive.by_name(&format!("{slug}/SKILL.md")).is_ok());
    }

    let init = json!({"jsonrpc":"2.0","method":"initialize","id":1,"params":{
        "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"discovery-test","version":"1"}
    }});
    let catalog: Value =
        serde_json::from_slice(&read(&router, get(link("/ard.json"))).await).unwrap();
    let entry = catalog["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["type"] == "application/mcp-server-card+json")
        .unwrap();
    let card_url = url::Url::parse(entry["url"].as_str().unwrap()).unwrap();
    let card: Value = serde_json::from_slice(&read(&router, get(card_url.path())).await).unwrap();
    let endpoint = url::Url::parse(card["remotes"][0]["url"].as_str().unwrap()).unwrap();
    let request = Request::post(endpoint.path())
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(Body::from(init.to_string()))
        .unwrap();
    let result: Value = serde_json::from_slice(&read(&router, request).await).unwrap();
    assert_eq!(result["result"]["serverInfo"]["name"], "auxesia");
}
