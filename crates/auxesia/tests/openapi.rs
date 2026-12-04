use auxesia::{server::App, tools};
use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use serde_json::Value;
use std::{fs, sync::Arc};
use tempfile::tempdir;
use tower::ServiceExt;

async fn get(app: &Arc<App>, uri: &str, status: u16) -> Value {
    let response = app
        .router()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), status, "{uri}");
    serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap()
}

#[tokio::test]
async fn published_contract_matches_each_tool_response() {
    let root = tempdir().unwrap();
    fs::write(
        root.path().join("index.md"),
        "---\ntitle: Welcome\n---\nWelcome",
    )
    .unwrap();
    let skill = root.path().join("skills/demo");
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "---\nname: Demo\n---\nDemo").unwrap();
    fs::write(skill.join("notes.txt"), "Read the guide.").unwrap();
    let app = App::open(root.path(), false).unwrap();
    let spec = get(&app, "/_auxesia/openapi.json", 200).await;
    // Pinned from https://spec.openapis.org/oas/3.1/schema/2025-09-15.
    let openapi_schema: Value =
        serde_json::from_str(include_str!("schemas/openapi-3.1-2025-09-15.json")).unwrap();
    jsonschema::validate(&openapi_schema, &spec).unwrap();
    assert_eq!(spec["openapi"], "3.1.0");
    assert_eq!(spec["servers"][0]["url"], "/");
    assert_eq!(spec["paths"].as_object().unwrap().len(), tools::NAMES.len());
    for (name, query) in [
        ("read_guidance", ""),
        ("list_skills", ""),
        ("get_skill", "?name=demo"),
        ("read_skill_file", "?name=demo&path=notes.txt"),
        ("search_docs", "?query=Welcome"),
        ("read_doc", "?path=/"),
    ] {
        let path = format!("{}{name}", tools::API_PREFIX);
        let operation = &spec["paths"][&path]["get"];
        assert_eq!(operation["operationId"], name);
        assert!(
            operation["description"]
                .as_str()
                .is_some_and(|s| !s.is_empty())
        );
        let schema = &operation["responses"]["200"]["content"]["application/json"]["schema"];
        let instance = get(&app, &format!("{path}{query}"), 200).await;
        assert!(
            jsonschema::is_valid(schema, &instance),
            "{name}: {instance}"
        );
        assert!(
            !jsonschema::is_valid(schema, &Value::Null),
            "{name}: missing response schema"
        );
    }
    let search = &spec["paths"]["/_auxesia/api/search_docs"]["get"];
    let params = search["parameters"].as_array().unwrap();
    let param = |key| params.iter().find(|p| p["name"] == key).unwrap();
    assert_eq!(param("query")["required"], true);
    assert_eq!(param("query")["in"], "query");
    assert_eq!(param("limit")["schema"]["maximum"], 50);
    assert_eq!(param("offset")["schema"]["default"], 0);
    let error = get(&app, "/_auxesia/api/search_docs", 400).await;
    let schema = &search["responses"]["400"]["content"]["application/json"]["schema"];
    let reference = schema["$ref"].as_str().unwrap().strip_prefix('#').unwrap();
    let schema = spec.pointer(reference).unwrap();
    assert!(jsonschema::is_valid(schema, &error));
    assert!(!jsonschema::is_valid(schema, &Value::Null));
}
