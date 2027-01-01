use anyhow::{bail, Result};
use std::{cell::RefCell, collections::HashMap};
use worldshelf_core::{
    modrinth::{identify, ModrinthApi, ProjectInfo, VersionInfo},
    Mod, Modrinth, Passport, Side,
};

#[derive(Default)]
struct FakeApi {
    versions: RefCell<HashMap<String, VersionInfo>>,
    projects: RefCell<Vec<ProjectInfo>>,
    hash_calls: RefCell<Vec<Vec<String>>>,
    project_calls: RefCell<Vec<Vec<String>>>,
    fail_versions: bool,
    fail_projects: bool,
}

impl ModrinthApi for FakeApi {
    fn versions_by_sha512(&self, hashes: &[String]) -> Result<HashMap<String, VersionInfo>> {
        self.hash_calls.borrow_mut().push(hashes.to_vec());
        if self.fail_versions {
            bail!("version lookup failed");
        }
        let mut versions = self.versions.borrow_mut();
        Ok(hashes
            .iter()
            .filter_map(|hash| Some((hash.clone(), versions.remove(hash)?)))
            .collect())
    }

    fn projects(&self, ids: &[String]) -> Result<Vec<ProjectInfo>> {
        self.project_calls.borrow_mut().push(ids.to_vec());
        if self.fail_projects {
            bail!("project lookup failed");
        }
        Ok(self.projects.take())
    }
}

impl FakeApi {
    fn add_match(&mut self, hash: &str, client_side: &str, server_side: &str) {
        let project_id = format!("project-{hash}");
        self.versions.get_mut().insert(
            hash.into(),
            VersionInfo {
                id: format!("version-{hash}"),
                project_id: project_id.clone(),
                version_number: "1.2.3".into(),
            },
        );
        self.projects.get_mut().push(ProjectInfo {
            id: project_id,
            title: format!("Title {hash}"),
            client_side: client_side.into(),
            server_side: server_side.into(),
        });
    }
}

