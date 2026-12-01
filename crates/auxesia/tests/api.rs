use auxesia::server::App;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::{fs, sync::Arc};
use tempfile::TempDir;
use tower::ServiceExt;

fn put(root: &TempDir, path: &str, content: impl AsRef<[u8]>) {
    let path = root.path().join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

const DEPLOY: &str = "---\nname: Deploy\ndescription: Deploy a service\n---\n# Deploy\nSee [checks](references/checks.md).";

fn site() -> TempDir {
    let root = TempDir::new().unwrap();
    put(
        &root,
        ".auxesia.yaml",
        "title: Example\nllms:\n  header: Start with the guide.\n",
    );
    put(&root, "index.md", "---\ntitle: Home\n---\nHome");
    put(
        &root,
        "guide.md",
        "---\ntitle: Quasar guide\n---\n# Quasar\nAbout quasars.",
    );
    put(&root, "skills/deploy/SKILL.md", DEPLOY);
    put(&root, "skills/deploy/references/checks.md", "# Checks\n");
    put(
        &root,
        "skills/deploy/logo.png",
        [0x89, b'P', b'N', b'G', 0xff],
    );
    put(
        &root,
        "skills/secret.md",
        "---\nname: Secret\nindex: false\n---\n# Secret",
    );
    root
}

async fn get(app: &Arc<App>, uri: &str, method: &str) -> (StatusCode, String, Vec<u8>) {
    let res = app
        .router()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let content_type = res.headers()["content-type"].to_str().unwrap().to_owned();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, content_type, body)
}

async fn api(app: &Arc<App>, uri: &str) -> (StatusCode, Value) {
    let (status, content_type, body) = get(app, uri, "GET").await;
    assert_eq!(content_type, "application/json; charset=utf-8", "{uri}");
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn read_guidance_returns_title_header_and_guidance() {
    let root = site();
    let app = App::open(root.path(), false).unwrap();
    let (status, body) = api(&app, "/_auxesia/api/read_guidance").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["title"], "Example");
    assert_eq!(body["header"], "Start with the guide.");
    assert_eq!(body["guidance"], auxesia::render::GUIDANCE);
}

#[tokio::test]
async fn skill_endpoints_match_the_mcp_tools() {
    let root = site();
    let app = App::open(root.path(), false).unwrap();
    let (status, list) = api(&app, "/_auxesia/api/list_skills").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        list,
        json!([{
            "slug": "deploy",
            "name": "Deploy",
            "description": "Deploy a service",
            "page": "/skills/deploy",
            "archive": "/skills/deploy.skill",
        }])
    );
    let (status, skill) = api(&app, "/_auxesia/api/get_skill?name=deploy").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(skill["instructions"], DEPLOY);
    assert_eq!(skill["files"], json!(["logo.png", "references/checks.md"]));
    assert_eq!(skill["slug"], "deploy");
    // Hidden skills stay reachable by name.
    let (status, _) = api(&app, "/_auxesia/api/get_skill?name=secret").await;
    assert_eq!(status, StatusCode::OK);
    let (status, file) = api(
        &app,
        "/_auxesia/api/read_skill_file?name=deploy&path=references%2Fchecks.md",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        file,
        json!({"name": "deploy", "path": "references/checks.md", "text": "# Checks\n"})
    );
}

#[tokio::test]
async fn search_and_read_doc_endpoints_work() {
    let root = site();
    let app = App::open(root.path(), false).unwrap();
    let (status, results) = api(&app, "/_auxesia/api/search_docs?query=quasar&limit=1").await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, legacy) = get(&app, "/_auxesia/search.json?q=quasar&limit=1", "GET").await;
    assert_eq!(results, serde_json::from_slice::<Value>(&legacy).unwrap());
    assert_eq!(results["results"][0]["url"], "/guide.md");
    let (status, doc) = api(&app, "/_auxesia/api/read_doc?path=%2Fguide.md").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(doc["title"], "Quasar guide");
    assert_eq!(doc["url"], "/guide.md");
    assert!(doc["markdown"].as_str().unwrap().contains("About quasars."));
}

