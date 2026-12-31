# Разработка SC Client 0.4

Для сборки нужны Windows x64, Rust MSVC, Microsoft C++ Build Tools, Windows SDK, Node.js и Microsoft Edge WebView2 Runtime. [Требования Tauri](https://v2.tauri.app/start/prerequisites/)

## Сборка

```powershell
npm.cmd --prefix ui ci
npm.cmd --prefix ui run build
cargo build --manifest-path src-tauri/Cargo.toml --release --locked
& .\src-tauri\target\release\sc-client-offline-preview.exe
```

Переносимая сборка хранит настройки в локальном каталоге приложения, а данные сеанса в диспетчере учётных данных Windows. Используйте локальный `oauth.env` или настройте регистрацию приложения в интерфейсе. В демонстрационном режиме и автоматических проверках используются синтетические данные.

## Проверки

```powershell
npm.cmd --prefix ui run check
npm.cmd --prefix ui run build
npm.cmd --prefix ui test
cargo fmt --all -- --check
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --workspace --all-features --locked
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
```

Браузерные проверки используют локальный Chrome или Edge. Другой исполняемый файл Chromium можно указать в `SC_PREVIEW_BROWSER`.

Версия 0.4.0 публикуется для ручного тестирования как переносимый EXE. Инструкции для подписанных установщиков доступны в исходниках прежнего стабильного выпуска. [Документация v0.3.1](https://github.com/l0nca/sc-client-fork-for-windows/blob/v0.3.1/DEVELOPMENT.md#signed-windows-x64-releases)
