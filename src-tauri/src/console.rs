use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::{
    collections::VecDeque,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    process::Child,
    time::{Duration, Instant},
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Default, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    slug: String,
    pub running: bool,
    ready: bool,
    error: Option<String>,
    lines: VecDeque<String>,
    total_lines: u64,
    cpu: Option<f32>,
    memory: Option<u64>,
    uptime: u64,
    players: Option<u32>,
    max_players: Option<u32>,
    tps: Option<f32>,
    #[serde(skip)]
    last_tps: Option<Instant>,
    address: Option<String>,
}

pub struct Server {
    child: Child,
    log: File,
    pending: Vec<u8>,
    started: Instant,
    system: System,
    snapshot: Snapshot,
    tps_command: Option<&'static str>,
    last_query: Option<Instant>,
    stopping: bool,
    forced: bool,
}

impl Server {
    pub fn new(child: Child, log: File, slug: String, launcher: &str) -> Self {
        let launcher = launcher.to_ascii_lowercase();
        let tps_command = if matches!(launcher.as_str(), "run.sh" | "run.bat")
            || launcher.starts_with("forge-")
        {
            Some("forge tps")
        } else if launcher.starts_with("paper") || launcher.starts_with("spigot") {
            Some("tps")
        } else {
            None
        };
        Self {
            child,
            log,
            pending: Vec::new(),
            started: Instant::now(),
            system: System::new(),
            snapshot: Snapshot {
                slug,
                ..Snapshot::default()
            },
            tps_command,
            last_query: None,
            stopping: false,
            forced: false,
        }
    }

    pub fn send(&mut self, command: &str) -> Result<()> {
        ensure!(!self.stopping, "Сервер останавливается");
        ensure!(
            !command.trim().is_empty()
                && command.len() <= 2048
                && !command.chars().any(char::is_control),
            "Введите одну команду до 2048 байт"
        );
        let command = command.trim();
        writeln!(
            self.child.stdin.as_mut().context("Нет доступа к консоли")?,
            "{command}"
        )?;
        self.stopping = command.eq_ignore_ascii_case("stop");
        Ok(())
    }

    pub fn slug(&self) -> &str {
        &self.snapshot.slug
    }

    pub fn force_stop(&mut self) -> Result<()> {
        if self.child.try_wait()?.is_none() {
            self.child.kill()?;
            self.forced = true;
        }
        Ok(())
    }

    fn read_log(&mut self) -> Result<()> {
        // Keep polling bounded even when a mod floods stdout.
        const LIMIT: u64 = 256 * 1024;
        let size = self.log.metadata()?.len();
        if self.log.stream_position()? + LIMIT < size {
            self.log.seek(SeekFrom::Start(size - LIMIT))?;
            self.pending.clear();
            self.snapshot
                .push("… Пропущена часть вывода. Полный журнал в worldshelf.log".into());
        }
        (&mut self.log).take(LIMIT).read_to_end(&mut self.pending)?;
        let mut start = 0;
        for i in 0..self.pending.len() {
            let byte = self.pending[i];
            if byte == b'\n' {
                self.line(start, i);
                start = i + 1;
            }
        }
        if start < self.pending.len()
            && (!self.snapshot.running || self.pending.len() - start > 8192)
        {
            self.line(start, self.pending.len());
            start = self.pending.len();
        }
        self.pending.drain(..start);
        Ok(())
    }

    fn line(&mut self, start: usize, end: usize) {
        let line = String::from_utf8_lossy(&self.pending[start..end.min(start + 4096)]);
        let clean = strip_colors(line.trim_end());
        if !self.snapshot.ready && clean.contains("This server is running Paper") {
            self.tps_command = Some("tps");
        }
        self.snapshot.push(clean);
    }

