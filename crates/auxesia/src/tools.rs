//! Read-only tools shared by the MCP endpoint and the HTTP API.
use crate::{
    render::{self, Route},
    search::SearchRequest,
    skills::Skill,
    snapshot::ServingState,
};
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, sync::Arc};

/// Tool arguments, as JSON object fields.
pub type Args = Map<String, Value>;

/// The HTTP API serves each tool at this prefix followed by the tool name.
pub const API_PREFIX: &str = "/_auxesia/api/";

/// The `/llms.txt` section that tells agents how to use the HTTP API.
pub const API_USAGE: &str = r#"## API

Each MCP tool is also an HTTP endpoint. Send `GET` to `/_auxesia/api/TOOL` and put the arguments in the query string. URL-encode the argument values.

- [/_auxesia/api/read_guidance](/_auxesia/api/read_guidance): The site title, the site introduction, and the agent guidance.
- [/_auxesia/api/list_skills](/_auxesia/api/list_skills): The slug, name, description, page URL, and archive URL of each listed skill.
- `/_auxesia/api/get_skill?name=SLUG`: The skill summary, the list of supporting `files`, and the SKILL.md text in `instructions`.
- `/_auxesia/api/read_skill_file?name=SLUG&path=PATH`: The `text` of one file from a skill bundle. Use a `path` from `get_skill`.
- `/_auxesia/api/search_docs?query=WORDS`: The `results` and the `total` count. Each result has a `title`, a `url`, and an `excerpt`. The optional `limit` (1 to 50, default 10) and `offset` (default 0) select a page of results.
- `/_auxesia/api/read_doc?path=URL`: The `title`, the canonical `url`, and the original `markdown` of a page. Use a `url` from `search_docs`.

All responses are JSON. If a call fails, the response contains `error` and an optional `suggestion`. The status is 400 for a bad argument, 403 for a browser request from a non-loopback origin, 404 for an unknown tool, skill, file, or page, 405 for a method other than GET or HEAD, and 500 for a server fault.

For `read_doc`, you can paste a `url` from `search_docs` into `path` without more encoding. If the two readings of `path` find different pages, the response has status 400. Then request the page URL with `Accept: text/markdown`.
"#;

/// Arguments that the HTTP API parses as integers. Other arguments stay strings.
const INTEGER_ARGS: [&str; 2] = ["limit", "offset"];

/// Converts an HTTP query string into tool arguments.
pub fn args_from_query(query: &str) -> Result<Args, String> {
    let pairs = serde_urlencoded::from_str::<Vec<(String, String)>>(query)
        .map_err(|e| format!("Invalid query string: {e}"))?;
    let mut args = Args::new();
    let mut seen = std::collections::HashSet::new();
    for (key, value) in pairs {
        // Record the name first, so that an empty value also counts as a duplicate.
        if !seen.insert(key.clone()) {
            return Err(format!("The {key:?} parameter occurs more than once."));
        }
        let value = if INTEGER_ARGS.contains(&key.as_str()) {
            // An empty value, as an HTML form sends it, selects the default.
            if value.is_empty() {
                continue;
            }
            match value.parse::<u64>() {
                Ok(number) => json!(number),
                Err(_) => {
                    return Err(format!(
                        "The {key:?} parameter must be a nonnegative integer that fits in 64 bits."
                    ));
                }
            }
        } else {
            json!(value)
        };
        args.insert(key, value);
    }
    Ok(args)
}

/// The tools in the order that MCP lists them.
pub const NAMES: [&str; 6] = [
    "read_guidance",
    "list_skills",
    "get_skill",
    "read_skill_file",
    "search_docs",
    "read_doc",
];

/// A successful tool result. MCP and HTTP present some results differently.
pub enum Output {
    Json(Value),
    /// The original SKILL.md text and a JSON summary of the skill.
    Skill {
        instructions: String,
        about: Value,
    },
    /// The text of one file from a skill bundle.
    File {
        name: String,
        path: String,
        text: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// The arguments are not valid. The caller can correct them.
    Invalid,
    /// The arguments name a skill, file, or page that does not exist.
    NotFound,
    /// No tool has this name.
    UnknownTool,
    /// The server failed. The caller cannot correct this.
    Internal,
}

#[derive(Debug)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
    pub suggestion: Option<&'static str>,
}

impl Error {
    fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            suggestion: None,
        }
    }

    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Invalid, message)
    }

    pub(crate) fn suggest(mut self, suggestion: &'static str) -> Self {
        self.suggestion = Some(suggestion);
        self
    }
}

