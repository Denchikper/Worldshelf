use crate::{Mod, Modrinth, Passport, Side};
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::json;
use std::{collections::HashMap, time::Duration};

const API_URL: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Deserialize)]
pub struct VersionInfo {
    pub id: String,
    pub project_id: String,
    pub version_number: String,
}

#[derive(Debug, Deserialize)]
pub struct ProjectInfo {
    pub id: String,
    pub title: String,
    pub client_side: String,
    pub server_side: String,
}

impl ProjectInfo {
    fn side(&self) -> Side {
        match (self.client_side.as_str(), self.server_side.as_str()) {
            (_, "unsupported") => Side::Client,
            ("unsupported", _) => Side::Server,
            _ => Side::Both,
        }
    }
}

pub trait ModrinthApi {
    fn versions_by_sha512(&self, hashes: &[String]) -> Result<HashMap<String, VersionInfo>>;
    fn projects(&self, ids: &[String]) -> Result<Vec<ProjectInfo>>;
}

pub struct HttpModrinth {
    agent: ureq::Agent,
}

impl Default for HttpModrinth {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .user_agent("worldshelf/0.1")
            .timeout_global(Some(Duration::from_secs(15)))
            .build();
        Self {
            agent: config.into(),
        }
    }
}

impl ModrinthApi for HttpModrinth {
    fn versions_by_sha512(&self, hashes: &[String]) -> Result<HashMap<String, VersionInfo>> {
        self.agent
            .post(format!("{API_URL}/version_files"))
            .send_json(json!({ "hashes": hashes, "algorithm": "sha512" }))?
            .body_mut()
            .read_json()
            .context("reading version metadata")
    }

    fn projects(&self, ids: &[String]) -> Result<Vec<ProjectInfo>> {
        self.agent
            .get(format!("{API_URL}/projects"))
            .query("ids", serde_json::to_string(ids)?)
            .call()?
            .body_mut()
            .read_json()
            .context("reading project metadata")
    }
}

pub fn identify(passport: &mut Passport, api: &dyn ModrinthApi) -> Vec<String> {
    let edited = |field: &str| passport.edited.iter().any(|f| f == field);
    let (skip_mods, skip_plugins) = (edited("mods"), edited("plugins"));
    let mut items: Vec<&mut Mod> = Vec::new();
    if !skip_mods {
        items.extend(passport.mods.iter_mut());
    }
    if !skip_plugins {
        items.extend(passport.plugins.iter_mut());
    }
    items.retain(|item| item.modrinth.is_none());

    let mut hashes: Vec<_> = items.iter().map(|item| item.sha512.clone()).collect();
    if hashes.is_empty() {
        return vec![];
    }
    hashes.sort_unstable();
    hashes.dedup();
    let versions = match api.versions_by_sha512(&hashes) {
        Ok(versions) => versions,
        Err(e) => return vec![format!("Modrinth unavailable: {e:#}")],
    };

    let mut ids: Vec<_> = hashes
        .iter()
        .filter_map(|hash| versions.get(hash))
        .map(|version| version.project_id.clone())
        .collect();
    if ids.is_empty() {
        return vec![];
    }
    ids.sort_unstable();
    ids.dedup();
    let mut warnings = Vec::new();
    let projects: HashMap<_, _> = match api.projects(&ids) {
        Ok(projects) => projects.into_iter().map(|p| (p.id.clone(), p)).collect(),
        Err(e) => {
            warnings.push(format!(
                "Modrinth unavailable: could not fetch projects: {e:#}"
            ));
            HashMap::new()
        }
    };

    for item in items {
        let Some(version) = versions.get(&item.sha512) else {
            continue;
        };
        item.modrinth = Some(Modrinth {
            project: version.project_id.clone(),
            version: version.id.clone(),
        });
        item.version
            .get_or_insert_with(|| version.version_number.clone());
        if let Some(project) = projects.get(&version.project_id) {
            item.name.get_or_insert_with(|| project.title.clone());
            item.side.get_or_insert_with(|| project.side());
        }
    }
    warnings
}
