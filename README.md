# Worldshelf

Локальный архив серверов Minecraft для macOS и Windows. При импорте Worldshelf копирует папку или содержимое ZIP в архив. Оригинал остаётся на месте.

## Запуск интерфейса для разработки

Понадобятся Rust, Node.js с npm и системные зависимости [Tauri 2](https://v2.tauri.app/start/prerequisites/). Из корня проекта в первом терминале запустите Vite.

```sh
npm ci --prefix ui
npm run dev --prefix ui
```

Во втором терминале из корня проекта запустите приложение.

```sh
cargo run --manifest-path src-tauri/Cargo.toml
```

Интерфейс работает в окне Tauri. Страница Vite в обычном браузере не имеет доступа к архиву.

По умолчанию программа ищет папку `archive` рядом с исполняемым файлом. Чтобы работать с отдельным архивом, перед запуском укажите абсолютный путь в переменной окружения `WORLDSHELF_ARCHIVE`. Для разработки выбирайте папку вне `target`, чтобы сохранить данные при очистке сборки.

## Командная строка

```sh
cargo run -p worldshelf-core --bin worldshelf -- scan ./server
cargo run -p worldshelf-core --bin worldshelf -- import ./server ./archive --name "Снежный сезон"
cargo run -p worldshelf-core --bin worldshelf -- reindex ./archive
```

Для опознания модов и плагинов по хешам добавьте `--modrinth` к `scan` или `import`. Без этого флага команды работают локально.