    pub fn snapshot(&mut self) -> Result<Snapshot> {
        let status = self.child.try_wait()?;
        self.snapshot.running = status.is_none();
        self.snapshot.uptime = self.started.elapsed().as_secs();
        if let Err(error) = self.read_log() {
            self.snapshot.error = Some(format!("Не удалось прочитать журнал: {error}"));
        }
        if let Some(status) = status {
            if self.forced {
                self.snapshot.error =
                    Some("Процесс завершён принудительно. Проверьте рабочую копию мира.".into());
            } else if !status.success() {
                self.snapshot.error = Some(format!(
                    "Сервер завершился с ошибкой ({status}). Подробности в worldshelf.log"
                ));
            }
            return Ok(self.snapshot.clone());
        }
        let pid = Pid::from_u32(self.child.id());
        let sampled = self.system.process(pid).is_some();
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let process = self.system.process(pid);
        self.snapshot.memory = process.map(|p| p.memory());
        self.snapshot.cpu = process.filter(|_| sampled).map(|p| p.cpu_usage());

        if self
            .snapshot
            .last_tps
            .is_some_and(|t| t.elapsed() > Duration::from_secs(45))
        {
            self.snapshot.tps = None;
        }
        if self.snapshot.ready
            && !self.stopping
            && self
                .last_query
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(15))
        {
            let first = self.last_query.is_none();
            if first {
                let _ = self.send("list");
            }
            if let Some(command) = self.tps_command {
                if first || self.snapshot.last_tps.is_some() {
                    let _ = self.send(command);
                }
            }
            self.last_query = Some(Instant::now());
        }
        Ok(self.snapshot.clone())
    }
}

fn strip_colors(line: &str) -> String {
    let mut chars = line.chars();
    let mut clean = String::new();
    while let Some(c) = chars.next() {
        match c {
            '§' => {
                chars.next();
            }
            '\x1b' => {
                chars.by_ref().find(|&c| c == 'm');
            }
            _ => clean.push(c),
        }
    }
    clean
}

impl Snapshot {
    fn push(&mut self, line: String) {
        // Chat can contain arbitrary strings resembling a TPS response.
        let msg = line.split_once("]: ").map_or(line.as_str(), |(_, msg)| msg);
        if msg.starts_with("Done (") && msg.contains("For help") {
            self.ready = true;
            self.players = Some(0);
        } else if let Some(address) = msg.strip_prefix("Starting Minecraft server on ") {
            self.address = Some(address.to_owned());
        } else if let Some(list) = msg.strip_prefix("There are ") {
            if let Some((now, rest)) = list.split_once(" of a max of ") {
                self.players = now.parse().ok();
                self.max_players = rest.split_whitespace().next().and_then(|n| n.parse().ok());
            }
        } else if msg.ends_with(" joined the game") && !msg.starts_with('<') {
            self.players = self.players.map(|n| n.saturating_add(1));
        } else if msg.ends_with(" left the game") && !msg.starts_with('<') {
            self.players = self.players.map(|n| n.saturating_sub(1));
        }
        let value = if msg.starts_with("Overall") {
            msg.split_once("Mean TPS: ").map(|(_, v)| v)
        } else if msg.starts_with("TPS from last ") {
            msg.split_once(": ").map(|(_, v)| v)
        } else {
            None
        };
        if let Some(v) = value {
            self.tps = v
                .trim_start_matches('*')
                .split(", ")
                .next()
                .and_then(|n| n.trim().replace(',', ".").parse::<f32>().ok())
                .filter(|n| n.is_finite() && *n >= 0.0);
            if self.tps.is_some() {
                self.last_tps = Some(Instant::now());
            }
        }
        if self.lines.len() == 200 {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
        self.total_lines += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_overall_tps_and_tracks_players() {
        let mut stats = Snapshot::default();
        for msg in [
            "Starting Minecraft server on 127.0.0.1:25569",
            "Done (4.100s)! For help, type \"help\"",
            "There are 1 of a max of 20 players online: Alex",
            "Alex left the game",
            "Mira joined the game",
            "Dim minecraft:overworld: Mean tick time: 5 ms. Mean TPS: 20",
            "<Alex> Overall: Mean TPS: 1",
        ] {
            stats.push(format!(
                "[21:00:00] [Server thread/INFO] [minecraft/DedicatedServer]: {msg}"
            ));
        }
        assert!(stats.ready);
        assert_eq!(stats.address.as_deref(), Some("127.0.0.1:25569"));
        assert_eq!((stats.players, stats.max_players), (Some(1), Some(20)));
        assert_eq!(stats.tps, None);
        stats.push(strip_colors(
            "Overall: Mean tick time: 54 ms. Mean TPS: §a18,50",
        ));
        assert_eq!(stats.tps, Some(18.5));
        stats.push(strip_colors(
            "TPS from last 1m, 5m, 15m: \x1b[32m*20.0\x1b[m, 19.9, 19.9",
        ));
        assert_eq!(stats.tps, Some(20.0));
    }

    #[test]
    fn console_retains_only_recent_lines() {
        let mut stats = Snapshot::default();
        for n in 0..210 {
            stats.push(n.to_string());
        }
        assert_eq!(stats.lines.len(), 200);
        assert_eq!(stats.lines[0], "10");
        assert_eq!(stats.total_lines, 210);
    }
}