#[tokio::test]
async fn errors_are_json_with_status_codes() {
    let root = site();
    let app = App::open(root.path(), false).unwrap();
    for (uri, status, message) in [
        (
            "/_auxesia/api/run_skill",
            StatusCode::NOT_FOUND,
            "unknown tool",
        ),
        ("/_auxesia/api/", StatusCode::NOT_FOUND, "unknown tool"),
        ("/_auxesia/api", StatusCode::NOT_FOUND, "unknown tool"),
        ("/_auxesia/api/%zz", StatusCode::BAD_REQUEST, "Invalid path"),
        (
            "/_auxesia/api/search_docs?query=x&offset=99999999999999999999",
            StatusCode::BAD_REQUEST,
            "nonnegative integer",
        ),
        (
            "/_auxesia/api/get_skill",
            StatusCode::BAD_REQUEST,
            "\"name\" argument",
        ),
        (
            "/_auxesia/api/get_skill?name=nope",
            StatusCode::NOT_FOUND,
            "No skill",
        ),
        (
            "/_auxesia/api/read_skill_file?name=deploy&path=missing.md",
            StatusCode::NOT_FOUND,
            "no file",
        ),
        (
            "/_auxesia/api/read_skill_file?name=deploy&path=logo.png",
            StatusCode::BAD_REQUEST,
            "/skills/deploy.skill",
        ),
        (
            "/_auxesia/api/read_doc?path=%2Fmissing.md",
            StatusCode::NOT_FOUND,
            "No published page",
        ),
        (
            "/_auxesia/api/read_doc?path=guide.md",
            StatusCode::NOT_FOUND,
            "No published page",
        ),
        (
            "/_auxesia/api/search_docs",
            StatusCode::BAD_REQUEST,
            "\"query\" argument",
        ),
        (
            "/_auxesia/api/search_docs?query=x&limit=0",
            StatusCode::BAD_REQUEST,
            "limit",
        ),
        (
            "/_auxesia/api/search_docs?query=x&limit=ten",
            StatusCode::BAD_REQUEST,
            "nonnegative integer",
        ),
        (
            "/_auxesia/api/search_docs?query=x&offset=-1",
            StatusCode::BAD_REQUEST,
            "nonnegative integer",
        ),
        (
            "/_auxesia/api/search_docs?query=%22open",
            StatusCode::BAD_REQUEST,
            "quote",
        ),
        (
            "/_auxesia/api/list_skills?a=1&a=2",
            StatusCode::BAD_REQUEST,
            "more than once",
        ),
        (
            "/_auxesia/api/search_docs?query=x&limit=&limit=1",
            StatusCode::BAD_REQUEST,
            "more than once",
        ),
        (
            "/_auxesia/api/search_docs?query=x&limit=1&limit=",
            StatusCode::BAD_REQUEST,
            "more than once",
        ),
        (
            "/_auxesia/api/search_docs?query=x&offset=&offset=",
            StatusCode::BAD_REQUEST,
            "more than once",
        ),
    ] {
        let (actual, body) = api(&app, uri).await;
        assert_eq!(actual, status, "{uri}: {body}");
        assert!(
            body["error"].as_str().unwrap().contains(message),
            "{uri}: {body}"
        );
    }
    let (_, body) = api(&app, "/_auxesia/api/run_skill").await;
    assert!(
        body["suggestion"]
            .as_str()
            .unwrap()
            .contains("read_guidance")
    );
    let (_, body) = api(&app, "/_auxesia/api/get_skill?name=nope").await;
    assert!(body["suggestion"].as_str().unwrap().contains("list_skills"));
}

#[tokio::test]
async fn api_accepts_head_and_rejects_other_methods() {
    let root = site();
    let app = App::open(root.path(), false).unwrap();
    let (_, _, full) = get(&app, "/_auxesia/api/list_skills", "GET").await;
    let res = app
        .router()
        .oneshot(
            Request::head("/_auxesia/api/list_skills")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["content-length"], full.len().to_string());
    assert!(
        res.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .is_empty()
    );
    let res = app
        .router()
        .oneshot(
            Request::post("/_auxesia/api/list_skills")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(res.headers()["allow"], "GET, HEAD");
    assert_eq!(
        res.headers()["content-type"],
        "application/json; charset=utf-8"
    );
    let body: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("Method not allowed")
    );
}

#[tokio::test]
async fn api_sees_edits_without_a_restart() {
    let root = site();
    let app = App::open(root.path(), false).unwrap();
    let changed = DEPLOY.replace("# Deploy", "# Deploy v2");
    put(&root, "skills/deploy/SKILL.md", &changed);
    let (_, skill) = api(&app, "/_auxesia/api/get_skill?name=deploy").await;
    assert_eq!(skill["instructions"], changed);
}