pub async fn call(state: Arc<ServingState>, name: &str, args: Args) -> Result<Output, Error> {
    let skills = &state.snapshot.skills;
    match name {
        "read_guidance" => Ok(Output::Json(json!({
            "title": state.snapshot.title,
            "header": state.snapshot.llms_header,
            "guidance": render::GUIDANCE,
        }))),
        "search_docs" => {
            string(&args, "query")?;
            let request =
                serde_json::from_value::<SearchRequest>(Value::Object(args)).map_err(|e| {
                    Error::new(ErrorKind::Invalid, format!("Invalid search arguments: {e}"))
                })?;
            request
                .validate()
                .map_err(|e| Error::new(ErrorKind::Invalid, e))?;
            let index = state.snapshot.search.clone();
            let results = tokio::task::spawn_blocking(move || index.search(&request))
                .await
                .map_err(|e| Error::new(ErrorKind::Internal, e.to_string()))?
                // validate() accepted the request above, so a failure here is a server fault.
                .map_err(|e| Error::new(ErrorKind::Internal, e))?;
            Ok(Output::Json(json!(results)))
        }
        "read_doc" => {
            let path = string(&args, "path")?;
            let path =
                if path.starts_with('/') && !path.starts_with("//") && !path.contains(['?', '#']) {
                    crate::server::decode_path(path)
                } else {
                    None
                };
            let Some((path, title)) = path.as_deref().and_then(|p| state.snapshot.search.page(p))
            else {
                return Err(
                    Error::new(ErrorKind::NotFound, "No published page has this path.")
                        .suggest("Use a site-relative URL from search_docs."),
                );
            };
            let Route::Page { markdown, .. } = &state.snapshot.routes[path] else {
                return Err(Error::new(
                    ErrorKind::Internal,
                    "search record does not name a page",
                ));
            };
            Ok(Output::Json(json!({
                "title": title,
                "url": render::url(path),
                "markdown": String::from_utf8_lossy(markdown),
            })))
        }
        "list_skills" => Ok(Output::Json(Value::Array(
            skills
                .iter()
                .filter(|(_, skill)| skill.index)
                .map(|(slug, skill)| summary(slug, skill))
                .collect(),
        ))),
        "get_skill" => {
            let (slug, skill) = find(skills, &args)?;
            let supporting: Vec<&str> = skill
                .files
                .keys()
                .map(String::as_str)
                .filter(|path| *path != "SKILL.md")
                .collect();
            let mut about = summary(slug, skill);
            about["files"] = json!(supporting);
            Ok(Output::Skill {
                instructions: String::from_utf8_lossy(&skill.files["SKILL.md"].bytes).into_owned(),
                about,
            })
        }
        "read_skill_file" => {
            let (slug, skill) = find(skills, &args)?;
            let path = string(&args, "path")?;
            let file = skill.files.get(path).ok_or_else(|| {
                Error::new(
                    ErrorKind::NotFound,
                    format!("Skill {slug:?} has no file {path:?}."),
                )
                .suggest("Call get_skill to list the files of this skill.")
            })?;
            let text = std::str::from_utf8(&file.bytes).map_err(|_| {
                Error::new(
                    ErrorKind::Invalid,
                    format!(
                        "{path:?} is not a text file. Download the whole skill from {}.",
                        archive(slug)
                    ),
                )
            })?;
            Ok(Output::File {
                name: slug.to_owned(),
                path: path.to_owned(),
                text: text.to_owned(),
            })
        }
        _ => Err(Error::new(
            ErrorKind::UnknownTool,
            format!("unknown tool: {name}"),
        )),
    }
}

fn string<'a>(args: &'a Args, key: &str) -> Result<&'a str, Error> {
    args.get(key).and_then(Value::as_str).ok_or_else(|| {
        Error::new(
            ErrorKind::Invalid,
            format!("The {key:?} argument must be a string."),
        )
    })
}

// Lookup is by exact slug: hidden skills stay reachable, as their direct URLs do.
fn find<'a>(
    skills: &'a BTreeMap<String, Skill>,
    args: &Args,
) -> Result<(&'a str, &'a Skill), Error> {
    let name = string(args, "name")?;
    skills
        .get_key_value(name)
        .map(|(slug, skill)| (slug.as_str(), skill))
        .ok_or_else(|| {
            Error::new(ErrorKind::NotFound, format!("No skill is named {name:?}."))
                .suggest("Call list_skills to see the available skill slugs.")
        })
}

fn archive(slug: &str) -> String {
    render::url(&format!("/skills/{slug}.skill"))
}

fn summary(slug: &str, skill: &Skill) -> Value {
    let mut value = Map::new();
    value.insert("slug".into(), json!(slug));
    value.insert("name".into(), json!(skill.name));
    if let Some(description) = &skill.description {
        value.insert("description".into(), json!(description));
    }
    value.insert("page".into(), json!(render::url(&skill.page)));
    value.insert("archive".into(), json!(archive(slug)));
    Value::Object(value)
}
