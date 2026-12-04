use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    #[serde(deserialize_with = "optional_string")]
    pub title: Option<String>,
    #[serde(deserialize_with = "string")]
    pub subtitle: String,
    #[serde(deserialize_with = "optional_string")]
    pub footer: Option<String>,
    #[serde(deserialize_with = "optional_string")]
    pub stylesheet: Option<String>,
    #[serde(deserialize_with = "optional_string")]
    pub favicon: Option<String>,
    #[serde(deserialize_with = "strings")]
    pub ignore: Vec<String>,
    pub llms: Llms,
    #[serde(rename = "publicOrigin", deserialize_with = "public_origin")]
    pub public_origin: Option<String>,
    #[serde(deserialize_with = "optional_string")]
    pub description: Option<String>,
    pub publisher: Option<Publisher>,
    pub product: Option<Product>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publisher {
    #[serde(deserialize_with = "name")]
    pub name: String,
    #[serde(deserialize_with = "web_url")]
    pub url: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Product {
    #[serde(deserialize_with = "name")]
    pub name: String,
    #[serde(default, deserialize_with = "strings")]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub resources: Vec<ProductResource>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductResource {
    pub kind: ResourceKind,
    #[serde(deserialize_with = "name")]
    pub name: String,
    #[serde(deserialize_with = "web_url")]
    pub url: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ResourceKind {
    Repository,
    Openapi,
    Mcp,
    Sdk,
    Cli,
    Listing,
}

fn name<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let value = string(deserializer)?;
    if value.trim().is_empty() {
        return Err(serde::de::Error::custom("name must contain text"));
    }
    Ok(value)
}

fn parse_web_url(value: &str) -> Result<url::Url, &'static str> {
    let message = "expected an absolute HTTP or HTTPS URL without credentials";
    let (_, tail) = value.split_once("://").ok_or(message)?;
    let authority = tail.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty()
        || authority.contains('@')
        || value.contains('\\')
        || value.chars().any(char::is_control)
        || value.trim() != value
    {
        return Err(message);
    }
    let url = url::Url::parse(value).map_err(|_| message)?;
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return Err(message);
    }
    Ok(url)
}

fn web_url<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    parse_web_url(&string(deserializer)?)
        .map(String::from)
        .map_err(serde::de::Error::custom)
}

fn public_origin<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let Some(value) = optional_string(deserializer)? else {
        return Ok(None);
    };
    let url = parse_web_url(&value).map_err(serde::de::Error::custom)?;
    let authority_and_path = value.split_once("://").unwrap().1;
    if authority_and_path
        .split_once('/')
        .is_some_and(|(_, path)| !path.is_empty())
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(serde::de::Error::custom(
            "publicOrigin must contain only the scheme, host, and optional port",
        ));
    }
    Ok(Some(url.origin().ascii_serialization()))
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Llms {
    #[serde(deserialize_with = "string")]
    pub header: String,
}

pub(crate) fn optional_string<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    match serde_yaml_ng::Value::deserialize(deserializer)? {
        serde_yaml_ng::Value::String(value) => Ok(Some(value)),
        serde_yaml_ng::Value::Null => Ok(None),
        _ => Err(serde::de::Error::custom("expected a string")),
    }
}

fn string<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    optional_string(deserializer)?
        .ok_or_else(|| serde::de::Error::custom("expected a string, not null"))
}

fn strings<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    Vec::<serde_yaml_ng::Value>::deserialize(deserializer)?
        .into_iter()
        .map(|value| match value {
            serde_yaml_ng::Value::String(value) => Ok(value),
            _ => Err(serde::de::Error::custom("expected a list of strings")),
        })
        .collect()
}

impl Config {
    pub fn ignores(&self) -> Result<GlobSet, String> {
        let mut builder = GlobSetBuilder::new();
        for pattern in &self.ignore {
            builder.add(
                GlobBuilder::new(pattern)
                    .literal_separator(true)
                    .build()
                    .map_err(|e| {
                        format!(".auxesia.yaml: invalid ignore pattern {pattern:?}: {e}")
                    })?,
            );
        }
        builder.build().map_err(|e| e.to_string())
    }
}

pub fn ignored(set: &GlobSet, path: &str) -> bool {
    set.is_match(path)
        || path
            .match_indices('/')
            .any(|(i, _)| set.is_match(&path[..i]))
}