#[tokio::test]
async fn llms_txt_explains_the_api() {
    let root = site();
    let app = App::open(root.path(), false).unwrap();
    let (_, _, body) = get(&app, "/llms.txt", "GET").await;
    let llms = String::from_utf8(body).unwrap();
    let api = llms.split("\n## API\n").nth(1).expect("API section");
    for tool in auxesia::tools::NAMES {
        assert!(
            api.contains(&format!("/_auxesia/api/{tool}")),
            "{tool} missing: {api}"
        );
    }
    assert!(llms.contains("read_guidance"));
}

#[tokio::test]
async fn api_rejects_foreign_browser_origins() {
    let root = site();
    let app = App::open(root.path(), false).unwrap();
    for (origin, status) in [
        ("https://attacker.example", StatusCode::FORBIDDEN),
        ("http://localhost.attacker.example", StatusCode::FORBIDDEN),
        ("http://127.0.0.1:8080", StatusCode::OK),
        ("http://localhost:3000", StatusCode::OK),
    ] {
        let res = app
            .router()
            .oneshot(
                Request::get("/_auxesia/api/list_skills")
                    .header("origin", origin)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), status, "{origin}");
        assert_eq!(
            res.headers()["content-type"],
            "application/json; charset=utf-8"
        );
    }
}

#[tokio::test]
async fn empty_integer_parameters_select_the_default() {
    let root = site();
    let app = App::open(root.path(), false).unwrap();
    let (status, body) = api(
        &app,
        "/_auxesia/api/search_docs?query=quasar&limit=&offset=",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 1);
    let (status, body) = api(
        &app,
        "/_auxesia/api/search_docs?query=quasar&offset=18446744073709551615",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["results"], json!([]));
}

#[tokio::test]
async fn read_doc_accepts_pasted_and_encoded_urls() {
    let root = site();
    put(&root, "what?.md", "---\ntitle: Question\n---\nWhat");
    put(&root, "caf%C3%A9.md", "---\ntitle: Percent\n---\nPercent");
    let app = App::open(root.path(), false).unwrap();
    let (_, results) = api(&app, "/_auxesia/api/search_docs?query=question").await;
    assert_eq!(results["results"][0]["url"], "/what%3F.md");
    for (uri, title) in [
        // Pasted search_docs URLs, without a second encoding.
        ("/_auxesia/api/read_doc?path=/what%3F.md", "Question"),
        ("/_auxesia/api/read_doc?path=/caf%25C3%25A9.md", "Percent"),
        // The same URLs, encoded again as query values.
        ("/_auxesia/api/read_doc?path=%2Fwhat%253F.md", "Question"),
        (
            "/_auxesia/api/read_doc?path=%2Fcaf%2525C3%2525A9.md",
            "Percent",
        ),
    ] {
        let (status, doc) = api(&app, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {doc}");
        assert_eq!(doc["title"], title, "{uri}");
    }
}

#[tokio::test]
async fn read_doc_rejects_paths_that_name_two_pages() {
    let root = site();
    put(&root, "café.md", "---\ntitle: Unicode\n---\nUnicode");
    put(&root, "caf%C3%A9.md", "---\ntitle: Percent\n---\nPercent");
    let app = App::open(root.path(), false).unwrap();
    // Each value reads as "/caf%C3%A9.md" after query decoding. That is the encoded
    // form of the Unicode page URL and the literal name of the Percent page.
    for uri in [
        "/_auxesia/api/read_doc?path=/caf%25C3%25A9.md",
        "/_auxesia/api/read_doc?path=%2Fcaf%25C3%25A9.md",
    ] {
        let (status, body) = api(&app, uri).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}: {body}");
        assert!(
            body["error"].as_str().unwrap().contains("two pages"),
            "{body}"
        );
        assert!(
            body["suggestion"]
                .as_str()
                .unwrap()
                .contains("Accept: text/markdown"),
            "{body}"
        );
    }
    // Values without this ambiguity still resolve.
    for (uri, title) in [
        ("/_auxesia/api/read_doc?path=/caf%C3%A9.md", "Unicode"),
        (
            "/_auxesia/api/read_doc?path=%2Fcaf%2525C3%2525A9.md",
            "Percent",
        ),
    ] {
        let (status, doc) = api(&app, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {doc}");
        assert_eq!(doc["title"], title, "{uri}");
    }
}
