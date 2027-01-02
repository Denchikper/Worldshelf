use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Catalog {
    Hangar,
    Modrinth,
}

#[derive(Serialize)]
pub struct Project {
    pub name: String,
    pub url: String,
}

#[derive(Deserialize)]
struct Hangar {
    result: Vec<HangarProject>,
}

#[derive(Deserialize)]
struct HangarProject {
    name: String,
    namespace: Namespace,
}

#[derive(Deserialize)]
struct Namespace {
    owner: String,
    slug: String,
}

#[derive(Deserialize)]
struct Modrinth {
    hits: Vec<ModrinthProject>,
}

#[derive(Deserialize)]
struct ModrinthProject {
    project_id: String,
    title: String,
}

fn path_segment(value: &str) -> String {
    use std::fmt::Write;
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

pub fn search(catalog: Catalog, name: &str) -> Result<Vec<Project>> {
    let name = name.trim();
    ensure!(
        !name.is_empty() && name.len() <= 256,
        "Недопустимое имя плагина"
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent("worldshelf/0.1")
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .into();
    Ok(match catalog {
        Catalog::Hangar => {
            let response: Hangar = agent
                .get("https://hangar.papermc.io/api/v1/projects")
                .query("query", name)
                .query("limit", "5")
                .call()?
                .body_mut()
                .read_json()?;
            response
                .result
                .into_iter()
                .take(5)
                .map(|p| Project {
                    name: p.name,
                    url: format!(
                        "https://hangar.papermc.io/{}/{}",
                        path_segment(&p.namespace.owner),
                        path_segment(&p.namespace.slug)
                    ),
                })
                .collect()
        }
        Catalog::Modrinth => {
            let response: Modrinth = agent
                .get("https://api.modrinth.com/v2/search")
                .query("query", name)
                .query("facets", r#"[["project_type:plugin"]]"#)
                .query("limit", "5")
                .call()?
                .body_mut()
                .read_json()?;
            response
                .hits
                .into_iter()
                .take(5)
                .map(|p| Project {
                    name: p.title,
                    url: format!(
                        "https://modrinth.com/project/{}",
                        path_segment(&p.project_id)
                    ),
                })
                .collect()
        }
    })
}

#[test]
fn encodes_reserved_search_characters() {
    assert_eq!(path_segment("A/B #?"), "A%2FB%20%23%3F");
}