fn passport_with_mods(hashes: &[&str]) -> Passport {
    Passport {
        mods: hashes
            .iter()
            .map(|&hash| Mod {
                file: format!("mods/{hash}.jar"),
                id: None,
                name: None,
                version: None,
                sha1: "unused".into(),
                sha512: hash.into(),
                side: None,
                modrinth: None,
                curseforge: None,
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn matches_fill_metadata_and_map_sides_in_batches() {
    let mut passport = passport_with_mods(&["a", "b", "c", "a"]);
    let mut api = FakeApi::default();
    api.add_match("a", "required", "unsupported");
    api.add_match("b", "unsupported", "optional");
    api.add_match("c", "optional", "unknown");

    assert!(identify(&mut passport, &api).is_empty());

    assert_eq!(*api.hash_calls.borrow(), [vec!["a", "b", "c"]]);
    assert_eq!(
        *api.project_calls.borrow(),
        [vec!["project-a", "project-b", "project-c"]]
    );
    for (item, side) in
        passport
            .mods
            .iter()
            .zip([Side::Client, Side::Server, Side::Both, Side::Client])
    {
        assert_eq!(
            item.modrinth,
            Some(Modrinth {
                project: format!("project-{}", item.sha512),
                version: format!("version-{}", item.sha512),
            })
        );
        assert_eq!(item.name, Some(format!("Title {}", item.sha512)));
        assert_eq!(item.version.as_deref(), Some("1.2.3"));
        assert_eq!(item.side, Some(side));
    }
}

#[test]
fn preserves_local_name_version_and_side() {
    let mut passport = passport_with_mods(&["a"]);
    passport.mods[0].name = Some("Local title".into());
    passport.mods[0].version = Some("2.0".into());
    passport.mods[0].side = Some(Side::Server);
    let mut api = FakeApi::default();
    api.add_match("a", "required", "unsupported");

    assert!(identify(&mut passport, &api).is_empty());

    let item = &passport.mods[0];
    assert!(item.modrinth.is_some());
    assert_eq!(item.name.as_deref(), Some("Local title"));
    assert_eq!(item.version.as_deref(), Some("2.0"));
    assert_eq!(item.side, Some(Side::Server));
}

#[test]
fn edited_mods_are_unchanged_and_skip_lookup() {
    let mut passport = passport_with_mods(&["a"]);
    passport.edited.push("mods".into());
    let before = passport.clone();
    let mut api = FakeApi::default();
    api.add_match("a", "required", "required");

    assert!(identify(&mut passport, &api).is_empty());

    assert_eq!(passport, before);
    assert!(api.hash_calls.borrow().is_empty());
    assert!(api.project_calls.borrow().is_empty());
}

#[test]
fn only_unidentified_hashes_are_queried_on_later_runs() {
    let mut passport = passport_with_mods(&["a"]);
    let mut api = FakeApi::default();
    api.add_match("a", "required", "required");
    api.add_match("b", "required", "required");

    assert!(identify(&mut passport, &api).is_empty());
    let first_mod = passport.mods[0].clone();
    passport.mods.extend(passport_with_mods(&["b"]).mods);
    assert!(identify(&mut passport, &api).is_empty());
    assert!(identify(&mut passport, &api).is_empty());

    assert_eq!(passport.mods[0], first_mod);
    assert!(passport.mods[1].modrinth.is_some());
    assert_eq!(*api.hash_calls.borrow(), [vec!["a"], vec!["b"]]);
    assert_eq!(
        *api.project_calls.borrow(),
        [vec!["project-a"], vec!["project-b"]]
    );
}

#[test]
fn version_lookup_failure_warns_and_leaves_passport_unchanged() {
    let mut passport = passport_with_mods(&["a"]);
    let before = passport.clone();
    let api = FakeApi {
        fail_versions: true,
        ..Default::default()
    };

    assert_eq!(
        identify(&mut passport, &api),
        ["Modrinth unavailable: version lookup failed"]
    );
    assert_eq!(passport, before);
    assert!(api.project_calls.borrow().is_empty());
}

#[test]
fn unknown_hash_is_unchanged_without_warnings() {
    let mut passport = passport_with_mods(&["unknown"]);
    let before = passport.clone();
    let api = FakeApi::default();

    assert!(identify(&mut passport, &api).is_empty());

    assert_eq!(passport, before);
    assert_eq!(*api.hash_calls.borrow(), [vec!["unknown"]]);
    assert!(api.project_calls.borrow().is_empty());
}

#[test]
fn project_lookup_failure_warns_and_keeps_version_match() {
    let mut passport = passport_with_mods(&["a"]);
    let mut api = FakeApi {
        fail_projects: true,
        ..Default::default()
    };
    api.add_match("a", "required", "required");

    assert_eq!(
        identify(&mut passport, &api),
        ["Modrinth unavailable: could not fetch projects: project lookup failed"]
    );
    let mut expected = passport_with_mods(&["a"]);
    expected.mods[0].version = Some("1.2.3".into());
    expected.mods[0].modrinth = Some(Modrinth {
        project: "project-a".into(),
        version: "version-a".into(),
    });
    assert_eq!(passport, expected);
}

#[test]
fn plugins_are_identified_and_respect_edited() {
    let mut api = FakeApi::default();
    api.add_match("plug", "unsupported", "required");
    let mut passport = passport_with_mods(&[]);
    passport.plugins = passport_with_mods(&["plug"]).mods;
    passport.plugins[0].side = Some(Side::Server);
    assert!(identify(&mut passport, &api).is_empty());
    let plugin = &passport.plugins[0];
    assert_eq!(plugin.name.as_deref(), Some("Title plug"));
    assert_eq!(plugin.side, Some(Side::Server));
    assert!(plugin.modrinth.is_some());

    let mut passport = passport_with_mods(&[]);
    passport.plugins = passport_with_mods(&["plug"]).mods;
    passport.edited = vec!["plugins".into()];
    identify(&mut passport, &FakeApi::default());
    assert!(passport.plugins[0].modrinth.is_none());
}
