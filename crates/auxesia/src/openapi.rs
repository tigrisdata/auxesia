//! The OpenAPI description of the read-only HTTP tools.
use crate::{mcp, tools::API_PREFIX};
use serde_json::{Map, Value, json};

fn text_record(fields: &[&str]) -> Value {
    let properties: Map<_, _> = fields
        .iter()
        .map(|name| (name.to_string(), json!({"type": "string"})))
        .collect();
    json!({"type": "object", "properties": properties, "required": fields})
}

fn skill_summary() -> Value {
    let mut schema = text_record(&["name", "slug", "page", "archive"]);
    schema["properties"]["description"] = json!({"type": "string"});
    schema
}

fn output_schema(name: &str) -> Value {
    match name {
        "read_guidance" => text_record(&["title", "header", "guidance"]),
        "read_doc" => text_record(&["title", "url", "markdown"]),
        "read_skill_file" => text_record(&["name", "path", "text"]),
        "list_skills" => json!({"type": "array", "items": skill_summary()}),
        "get_skill" => {
            let mut schema = skill_summary();
            schema["properties"]["instructions"] = json!({"type": "string"});
            schema["properties"]["files"] = json!({"type": "array", "items": {"type": "string"}});
            schema["required"]
                .as_array_mut()
                .unwrap()
                .extend([json!("instructions"), json!("files")]);
            schema
        }
        "search_docs" => json!({
            "type": "object",
            "required": ["total", "results"],
            "properties": {
                "total": {"type": "integer", "minimum": 0},
                "results": {"type": "array", "items": text_record(&["title", "url", "excerpt"])}
            }
        }),
        _ => unreachable!("each published tool must have an HTTP response schema: {name}"),
    }
}

pub fn document() -> Value {
    let mut paths = Map::new();
    for tool in mcp::tool_definitions() {
        let required = tool.input_schema["required"].as_array();
        let parameters: Vec<_> = tool.input_schema["properties"].as_object().unwrap().iter()
            .map(|(name, schema)| json!({
                "name": name, "in": "query", "schema": schema,
                "required": required.is_some_and(|names| names.iter().any(|field| field == name))
            })).collect();
        let mut responses = json!({
            "200": {"description": "Tool result.", "content": {"application/json": {"schema": output_schema(&tool.name)}}}
        });
        for (status, description) in [
            ("400", "Invalid or repeated argument."),
            ("403", "The browser origin is forbidden."),
            ("404", "The requested resource does not exist."),
            ("405", "The method must be GET or HEAD."),
            ("500", "The server could not complete the operation."),
        ] {
            responses[status] = json!({
                "description": description,
                "content": {"application/json": {"schema": {"$ref": "#/components/schemas/Error"}}}
            });
        }
        paths.insert(
            format!("{API_PREFIX}{}", tool.name),
            json!({"get": {
                "operationId": tool.name, "description": tool.description,
                "parameters": parameters, "responses": responses,
            }}),
        );
    }
    let mut error = text_record(&["error"]);
    error["properties"]["suggestion"] = json!({"type": "string"});
    json!({
        "openapi": "3.1.0",
        "info": {"title": "Auxesia documentation tools", "version": env!("CARGO_PKG_VERSION"),
                 "description": "Read documentation and published skills. Each GET operation also accepts HEAD for its response headers."},
        "servers": [{"url": "/"}],
        "paths": paths,
        "components": {"schemas": {"Error": error}},
    })
}
