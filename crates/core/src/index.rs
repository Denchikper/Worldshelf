use crate::{Passport, Side};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OpenFlags};
use std::{
    fs::{self, File},
    io::{BufReader, ErrorKind},
    path::Path,
};

fn open(archive: &Path) -> Result<Connection> {
    let path = archive
        .canonicalize()
        .with_context(|| format!("Cannot open archive {}", archive.display()))?
        .join("index.sqlite");
    let db = Connection::open_with_flags(
        &path,
        OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .with_context(|| format!("Cannot open {}", path.display()))?;
    db.execute_batch(
        "PRAGMA foreign_keys = ON;
         CREATE TABLE IF NOT EXISTS servers (
             id TEXT PRIMARY KEY, slug TEXT UNIQUE, name TEXT, minecraft TEXT,
             loader TEXT, loader_version TEXT, java INTEGER, year_from INTEGER,
             year_to INTEGER, mods_count INTEGER, plugins_count INTEGER
         );
         CREATE TABLE IF NOT EXISTS mods (
             server_id TEXT REFERENCES servers(id) ON DELETE CASCADE,
             kind TEXT CHECK(kind IN ('mod', 'plugin')), file TEXT, name TEXT,
             version TEXT, side TEXT, sha512 TEXT, modrinth_project TEXT
         );
         CREATE INDEX IF NOT EXISTS mods_server_id ON mods(server_id);",
    )?;
    Ok(db)
}

pub(crate) fn remove(archive: &Path, slug: &str) -> Result<()> {
    open(archive)?.execute("DELETE FROM servers WHERE slug = ?1", [slug])?;
    Ok(())
}

pub fn upsert(archive: &Path, slug: &str, passport: &Passport) -> Result<()> {
    write_server(&mut open(archive)?, slug, passport)
}

fn write_server(db: &mut Connection, slug: &str, passport: &Passport) -> Result<()> {
    let tx = db.transaction()?;
    // Passports predating import may have only a name.
    let fallback_id = format!("slug:{slug}");
    let id = passport.id.as_deref().unwrap_or(&fallback_id);
    tx.execute(
        "DELETE FROM servers WHERE id = ?1 OR slug = ?2",
        params![id, slug],
    )?;
    tx.execute(
        "INSERT INTO servers (id, slug, name, minecraft, loader, loader_version, java,
                              year_from, year_to, mods_count, plugins_count)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            id,
            slug,
            passport.name,
            passport.minecraft,
            passport.loader.as_ref().map(|loader| &loader.kind),
            passport
                .loader
                .as_ref()
                .and_then(|loader| loader.version.as_ref()),
            passport.java,
            passport.years.as_ref().map(|years| years.from),
            passport.years.as_ref().map(|years| years.to),
            passport.mods.len() as i64,
            passport.plugins.len() as i64,
        ],
    )?;
    {
        let mut insert = tx.prepare(
            "INSERT INTO mods (server_id, kind, file, name, version, side, sha512, modrinth_project)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for (kind, items) in [("mod", &passport.mods), ("plugin", &passport.plugins)] {
            for item in items {
                let side = match item.side {
                    Some(Side::Client) => Some("client"),
                    Some(Side::Server) => Some("server"),
                    Some(Side::Both) => Some("both"),
                    None => None,
                };
                insert.execute(params![
                    id,
                    kind,
                    item.file,
                    item.name,
                    item.version,
                    side,
                    item.sha512,
                    item.modrinth.as_ref().map(|m| &m.project),
                ])?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn rebuild_index(archive: &Path) -> Result<Vec<String>> {
    match fs::remove_file(archive.join("index.sqlite")) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e).context("Cannot remove index.sqlite"),
    }
    let mut db = open(archive)?;
    let servers = match fs::read_dir(archive.join("servers")) {
        Ok(servers) => servers,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).context("Cannot list archived servers"),
    };
    let mut warnings = Vec::new();
    for entry in servers {
        let entry = entry?;
        let name = entry.file_name();
        let slug = name.to_string_lossy();
        if slug.starts_with('.') || !entry.file_type()?.is_dir() {
            continue;
        }
        let path = entry.path().join("server.json");
        let passport = File::open(&path)
            .map(BufReader::new)
            .map_err(anyhow::Error::from)
            .and_then(|file| Ok(serde_json::from_reader(file)?));
        match passport {
            Ok(passport) => write_server(&mut db, &slug, &passport)?,
            Err(e) => warnings.push(format!("Cannot read {}: {e:#}", path.display())),
        }
    }
    Ok(warnings)
}
