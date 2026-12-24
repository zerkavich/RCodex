<p align="center">
  <img src="docs/images/banner.png" alt="RCodex — Native Windows desktop for Codex CLI" width="100%">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-GPUI-F6B8D0?style=flat-square&amp;logo=rust&amp;logoColor=white" alt="Rust + GPUI">
  <img src="https://img.shields.io/badge/Platform-Windows%20x64-60A5FA?style=flat-square&amp;logo=windows&amp;logoColor=white" alt="Windows x64">
  <img src="https://img.shields.io/badge/Idle%20RAM-62.59%20MiB-4ADE80?style=flat-square" alt="62.59 MiB Idle RAM">
  <img src="https://img.shields.io/badge/Single--Instance-Win32%20FFI-FBBF24?style=flat-square" alt="Single-Instance Win32 FFI">
</p>

<p align="center">
  <a href="#почему-rcodex">Сравнение с оригиналом</a> ·
  <a href="#hud-контекста-и-расходов">HUD</a> ·
  <a href="#windows-daily-driver">Daily-driver</a> ·
  <a href="#потребление-памяти">RAM</a> ·
  <a href="#архитектура">Архитектура</a> ·
  <a href="#сборка-из-исходников">Сборка</a> ·
  <a href="docs/USER_GUIDE.md">Гайд</a>
</p>

