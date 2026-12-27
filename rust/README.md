# Scyrox Hub — Rust

Компактная Windows x64 версия Scyrox Hub на Rust. Использует установленный в Windows Microsoft Edge WebView2 Runtime вместо встроенного Electron/Chromium. Официальный интерфейс Scyrox S-center загружается с https://scyrox.net/.

## Скачать
[Последняя Rust-сборка](https://github.com/goggi22/scyrox-hub/releases/tag/rust-v1.0.0) · [Оригинальная Electron-версия](https://github.com/goggi22/scyrox-hub/releases/tag/v1.0.0)

Распакуйте ZIP и запустите `Scyrox Hub.exe`. Требуется Windows 10/11 x64 и WebView2 Runtime. Интернет нужен для загрузки веб-конфигуратора. Установка Node.js/Electron не требуется. При медленной загрузке отображается статус и кнопка повторной попытки.

## Возможности
- Rust + Tao + Wry, нативная работа с HID через hidapi и совместимый WebHID-мост.
- Выбор подключённой мыши или 8K-донгла; автоматический выбор единственного ожидаемого конфиг-интерфейса.
- Разрешения хранятся локально в отдельном профиле. Доступ ограничен доверенными HTTPS-доменами Scyrox и точными HID-фильтрами производителя/продукта; стандартные мышь, клавиатура и FIDO не открываются мостом.
- Сохранение геометрии окна и масштаба, один экземпляр, внешние ссылки в системном браузере.
- Перенос ранее разрешённых устройств из оригинальной обёртки для конфигурационных интерфейсов FF02/report 8.

## Горячие клавиши
- Ctrl+= / Ctrl+- / Ctrl+0 — масштаб.
- F11 — полноэкранный режим.
- Ctrl+R / Ctrl+Shift+R — перезагрузка / без кэша.
- Ctrl+Shift+D — сброс разрешений Rust-версии.
- F12 — DevTools.

## Сборка
Нужны Rust stable с целевой платформой x86_64-pc-windows-msvc, MSVC Build Tools и Windows SDK.

```powershell
cd rust
cargo +stable-x86_64-pc-windows-msvc build --release --locked
cargo +stable-x86_64-pc-windows-msvc test --locked
node test-bridge.js
```

Готовый EXE: `target/release/scyrox-hub-rust.exe`. Node.js используется только для запуска необязательного синтетического теста JS-моста, не при работе программы.

## Проверки и ограничения
Проверены загрузка официального SPA в обычном профиле, выбор устройства, синтетические WebHID input/output/feature report и дескриптор реального Scyrox 8K-донгла (FF02, report ID 8, 16 байт). Изменение DPI, polling rate и обновление прошивки на реальном устройстве отдельно не тестировались. Если нужна гарантированная совместимость для прошивки, используйте оригинальную Electron-версию.
