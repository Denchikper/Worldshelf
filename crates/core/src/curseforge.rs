use crate::{CurseForge, Mod, Passport};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{self, Read},
    path::Path,
    time::Duration,
};

const API_URL: &str = "https://api.curseforge.com/v1/fingerprints/432";
const MAX_JAR_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Deserialize)]
struct Response {
    data: Matches,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Matches {
    exact_matches: Vec<Match>,
}

#[derive(Deserialize)]
struct Match {
    file: CatalogFile,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogFile {
    id: u32,
    mod_id: u32,
    file_fingerprint: u32,
    hashes: Vec<FileHash>,
}

#[derive(Deserialize)]
struct FileHash {
    algo: u32,
    value: String,
}

fn fingerprint(bytes: &mut Vec<u8>) -> u32 {
    bytes.retain(|byte| !matches!(byte, b'\t' | b'\n' | b'\r' | b' '));
    let multiplier = 0x5bd1e995;
    let mut hash = 1 ^ bytes.len() as u32;
    let words = bytes.chunks_exact(4);
    let tail = words.remainder();
    for word in words {
        let mut word = u32::from_le_bytes(word.try_into().unwrap()).wrapping_mul(multiplier);
        word ^= word >> 24;
        hash = hash.wrapping_mul(multiplier) ^ word.wrapping_mul(multiplier);
    }
    if !tail.is_empty() {
        let mut word = [0; 4];
        word[..tail.len()].copy_from_slice(tail);
        hash ^= u32::from_le_bytes(word);
        hash = hash.wrapping_mul(multiplier);
    }
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(multiplier);
    hash ^ (hash >> 15)
}

fn file_fingerprint(root: &Path, path: &str) -> io::Result<u32> {
    let path = root.join(path).canonicalize()?;
    if !path.starts_with(root) || !path.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid archive file",
        ));
    }
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_JAR_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "JAR exceeds 128 MiB",
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_JAR_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_JAR_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "JAR exceeds 128 MiB",
        ));
    }
    Ok(fingerprint(&mut bytes))
}

fn confirm(item: &mut Mod, found: &CatalogFile) {
    if found
        .hashes
        .iter()
        .any(|hash| hash.algo == 1 && hash.value.eq_ignore_ascii_case(&item.sha1))
    {
        item.curseforge = Some(CurseForge {
            project: found.mod_id,
            file: found.id,
        });
    }
}

pub fn identify(passport: &mut Passport, staging: &Path, key: &str) -> Vec<String> {
    let Ok(root) = staging.canonicalize() else {
        return vec!["CurseForge: cannot open staging directory".into()];
    };
    let mut items: HashMap<u32, Vec<&mut Mod>> = HashMap::new();
    let mut warnings = Vec::new();
    for (field, entries) in [
        ("mods", &mut passport.mods),
        ("plugins", &mut passport.plugins),
    ] {
        if passport.edited.iter().any(|edited| edited == field) {
            continue;
        }
        for item in entries.iter_mut().filter(|item| item.curseforge.is_none()) {
            match file_fingerprint(&root, &item.file) {
                Ok(hash) => items.entry(hash).or_default().push(item),
                Err(error) => warnings.push(format!("CurseForge: {}: {error}", item.file)),
            }
        }
    }
    if items.is_empty() {
        return warnings;
    }
    let mut fingerprints: Vec<_> = items.keys().copied().collect();
    fingerprints.sort_unstable();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent("worldshelf/0.1")
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    for batch in fingerprints.chunks(100) {
        let response = agent
            .post(API_URL)
            .header("x-api-key", key)
            .send_json(json!({ "fingerprints": batch }))
            .and_then(|mut response| response.body_mut().read_json::<Response>());
        let Ok(response) = response else {
            // HTTP errors may contain request details, including the key.
            warnings.push("CurseForge: lookup unavailable. Check your API key and network.".into());
            break;
        };
        let requested: HashSet<_> = batch.iter().copied().collect();
        for found in response.data.exact_matches {
            if requested.contains(&found.file.file_fingerprint) {
                if let Some(matches) = items.get_mut(&found.file.file_fingerprint) {
                    for item in matches.iter_mut().filter(|item| item.curseforge.is_none()) {
                        confirm(item, &found.file);
                    }
                }
            }
        }
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curseforge_fingerprint_filters_whitespace() {
        assert_eq!(fingerprint(&mut b"he ll\to\r\n".to_vec()), 2788266382);
    }

    #[test]
    fn requires_sha1_even_for_exact_fingerprint_match() -> anyhow::Result<()> {
        let mut item: Mod = serde_json::from_value(json!({
            "file": "server/plugins/test.jar", "sha1": "abc", "sha512": ""
        }))?;
        let mut found = CatalogFile {
            id: 2,
            mod_id: 1,
            file_fingerprint: 0,
            hashes: vec![FileHash {
                algo: 2,
                value: "abc".into(),
            }],
        };
        confirm(&mut item, &found);
        assert!(item.curseforge.is_none());
        found.hashes.push(FileHash {
            algo: 1,
            value: "ABC".into(),
        });
        confirm(&mut item, &found);
        assert_eq!(
            item.curseforge,
            Some(CurseForge {
                project: 1,
                file: 2
            })
        );
        Ok(())
    }
}
