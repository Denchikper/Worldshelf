# План Worldshelf

## Решения
- Платформы: Windows и macOS.
- Стек: Tauri 2, React + TypeScript + Vite, SQLite (`rusqlite`, bundled) как индекс.
- Java: ищем установленную; если подходящей нет, предлагаем скачать Temurin в `runtimes/`.
- Импорт всегда копирует сервер в архив. Оригинал не трогаем. Архив служит единым местом, откуда сервер легко выгрузить на хостинг (полный экспорт).
- Моды хранятся в папке каждого сервера, без дедупликации.

## Структура репозитория
```
crates/core/   логика без UI: паспорт, сканер, импорт, экспорт, индекс
src-tauri/     тонкая обёртка: команды Tauri → core
ui/            React
docs/
assets/worldshelf-icon.png
```

## Архив на диске (портативный, рядом с программой)
```
archive/
  index.sqlite              удаляемый, пересобирается из папок
  .tmp/                     временная распаковка zip
  servers/<slug>/
    server.json             паспорт
    files.json              пути, размеры и SHA-256 файлов сервера
    server/                 jar, mods/, config/, world/ …
    client/                 клиентская часть
    screenshots/, cover.png
  runtimes/java-<N>/
runs/<slug>/                рабочие копии для запуска
```

## Паспорт `server.json`
```json
{
  "schema": 1,
  "id": "uuid",
  "name": "Ванильное лето",
  "minecraft": "1.20.1",
  "loader": { "kind": "fabric", "version": "0.15.7" },
  "java": 17,
  "years": { "from": 2021, "to": 2022 },
  "players": [{ "name": "Steve", "uuid": "…" }],
  "ending": "свободный текст",
  "mods": [{
    "file": "server/mods/sodium.jar",
    "id": "sodium", "name": "Sodium", "version": "0.5.3",
    "sha1": "…", "sha512": "…",
    "side": "client | server | both",
    "modrinth": { "project": "…", "version": "…" }
  }],
  "plugins": [{ "file": "server/plugins/Chunky.jar", "name": "Chunky", "version": "1.5.123",
                "sha1": "…", "sha512": "…", "side": "server" }],
  "edited": ["java"]
}
```
- Обязательно только `name`, остальные поля необязательны.
- `edited` — поля, исправленные вручную; повторный автоскан их не перезаписывает.
- Все пути относительные (от папки сервера), разделитель `/`.

## Автосбор
| Поле | Источник |
|---|---|
| Версия MC | `level.dat` → `Data.Version.Name`; запасные: `version.json` в server jar, имя jar |
| Загрузчик | Fabric/Quilt (launch-jar, `.fabric/`), Forge/NeoForge (`libraries/…`), Paper/Spigot (jar), иначе vanilla |
| Java | по версии MC: ≤1.16 → 8, 1.17 → 16, ≤1.20.4 → 17, дальше 21 |
| Моды | `mods/*.jar`: `fabric.mod.json`, `quilt.mod.json`, `META-INF/mods.toml`, `META-INF/neoforge.mods.toml`, `mcmod.info`; sha1 + sha512 |
| Сторона мода | Fabric `environment`, затем Modrinth |
| Плагины | `plugins/*.jar`: `plugin.yml` / `paper-plugin.yml`, всегда server; Modrinth тоже |
| Игроки | `usercache.json`, `whitelist.json`, `ops.json`, `world/playerdata` |
| Годы | `LastPlayed` в `level.dat`, даты в `logs/`, mtime |

Modrinth (`POST /v2/version_files` по sha512) — отдельный шаг. Без сети паспорт собирается из локальных данных.

## Этапы
1. Автосбор паспорта из папки (core, без сети и UI), с тестами на синтетических фикстурах.
2. Опознание модов через Modrinth (мок в тестах, офлайн не ломается).
3. Импорт папки/zip в архив: защита от zip-slip, хеши, оригинал не меняется. Пересборка SQLite из папок.
4. UI: полка, страница сервера, правка паспорта, заметки, скриншоты.
5. Запуск: поиск/скачивание Java, запрос согласия с EULA, запуск на копии мира в `runs/`.
6. Клиентская часть; полный экспорт (в т.ч. для хостинга) и чистый по белому списку с предпросмотром файлов.
7. Экспорт архива в папку: свободное место, лимит FAT32 4 ГБ, сверка хешей. Раздел README о резервной копии.

[Пошаговая проверка запуска на macOS и Windows](STAGE-5-TESTING.md)