> **RCodex** — независимый нативный Windows-клиент для [Codex CLI](https://github.com/openai/codex) на **Rust + GPUI**, основанный на [zackmsa777-a11y/codex-rust](https://github.com/zackmsa777-a11y/codex-rust) с глубокими доработками под ежедневную работу: **HUD контекста и стоимости**, **single-instance + передача папки**, **глобальный хоткей вызова**, **автозапуск в трей**, **пункт «Открыть в RCodex» в Проводнике**, **умный авторетрай ошибок прокси** и новая прозрачная иконка `#F6B8D0`.
>
> *English TL;DR:* Native Rust/GPUI Windows desktop for local Codex CLI with live context/cost HUD, Win32 single-instance forwarding, global hotkey (`Alt+Shift+C`), `--minimized` tray autostart, Explorer context menu (`HKCU`), native WinRT toasts, ConPTY terminal, WebView2 tabs, and smart transient proxy retry.

<p align="center">
  <img src="docs/images/hud-pinned.png" alt="Актуальный интерфейс RCodex: русский UI, HUD контекста и стоимости, композер с кольцом и профилем" width="100%">
</p>

---

## Почему RCodex

Официальный десктопный клиент построен на веб-стеке (Electron / WebView). **RCodex** рендерит интерфейс нативно через **Rust + GPUI** с прямым Win32 / COM FFI (без лишних крейтов и фоновых веб-процессов для самого UI).

<p align="center">
  <img src="docs/images/compare-ui.png" alt="Сравнение шапки и сайдбара RCodex vs официальный Codex Desktop" width="100%">
</p>

| Возможность | RCodex (Rust + GPUI) | Оригинальный Codex Desktop (Electron / WebView) |
| --- | --- | --- |
| **Рендеринг UI** | Нативный GPU-рендер (**GPUI**) | Chromium / WebView |
| **Память в простое (десктоп)** | **62.59 MiB** working set (**35.74 MiB** private) | Зависит от окружения, типично выше из-за Chromium |
| **Веб-вкладки** | WebView2 создаётся только при открытии вкладки | Постоянно внутри общего веб-движка |
| **HUD контекста и расходов** | Встроенное кольцо, pin-карточка, кэш/прокси, разбивка по моделям | Нет нативного cost/cache HUD |
| **Single-instance + папка** | Win32 Mutex `Local\RCodex.SingleInstance` + `WM_COPYDATA` | Зависит от обёртки |
| **Глобальный хоткей** | `RegisterHotKey` (`Alt+Shift+C` по умолчанию), смена пресета в Настройках | Нет |
| **Трей и автозапуск** | `--minimized`, нативное тёмное меню трея, `HKCU` автозапуск (выкл. по умолчанию) | Базовое поведение |
| **«Открыть в RCodex» в Проводнике** | `HKCU\Software\Classes\Directory\...\shell\RCodex` без прав админа | Нет |
| **Уведомления и панель задач** | WinRT Toast, `ITaskbarList3` оверлей-бейджи с плавным fade | Стандартные |
| **Умный ретрай ошибок прокси** | 1 мягкий автоповтор (`2.5 с`, `Esc` — отмена) для `409/429/502/503/504` + кнопка **«Повторить»** | Ручной повтор |
| **Терминал** | Встроенный ConPTY с поиском | Встроенный |
| **Язык интерфейса** | Русский и английский | Преимущественно английский |

*Примечание:* проект независимый; OpenAI и Rust Project не поддерживают этот клиент. Все скриншоты используют синтетические демонстрационные данные.

---

## HUD контекста и расходов

Компактное кольцо контекста рядом с композером раскрывается в закрепляемую карточку (**pin**) с:
- текущим заполнением окна контекста и статусом кэша (сессия / день) и прокси;
- суммарными расходами за сегодня и за сессию, количеством запросов и дней;
- цветной шкалой по моделям с подробным hover-подсказом (запросы, сумма, доля).

| Кольцо в композере | Закреплённый HUD | Hover по сегменту модели |
| :---: | :---: | :---: |
| ![Кольцо контекста](docs/images/hud-ring.png) | ![Закреплённый HUD](docs/images/hud-pinned.png) | ![Hover по сегменту](docs/images/hud-segment-hover.png) |

## Профили Megabuild и выбор рассуждений

Быстрое переключение профилей (`Daily` / `Broke` / `Work`), режима прокси и языка интерфейса прямо из меню аккаунта, а также плавный слайдер глубины рассуждений и выбора модели рядом с композером.

| Меню аккаунта и Megabuild | Слайдер рассуждений | Выбор модели |
| :---: | :---: | :---: |
| ![Меню Megabuild](docs/images/account-megabuild.png) | ![Слайдер рассуждений](docs/images/reasoning-picker.png) | ![Выбор модели](docs/images/reasoning-models.png) |

---

## Windows daily-driver

Все системные интеграции реализованы через **прямой Win32 FFI** без добавления новых зависимостей в `Cargo.toml` и без прав администратора:

- **Single-instance и передача аргументов** — именованный mutex `Local\RCodex.SingleInstance`. При повторном запуске второе окно не открывается: путь папки передаётся через `WM_COPYDATA` на скрытое `HWND_MESSAGE`-окно `RCodexTrayHost`, существующее окно разворачивается (`AllowSetForegroundWindow` + `SetForegroundWindow`) и открывает новый чат в нужной папке.
- **Глобальный хоткей вызова** — системный `RegisterHotKey` (`Alt+Shift+C` по умолчанию, пресеты в Настройках: `Alt+Shift+C`, `Ctrl+Shift+Space`, `Ctrl+Alt+C`, `Alt+Space`). Если окно не в фокусе — поднимает его и фокусирует композер; если уже в фокусе — прячет в трей (или сворачивает).
- **Тихий автозапуск `--minimized`** — старт сразу в системном трее без мигания основным окном (иконка, хоткей и уведомления активны).
- **Контекстное меню Проводника (`HKCU`)** — оба переключателя в Настройках выключены по умолчанию:
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\RCodex` → `"<path>\RCodex.exe" --minimized`
  - `HKCU\Software\Classes\Directory\shell\RCodex` и `Directory\Background\shell\RCodex` → `"<path>\RCodex.exe" "%V"`
- **Умный ретрай ошибок прокси** — на баннере ошибки хода есть кнопка **«Повторить»** (отправляет `last_failed_draft` без ручного копирования). Для транзиентных ошибок (`409 Conflict` / `session_initialization_in_progress`, `429`, `502`, `503`, `504`) выполняется один мягкий автоповтор через `2.5 с` с отменой по `Esc`.

---

## Рабочее пространство

- **Чат** — ветвление/редактирование промптов, планы, очередь задач, вложения, подтверждения команд и вопросов.
- **Код** — дерево файлов, предпросмотр Markdown, встроенный терминал ConPTY с поиском, side-by-side Git diff.
- **Браузер** — вкладки WebView2 рядом с чатом, поиск по странице, аннотации, перенос выделения в черновик.

| Git review (side-by-side diff) | Поиск во встроенном ConPTY-терминале |
| :---: | :---: |
| ![Side-by-side diff](docs/images/review.png) | ![Поиск в терминале](docs/images/terminal.png) |

---

## Потребление памяти

Релизная сборка Windows x64, **30 замеров** с интервалом 1 с, вход выполнен, окно в простое без активного хода и без процессов WebView2. Значения в **MiB** ([сырые данные и методика](docs/checks/README.md#memory)).

<p align="center">
  <img src="docs/images/ram-comparison.png" alt="Потребление памяти RCodex в простое" width="100%">
</p>

| Область | Медиана working set | Диапазон working set | Медиана private bytes |
| --- | ---: | ---: | ---: |
| Только десктоп (RCodex) | **62.59 MiB** | 62.14–62.82 MiB | **35.74 MiB** |
| Дерево процессов (вкл. Codex CLI) | **140.87 MiB** | 140.41–141.09 MiB | **71.52 MiB** |

Повторить замер локально:

```powershell
Set-Location D:\CodexRust
.\measure-ram.ps1 -Samples 30 -IntervalMs 1000 -OutputPath .\work\memory.json
```

---

## Архитектура

```mermaid
flowchart LR
  User["Пользователь Windows"] -->|"Alt+Shift+C / Трей / Проводник"| Host["Win32 TrayHost (HWND_MESSAGE)"]
  Host -->|"WM_COPYDATA / WM_HOTKEY"| UI["RCodex UI (Rust + GPUI)"]
  UI -->|"JSON-RPC stdio"| CLI["Codex CLI app-server"]
  CLI -->|"Auto-retry 409/429/502/503/504"| Proxy["API / Прокси"]
  UI -->|"On-demand"| Web["WebView2 Tabs"]
  UI -->|"ConPTY"| Term["Встроенный терминал"]
  UI -->|"WinRT / ITaskbarList3"| OS["Toast & Taskbar Overlay"]
```

---

## Сборка из исходников

Требования: Windows x64, PowerShell 5.1/7+, Git, stable Rust MSVC toolchain, Windows SDK и Visual Studio C++ Build Tools.

```powershell
git clone https://github.com/zerkavich/RCodex.git D:\CodexRust
Set-Location D:\CodexRust
.\build.ps1 -Offline   # или .\build.ps1 для первой загрузки зависимостей
.\check.ps1            # проверка подключения к локальному Codex CLI
```

Полезные флаги запуска `RCodex.exe`:
- `RCodex.exe` — обычный запуск (или активация уже запущенного окна).
- `RCodex.exe --minimized` — тихий старт сразу в системный трей.
- `RCodex.exe "D:\path\to\project"` — открыть/переключить новый чат в указанной папке.
- `RCodex.exe --diagnose` — быстрая диагностика подключения без отправки промптов.

---

## Тесты

- `cargo check --offline --locked --message-format=short` — **0 warnings**.
- Целевые unit-тесты (CLI-парсинг `--minimized`/папки, генерация команд реестра, парсинг глобального хоткея, детектор транзиентных ошибок `409/429/502/503/504` и лимит ретраев, настройки трея) — **5/5 PASS**.
- Унаследованный пакет проверок v0.2.0 ([docs/checks](docs/checks)): 170 unit-тестов + CLI loopback-тест, по 434 UI-проверки на ширине 520px и 1300px.

---

## Файлы проекта

| Путь | Назначение |
| --- | --- |
| [app/src](app/src) | Нативный клиент, GPUI UI, транспорт, HUD, ConPTY, WebView2, Win32 FFI |
| [app/assets](app/assets) | Прозрачный логотип `#F6B8D0`, SVG и многоразмерный `codex-rust.ico` |
| [docs/images](docs/images) | Баннер, график RAM, скриншоты рабочего пространства и HUD |
| [docs/checks](docs/checks) | Данные замеров памяти, UI-чеков и верификации |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | Сторонние зависимости, лицензии и атрибуция |

<p align="center">
  <img src="docs/images/logo.png" width="72" height="72" alt="RCodex logo">
</p>

<p align="center">
  Независимый форк сообщества на базе <a href="https://github.com/zackmsa777-a11y/codex-rust">codex-rust</a>. OpenAI и Rust Project не поддерживают этот проект.<br>
  Лицензии сторонних компонентов сохраняются в <a href="THIRD_PARTY_NOTICES.md">THIRD_PARTY_NOTICES.md</a>.
</p>
