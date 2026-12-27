//! Text used by the native client. Names, paths and server output are displayed as data.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    #[default]
    Ru,
    En,
}

impl UiLanguage {
    pub const ALL: [Self; 2] = [Self::Ru, Self::En];

    pub fn name(self) -> &'static str {
        match self {
            Self::Ru => "Русский",
            Self::En => "English",
        }
    }

    pub fn text(self, key: &str) -> &str {
        let text = CATALOG.get_or_init(|| {
            let mut words = HashMap::with_capacity(TEXT.len() * 2);
            for &(ru, en) in TEXT {
                words.entry(ru).or_insert((ru, en));
                words.entry(en).or_insert((ru, en));
            }
            words
        });
        match text.get(key) {
            Some(&(ru, en)) => {
                if self == Self::Ru {
                    ru
                } else {
                    en
                }
            }
            None => key,
        }
    }

    pub fn elapsed(self, seconds: i64) -> String {
        let (value, unit) = match seconds {
            ..60 => return self.text("now").into(),
            60..3600 => (seconds / 60, "m"),
            3600..86400 => (seconds / 3600, "h"),
            86400..604800 => (seconds / 86400, "d"),
            604800..2592000 => (seconds / 604800, "w"),
            2592000..31536000 => (seconds / 2592000, "mo"),
            _ => (seconds / 31536000, "y"),
        };
        if self == Self::Ru {
            format!("{value} {}", self.text(unit))
        } else {
            format!("{value}{}", self.text(unit))
        }
    }

    pub fn diagnostic(self, text: &str) -> String {
        let translated = self.text(text);
        if translated == text
            && let Some((label, detail)) = text.split_once(" · ")
        {
            format!("{} · {detail}", self.text(label))
        } else {
            translated.to_owned()
        }
    }
}

static ENGLISH: AtomicBool = AtomicBool::new(false);
static CATALOG: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();

pub fn current() -> UiLanguage {
    if ENGLISH.load(Ordering::Relaxed) {
        UiLanguage::En
    } else {
        UiLanguage::Ru
    }
}

pub fn set(language: UiLanguage) {
    ENGLISH.store(language == UiLanguage::En, Ordering::Relaxed);
}

pub fn tr(key: &str) -> &str {
    current().text(key)
}

pub fn message(key: &str, value: impl std::fmt::Display) -> String {
    tr(key).replacen("{}", &value.to_string(), 1)
}

pub fn counted_action(count: usize, one: &str, many: &str, forms: [&str; 3]) -> String {
    if current() == UiLanguage::En {
        return message(if count == 1 { one } else { many }, count);
    }
    let form = match (count % 10, count % 100) {
        (1, n) if n != 11 => return message(one, count),
        (2..=4, n) if !(12..=14).contains(&n) => forms[1],
        _ => forms[2],
    };
    message(many, format!("{count} {form}"))
}

pub fn file_count(n: usize) -> String {
    counted_action(n, "{} file", "{} files", ["файл", "файла", "файлов"])
}

pub fn activity_title(item: &crate::model::Message) -> String {
    activity_title_with(item, worker_title)
}

pub fn activity_title_with(
    item: &crate::model::Message,
    name: impl Fn(&crate::model::agents::Worker) -> String,
) -> String {
    use crate::model::{Role, file_name, one_line};
    if let Some(action) = item.worker_action {
        let names = item.workers.iter().map(name).collect::<Vec<_>>();
        if names.is_empty() {
            return match action {
                "Waited for {}" => tr("Wait completed").to_owned(),
                "Waiting for {}" => tr("Waiting").to_owned(),
                "Updated {}" => tr("Updated").to_owned(),
                _ => message(action, tr("Subagents")),
            };
        }
        let action = if action == "{} finished" && names.len() > 1 {
            "{} finished working"
        } else {
            action
        };
        return message(action, names.join(", "));
    }
    if let Some(command) = &item.command {
        let key = if item.running {
            "Running command {}"
        } else if item.failed {
            "Failed to run command {}"
        } else {
            "Ran command {}"
        };
        return message(key, one_line(command, 140));
    }
    if item.viewed_image {
        return message("Viewed {}", file_name(&item.detail));
    }
    if let Some(edits) = &item.edits {
        return if item.failed {
            tr("File changes not applied").to_owned()
        } else if let [file] = edits.files.as_slice() {
            message(
                if item.running {
                    "Editing {}"
                } else {
                    "Edited {}"
                },
                file_name(file.file()),
            )
        } else {
            counted_action(
                edits.files.len() + edits.omitted,
                "Edited {} file",
                "Edited {} files",
                ["файл", "файла", "файлов"],
            )
        };
    }
    if item.role == Role::Reasoning {
        return tr("Reasoning").to_owned();
    }
    if let Some(source) = item.sources.as_ref()
        && let Some(tool) = source.tool_name.as_deref().or(source.tool.as_deref())
    {
        return if item.failed {
            message("Failed to use {}", tool)
        } else {
            tool.to_owned()
        };
    }
    let translated = tr(&item.text);
    if translated != item.text {
        return translated.to_owned();
    }
    for (prefix, key) in [
        ("Ran ", "Ran command {}"),
        ("Running ", "Running command {}"),
        ("Failed ", "Failed to run command {}"),
        ("Read ", "Read {}"),
        ("Reading ", "Reading {}"),
        ("Used ", "Used {}"),
        ("Using ", "Using {}"),
        ("Waited ", "Waited {}"),
        ("Searched ", "Searched {}"),
        ("Opened ", "Opened {}"),
    ] {
        if let Some(detail) = item.text.strip_prefix(prefix) {
            return message(key, detail);
        }
    }
    item.text.clone()
}

pub fn worker_title(worker: &crate::model::agents::Worker) -> String {
    let name = worker.title();
    if let Some(id) = name.strip_prefix("Subagent · ") {
        return format!("{} · {id}", tr("Subagent"));
    }
    name
}

pub fn model_count(count: usize) -> String {
    let unit = if current() == UiLanguage::Ru {
        match (count % 10, count % 100) {
            (1, n) if n != 11 => "модель",
            (2..=4, n) if !(12..=14).contains(&n) => "модели",
            _ => "моделей",
        }
    } else if count == 1 {
        "model"
    } else {
        "models"
    };
    format!("{count} {unit}")
}

const TEXT: &[(&str, &str)] = &[
    ("Данные об использовании недоступны", "Usage unavailable"),
    ("Проверка использования…", "Checking usage…"),
    (
        "Лимиты использования не предоставлены",
        "No usage limits reported",
    ),
    ("сейчас", "now"),
    ("мин", "m"),
    ("ч", "h"),
    ("д", "d"),
    ("нед", "w"),
    ("м", "mo"),
    ("г", "y"),
    ("с", "s"),
    ("Показаны последние журналы", "Showing latest logs"),
    ("Журналы HUD недоступны", "HUD logs unavailable"),
    ("Непрерывное", "Persistent"),
    ("Всегда Ctrl+Enter", "Ctrl+Enter always"),
    (
        "Ctrl+Enter для многострочных запросов",
        "Ctrl+Enter for multiline prompts",
    ),
    ("Показать исходник", "View source"),
    ("Рядом", "Side by side"),
    ("Боковая панель · Ctrl+B", "Sidebar · Ctrl+B"),
    ("Назад · Alt+←", "Back · Alt+←"),
    ("Вперёд · Alt+→", "Forward · Alt+→"),
    ("Файл", "File"),
    ("Правка", "Edit"),
    ("Вид", "View"),
    ("Справка", "Help"),
    ("Фильтр и сортировка", "Filter and sort"),
    ("Меню команд · Ctrl+K", "Command palette · Ctrl+K"),
    ("Новый чат", "New chat"),
    (
        "Открыть Dot в приложении Codex",
        "Open Dot in the Codex app",
    ),
    ("Открыть проект", "Open project"),
    ("Временные", "Temporary"),
    ("Черновики", "Drafts"),
    ("Закреплённые", "Pinned"),
    ("Проекты", "Projects"),
    ("Показать меньше", "Show less"),
    ("Показать ещё", "Show more"),
    ("Свернуть", "Collapse message"),
    ("Время работы: {}", "Worked for {}"),
    ("{} мин", "{}m"),
    ("{} с", "{}s"),
    ("Ход работы", "Work log"),
    ("Недавние", "Recent"),
    ("Сервер недоступен", "Server unavailable"),
    ("Загрузка чатов…", "Loading chats…"),
    ("Чатов пока нет", "No chats yet"),
    ("Открыть файл", "Open file"),
    ("Показать в проводнике", "Show in Explorer"),
    ("Прикрепить", "Attach"),
    ("Прикрепить к чату", "Attach to chat"),
    ("Копировать путь", "Copy path"),
    ("Скачать копию", "Download a copy"),
    ("Ссылка на файл изменилась.", "The file link changed."),
    ("Удалить вложение", "Remove attachment"),
    ("Копировать", "Copy"),
    ("Копировать экран", "Copy screen"),
    ("Вставить одной строкой", "Paste as one line"),
    ("Найти в терминале", "Find in terminal"),
    ("Новый терминал", "New terminal"),
    ("Вид файла", "Choose file view"),
    ("Вид изменений", "Diff display"),
    ("Авто", "Auto"),
    ("Единый diff", "Unified diff"),
    ("Раздельный diff", "Split diff"),
    ("Перенос строк", "Word wrap"),
    ("Показывать знаки изменений", "Show diff symbols"),
    ("Скрывать сгенерированные файлы", "Filter generated files"),
    ("Открыть", "Open"),
    ("Новый файл…", "New file…"),
    ("Новая папка…", "New folder…"),
    ("Сохранить копию…", "Save a copy…"),
    ("Копировать относительный путь", "Copy relative path"),
    ("Поиск файлов", "Search files"),
    ("Новое окно", "New window"),
    ("Новый временный чат", "New temporary chat"),
    ("Новый проект…", "New project…"),
    ("Открыть проект…", "Open project…"),
    ("Новый раздел…", "New section…"),
    ("Открыть меню команд", "Open command palette"),
    ("Поиск файлов…", "Search files…"),
    ("Прикрепить файлы…", "Attach files…"),
    ("Архив чатов", "Archived chats"),
    ("Настройки", "Settings"),
    ("Закрыть окно", "Close window"),
    ("Отменить", "Undo"),
    ("Повторить", "Redo"),
    ("Вырезать", "Cut"),
    ("Вставить", "Paste"),
    ("Выделить всё", "Select all"),
    ("Найти в чате", "Find in chat"),
    ("Язык интерфейса", "Interface language"),
    ("Показать боковую панель", "Show sidebar"),
    ("Скрыть боковую панель", "Hide sidebar"),
    ("Дополнительный чат", "Side chat"),
    ("Браузер", "Browser"),
    ("Файлы", "Files"),
    ("Коммит или отправка", "Commit or push"),
    ("Переключить ветку", "Switch branch"),
    ("Источники", "Sources"),
    ("Сводка", "Summary"),
    ("К сводке", "Back to summary"),
    ("Открыть правую панель", "Show right panel"),
    ("Результаты", "Outputs"),
    ("Создать результат", "Create output"),
    (
        "Создай файл и дай ссылку на него в ответе. ",
        "Create a file and link it in your reply. ",
    ),
    ("Показать все", "Show all"),
    ("Источники чата", "Chat sources"),
    ("Готово: {}", "Done: {}"),
    ("В работе: {}", "In progress: {}"),
    ("Субагенты", "Subagents"),
    ("Просмотреть изменения", "Review changes"),
    ("Терминал", "Terminal"),
    ("Закрыть панель", "Close panel"),
    ("Выйти из полноэкранного режима", "Exit full screen"),
    ("Полноэкранный режим", "Full screen"),
    ("Переключить компоновку", "Cycle workspace layout"),
    ("Активность", "Activity"),
    ("Увеличить", "Zoom in"),
    ("Уменьшить", "Zoom out"),
    ("Фактический размер", "Actual size"),
    ("Обновить чаты", "Refresh chats"),
    ("Горячие клавиши", "Keyboard shortcuts"),
    ("Документация Codex", "Codex documentation"),
    ("Справочник сервера приложений", "App server reference"),
    ("О RCodex", "About RCodex"),
    ("Локально", "Local"),
    ("Приложения и плагины", "Apps and plugins"),
    ("Аккаунт", "Account"),
    ("Прокси v2.2", "Proxy v2.2"),
    ("Выкл", "Off"),
    ("Вкл", "On"),
    ("Прокси v2.2 · Вкл", "Proxy v2.2 · On"),
    ("Прокси v2.2 · подключение…", "Proxy v2.2 · connecting…"),
    ("Профиль", "Profile"),
    ("Войти через ChatGPT", "Sign in with ChatGPT"),
    ("Переподключить сервер", "Reconnect server"),
    ("Отметить чат прочитанным?", "Mark 1 chat as read?"),
    (
        "Учитываются только загруженные чаты.",
        "Only loaded chats are included.",
    ),
    ("Отметить прочитанным", "Mark as read"),
    ("Отмена", "Cancel"),
    ("Показать", "Show"),
    ("Раздел приоритетных чатов", "Priority section"),
    ("Восстановить настройки", "Restore defaults"),
    ("Отметить всё прочитанным", "Mark all as read"),
    ("Очистить прочитанные чаты", "Clear read chats"),
    ("Выключить режим активности", "Turn off activity view"),
    ("Настройки режима активности", "Activity view options"),
    ("Группировать по", "Group by"),
    ("Сортировать по", "Sort by"),
    ("По последней активности", "Last updated"),
    ("Сначала старые", "Oldest first"),
    ("Ручной порядок", "Manual order"),
    ("Сбросить ручной порядок", "Reset manual order"),
    ("Показывать время", "Show timestamps"),
    ("Новый чат здесь", "New chat here"),
    ("Изменить проект…", "Edit project…"),
    ("Добавить проект в Codex…", "Add project to Codex…"),
    ("Скрыть из боковой панели", "Hide from sidebar"),
    ("Переименовать раздел", "Rename section"),
    ("Удалить раздел…", "Remove section…"),
    ("Свернуть или развернуть раздел", "Toggle section"),
    ("Назначить проект", "Assign to project"),
    ("Снять назначение", "Clear assignment"),
    (
        "Рабочая папка останется прежней",
        "Working folder stays the same",
    ),
    ("Перенести в раздел", "Move to section"),
    ("Загрузить ещё", "Load more"),
    ("Убрать из раздела", "Remove from section"),
    ("Закрыть чат", "Close chat"),
    ("Открепить", "Unpin"),
    ("Закрепить чат", "Pin chat"),
    ("Открепить чат", "Unpin chat"),
    ("Отметить непрочитанным", "Mark as unread"),
    ("Открыть в новом окне", "Open in new window"),
    ("Переименовать", "Rename"),
    ("Ответвить разговор", "Fork conversation"),
    ("Копировать ID чата", "Copy thread ID"),
    ("Архивировать", "Archive"),
    ("Открыть дополнительный чат", "Open side chat"),
    ("Цель чата", "Chat goal"),
    ("Открыть папку", "Open folder"),
    ("Сжать контекст", "Compact context"),
    ("Копировать ссылку на чат", "Copy chat link"),
    (
        "Открыть в установленном приложении",
        "Open in installed app",
    ),
    ("Отменить экспорт", "Cancel export"),
    ("Копировать в Markdown", "Copy as Markdown"),
    ("Сохранить как Markdown…", "Save as Markdown…"),
    ("Копировать путь к папке", "Copy folder path"),
    ("Режим планирования", "Plan mode"),
    ("Добавить файлы…", "Add files…"),
    ("Просмотреть файлы проекта", "Browse project files"),
    ("Добавить текущий URL", "Add current URL"),
    ("Где запустить этот чат?", "Where should this chat run?"),
    ("На этом компьютере", "On your computer"),
    (
        "Использовать локальный Codex CLI в этой папке",
        "Use the local Codex CLI in this folder",
    ),
    ("В облаке", "In the cloud"),
    (
        "Черновик и файлы остались в этом чате",
        "Your draft and files stayed in this chat",
    ),
    ("Ход прерван", "Turn interrupted"),
    ("Выбранная правка", "Selected edit"),
    ("Все изменения", "All changes"),
    ("Индексировано", "Staged"),
    ("Неиндексировано", "Unstaged"),
    ("Сообщение чата", "Chat message"),
    ("Новый", "New"),
    (
        "Эта папка не является доступным Git-репозиторием.",
        "This folder is not an accessible Git repository.",
    ),
    ("Выбрать проект", "Choose project"),
    ("Разрешения", "Permissions"),
    (
        "Разрешить полный доступ в этом чате?",
        "Allow full access for this chat?",
    ),
    (
        "Codex сможет менять файлы вне проекта и запускать команды без подтверждения. Это относится к следующим запросам в этом чате.",
        "Codex can edit files outside the project and run commands without asking you. This applies to future turns in this chat.",
    ),
    ("Разрешить полный доступ", "Allow full access"),
    ("Модель", "Model"),
    ("По умолчанию", "Default"),
    ("Переподключить", "Reconnect"),
    ("Усилие", "Effort"),
    ("Скорость", "Speed"),
    ("Подробнее об использовании", "More usage"),
    ("Использовать настройки чата", "Use chat default"),
    (
        "Применяется при новом запросе в этом чате и окне. Сообщения в очереди используют настройки сервера.",
        "Applies when you start a new turn in this chat and window. Queued messages use the server’s settings.",
    ),
    ("Ожидание списка моделей…", "Waiting for models…"),
    ("Запросить ревью кода", "Request code review"),
    ("Выбрать проект…", "Choose project…"),
    (
        "Дождитесь окончания текущего запроса",
        "Wait for the current turn to finish",
    ),
    ("Новая вкладка справа", "New tab to the right"),
    ("Копировать URL", "Copy URL"),
    ("Дублировать", "Duplicate"),
    ("Открыть во внешнем браузере", "Open in external browser"),
    ("Включить звук вкладки", "Unmute tab"),
    ("Заглушить вкладку", "Mute tab"),
    ("Перезагрузить", "Reload"),
    ("Закрыть вкладки справа", "Close tabs to the right"),
    ("Закрыть остальные вкладки", "Close other tabs"),
    ("Закрыть вкладку", "Close tab"),
    ("Открыть закрытую вкладку", "Reopen closed tab"),
    ("Загрузки", "Downloads"),
    ("Изменить закладку…", "Edit bookmark…"),
    ("Добавить вкладку в закладки…", "Bookmark this tab…"),
    ("История", "History"),
    ("Менеджер закладок", "Bookmark manager"),
    ("Новая вкладка", "New tab"),
    ("Копировать адрес", "Copy address"),
    ("Открыть в браузере", "Open in browser"),
    ("Найти на странице", "Find in page"),
    ("Разметить страницу", "Annotate this page"),
    ("Прикрепить снимок страницы", "Attach page screenshot"),
    ("Добавить URL в чат", "Add URL to chat"),
    ("Сбросить масштаб", "Reset zoom"),
    ("Использование", "Usage"),
    ("Управление использованием", "Manage usage"),
    ("Окно контекста", "Context window"),
    (
        "Доступно после следующего запроса",
        "Available after the next turn",
    ),
    ("Редактировать сообщение", "Edit message"),
    ("Предпросмотр сообщения", "Preview message"),
    ("Вверх", "Move up"),
    ("Вниз", "Move down"),
    ("Убрать из очереди", "Remove from queue"),
    ("Текущий запрос", "Current turn"),
    ("Ожидание Codex", "Waiting for Codex"),
    ("Остановить", "Stop"),
    (
        "Просмотреть изменения  Ctrl+Shift+G",
        "Review changes  Ctrl+Shift+G",
    ),
    ("Терминал  Ctrl+J", "Terminal  Ctrl+J"),
    ("Браузер  Ctrl+Shift+B", "Browser  Ctrl+Shift+B"),
    ("Открыть панель", "Open a panel"),
    ("Повторить попытку", "Retry"),
    ("Закрыть уведомление", "Dismiss"),
    ("Закрыть этот чат", "Close this chat"),
    (
        "Выбрать место запуска чата",
        "Choose where to run this chat",
    ),
    ("Загрузка сообщений…", "Loading messages…"),
    ("Загрузить предыдущие сообщения", "Load earlier messages"),
    ("Обновить историю", "Reload history"),
    ("К последнему сообщению", "Jump to latest"),
    ("Работа идёт в другом окне", "Working in another window"),
    ("Остановка", "Stopping"),
    ("Запуск", "Starting"),
    ("В работе", "Working"),
    ("Ожидание вашего ответа", "Waiting for your response"),
    ("Черновик сохранён", "Your draft is preserved"),
    ("Остановить запрос", "Stop turn"),
    ("Копировать код", "Copy code"),
    ("План", "Plan"),
    ("Реализовать план", "Implement plan"),
    ("Думаю", "Thinking"),
    ("Выполняю задачу", "Working on task"),
    ("Дождитесь загрузки чата.", "Wait for the conversation to load."),
    ("Отправьте сообщение, прежде чем сжимать контекст.", "Send a message before compacting context."),
    ("Сжимаю контекст…", "Compacting context…"),
    ("Дождитесь завершения хода в другом окне.", "Wait for the turn in the other window to finish."),
    ("Сначала завершите текущий ход.", "Finish the active turn first."),
    ("Загрузка чата…", "Loading conversation…"),
    ("Ход завершён", "Turn completed"),
    ("Чат архивирован", "Chat archived"),
    ("Чат восстановлен", "Chat restored"),
    ("Не удалось архивировать чат", "Could not archive chat"),
    ("Не удалось восстановить чат", "Could not restore chat"),
    ("Изменено", "Edited"),
    ("Изменение", "Editing"),
    ("Поиск", "Search"),
    ("Ожидание", "Wait"),
    ("Просмотрено", "Viewed"),
    ("Использовано", "Used"),
    ("Детали", "Details"),
    ("Редактировать в новой ветке", "Edit in a new branch"),
    ("Ответвить в новый чат", "Branch in new chat"),
    ("Вернуть в поле ввода", "Reuse in composer"),
    ("Работайте с Codex", "Work with Codex"),
    ("Добавить файлы и инструменты", "Add files and tools"),
    ("Диктовка  Ctrl+Shift+D", "Dictate  Ctrl+Shift+D"),
    ("Остановить · Esc", "Stop · Esc"),
    ("Добавить в очередь", "Add to queue"),
    ("Отправить уточнение", "Send follow-up"),
    ("Отправить", "Send"),
    ("Общие", "General"),
    ("Оформление", "Appearance"),
    ("Уведомления", "Notifications"),
    ("Специальные возможности", "Accessibility"),
    ("Агент", "Agent"),
    ("Разработка", "Coding"),
    ("Интеграции", "Integrations"),
    ("Серверы MCP", "MCP servers"),
    ("Хранилище", "Storage"),
    ("Данные", "Data"),
    ("Выберите папку", "Choose folder"),
    ("Назад в чат", "Back to chat"),
    ("Окно", "Window"),
    ("Запоминать положение окна", "Remember window position"),
    (
        "При запуске восстанавливать размер, монитор и развёрнутое состояние.",
        "Restore size, monitor and maximized state on launch.",
    ),
    ("Начальный экран", "Start screen"),
    (
        "Выберите, что открывается при запуске приложения.",
        "Choose what opens when you launch the app.",
    ),
    ("Последний открытый экран", "Last item"),
    ("Полный вид по умолчанию", "Full view by default"),
    (
        "Открывать вкладки на всю рабочую область при выборе панели.",
        "Open content tabs in full view when you open a panel.",
    ),
    (
        "Папка для чатов вне проектов",
        "Folder for chats outside projects",
    ),
    ("Выбрать", "Choose"),
    ("Вернуть папку по умолчанию", "Reset to the default folder"),
    ("Поле ввода", "Composer"),
    ("Многострочный ввод", "Multiline"),
    ("Действие клавиши Enter", "Enter behavior"),
    (
        "Выберите, когда Enter отправляет запрос или добавляет новую строку.",
        "Choose when Enter sends a prompt or inserts a new line.",
    ),
    ("Показывать подсказки", "Show predictions"),
    (
        "Подсказки недоступны в этом чате. Выключите и включите настройку для повторной попытки.",
        "Predictions are unavailable for this chat. Turn off and on to retry.",
    ),
    (
        "Запрашивать у Codex вариант продолжения после ответа. Может расходовать лимит аккаунта. Нажмите Tab, чтобы добавить подсказку в черновик.",
        "Ask Codex for a suggested follow-up after a reply. May use your account allowance. Press Tab to add it to your draft.",
    ),
    ("Показывать контекст", "Show context"),
    (
        "Показывать, насколько текущий чат близок к лимиту контекста.",
        "See how close the current chat is to its context limit.",
    ),
    ("Ставить уточнения в очередь", "Queue follow-ups"),
    (
        "Во время запроса Ctrl+Enter выполняет другое действие.",
        "While working, Ctrl+Enter uses the other behavior.",
    ),
    (
        "Во время запроса Ctrl+Shift+Enter выполняет другое действие.",
        "While working, Ctrl+Shift+Enter uses the other behavior.",
    ),
    ("Место ревью", "Review delivery"),
    (
        "Запустить /review в этом чате или открыть отдельный чат только для чтения.",
        "Start /review in this chat or launch a separate read-only review chat.",
    ),
    ("В отдельном чате", "Detached"),
    ("В этом чате", "Inline"),
    ("Начинать с плана", "Start in Plan mode"),
    (
        "Предлагать план перед реализацией в новых чатах.",
        "Ask Codex to plan before implementing in new chats.",
    ),
    ("Боковая панель", "Sidebar"),
    ("Показывать ярлык Codex", "Show Codex shortcut"),
    (
        "Открывать установленный Codex из боковой панели.",
        "Open the installed Codex app from the sidebar.",
    ),
    ("Ярлык боковой панели", "Sidebar shortcut"),
    ("Изменить имя", "Edit name"),
    ("Группировать по проекту", "Group by project"),
    (
        "Показывать папки проектов перед недавними чатами.",
        "Show project folders above recent chats.",
    ),
    ("Сначала новые", "Newest first"),
    (
        "Сортировать чаты по времени последней активности.",
        "Order chats by their most recent activity.",
    ),
    (
        "Обновлять чаты при возврате",
        "Refresh chats when returning",
    ),
    (
        "Проверять обновления от других окон Codex.",
        "Check for updates from other Codex windows.",
    ),
    (
        "Показывать время обновления чатов в боковой панели.",
        "Display the age of each chat in the sidebar.",
    ),
    ("Чатов на проект", "Chats per project"),
    (
        "Разверните папку, чтобы увидеть больше чатов.",
        "Show more chats by expanding a folder.",
    ),
    ("Показывать меньше чатов", "Show fewer chats"),
    ("Показывать больше чатов", "Show more chats"),
    ("Сбросить компоновку", "Reset layout"),
    (
        "Восстановить ширину панелей и показать скрытые проекты.",
        "Restore sidebar and panel widths and show hidden projects.",
    ),
    ("Сбросить", "Reset"),
    (
        "Подключено к локальному серверу Codex",
        "Connected to the local Codex server",
    ),
    ("Подписка", "Subscription"),
    ("Подключите аккаунт", "Connect your account"),
    (
        "Продолжите вход в Codex в браузере.",
        "Continue in your browser with the Codex sign-in flow.",
    ),
    ("Войти", "Sign in"),
    ("Локальное подключение", "Local connection"),
    ("О программе", "About"),
    ("Сервер приложений Codex", "Codex app server"),
    ("Подключено", "Connected"),
    ("Отключено", "Disconnected"),
    ("Тема", "Theme"),
    ("Светлая", "Light"),
    ("Тёмная", "Dark"),
    ("Системная", "System"),
    ("Цвет акцента", "Accent color"),
    ("Цвет ваших сообщений.", "Color of your messages."),
    ("Текст", "Text"),
    ("Размер шрифта интерфейса", "UI font size"),
    (
        "Настроить размер текста чата и интерфейса.",
        "Adjust chat and interface text.",
    ),
    ("Меньше", "Smaller"),
    ("Больше", "Larger"),
    ("Сглаживание шрифтов", "Font smoothing"),
    (
        "Использовать сглаживание текста оттенками серого.",
        "Use grayscale anti-aliasing for text.",
    ),
    ("Переносить длинные строки", "Wrap long lines"),
    (
        "Переносить длинные строки исходного кода в редакторе.",
        "Wrap source files in the editor.",
    ),
    ("Показывать действия инструментов", "Show tool activity"),
    (
        "Показывать команды, изменения файлов и ход работы.",
        "Include commands, file changes, and progress.",
    ),
    ("Сворачивать детали действий", "Collapse tool details"),
    (
        "Разверните действие, чтобы увидеть его вывод.",
        "Expand an activity to see its output.",
    ),
    ("Анимация", "Motion"),
    ("Уменьшить анимацию", "Reduce motion"),
    (
        "Отключить переходы панелей, анимацию значков и потокового текста. Учитываются настройки Windows.",
        "Skip panel transitions, animated icons, and streaming text effects. Windows motion preferences also apply.",
    ),
    ("Чтение", "Reading"),
    (
        "Оставлять команды и изменения файлов в разговоре.",
        "Keep commands and file changes in the conversation.",
    ),
    ("Размер текста", "Text size"),
    ("Настроить", "Adjust"),
    ("Управление с клавиатуры", "Keyboard controls"),
    (
        "Комбинации для поля ввода, панелей и браузера.",
        "See shortcuts for the composer, panels, and browser.",
    ),
    ("Комбинации клавиш", "Shortcuts"),
    ("Лимиты использования", "Rate limits"),
    ("Включённое использование", "Included usage"),
    (
        "Сервер пока не предоставил сведения о включённом использовании.",
        "The server reports that included usage is currently unavailable.",
    ),
    ("Расход аккаунта", "Account usage"),
    (
        "Значения получены из вашего аккаунта.",
        "Values are reported by your account.",
    ),
    ("Обновить", "Refresh"),
    ("История расхода токенов", "Token usage history"),
    ("Загрузка…", "Loading…"),
    ("Текущий чат", "Current chat"),
    (
        "Доступно после одного запроса в этом чате.",
        "Available after a turn in this chat.",
    ),
    ("Изменить", "Change"),
    (
        "Ускоренные ответы могут быстрее расходовать лимит.",
        "Faster replies can use more of your allowance.",
    ),
    (
        "Начинать чаты в режиме чтения",
        "Start chats in read-only mode",
    ),
    (
        "Новые чаты могут читать проект. Для правок нужно изменить разрешения.",
        "New chats can read your project. Editing requires a change of permissions.",
    ),
    ("Планирование в новых чатах", "Plan mode for new chats"),
    (
        "Переключается через Shift+Tab в поле ввода.",
        "Toggle with Shift+Tab in the composer.",
    ),
    (
        "Нажмите на команду, чтобы увидеть вывод.",
        "Click any command to view its output.",
    ),
    ("Текущий проект", "Current project"),
    ("Изменения", "Changes"),
    ("Изменения в чате", "Chat changes"),
    ("Поиск · Ctrl+K / Ctrl+Shift+F", "Search · Ctrl+K / Ctrl+Shift+F"),
    (
        "Поиск чатов, действий, файлов и текста…",
        "Search chats, actions, files, and text…",
    ),
    ("Поиск по тексту всех чатов…", "Search text in all chats…"),
    ("Совпадения по тексту", "Text matches"),
    ("Показать все совпадения по тексту", "Show all text matches"),
    ("0 результатов", "0 results"),
    (
        "Проверьте добавленные файлы перед созданием коммита.",
        "Review staged files before creating a commit.",
    ),
    ("Файлы проекта", "Project files"),
    (
        "Просматривайте файлы или редактируйте открытую вкладку.",
        "Browse files or edit an open tab.",
    ),
    (
        "Открыть локальный терминал в рабочей папке.",
        "Open a local terminal for this workspace.",
    ),
    (
        "Переносить длинные строки при ревью.",
        "Wrap long lines in code review.",
    ),
    (
        "Показывать плюсы и минусы рядом с изменёнными строками.",
        "Show plus and minus signs beside changed lines.",
    ),
    ("Веб-страницы", "Web pages"),
    ("Встроенный браузер", "In-app browser"),
    (
        "Открыть страницу рядом с этим чатом.",
        "Open a page beside this conversation.",
    ),
    (
        "Спрашивать перед сохранением файлов браузера на D. Очистка списка сохраняет файлы на диске.",
        "Ask before saving browser files to D. Clearing the list leaves your files on disk.",
    ),
    ("Управление", "Manage"),
    ("Открывать ссылки в Codex", "Open links in Codex"),
    (
        "Открывать веб-ссылки из чата в панели браузера.",
        "Open web links from chat in the browser panel.",
    ),
    (
        "Запоминать вкладки после перезапуска",
        "Remember tabs after restart",
    ),
    (
        "Сохранять адреса и имена вкладок чата на этом компьютере. Страницы загружаются при открытии. Отключение удаляет список вкладок этого аккаунта.",
        "Save tab URLs and names with each chat on this PC. Pages load when opened. Turning this off removes the saved tab list for this account.",
    ),
    (
        "Войдите, чтобы сохранять вкладки для каждого чата.",
        "Sign in to save tabs by chat.",
    ),
    (
        "Недавние страницы этого окна.",
        "Recent pages in this window.",
    ),
    ("Закладки", "Bookmarks"),
    (
        "Хранятся в локальном профиле браузера.",
        "Saved in this app’s local browser profile.",
    ),
    ("Панель закладок", "Bookmarks bar"),
    ("Данные сайтов", "Website data"),
    ("Открытые вкладки", "Open tabs"),
    ("На этом компьютере", "On this PC"),
    (
        "Сохранять черновики на этом компьютере",
        "Save drafts on this PC",
    ),
    (
        "Защищать неотправленные черновики средствами Windows для текущего аккаунта. При отключении ранее сохранённые черновики сохраняются.",
        "Protect unsent drafts with Windows for your signed-in account. Existing saved drafts remain available when this is off.",
    ),
    (
        "Открыть неотправленные сообщения. Вложения остаются на месте.",
        "Reopen unsent messages. Attachments stay in their original locations.",
    ),
    (
        "До входа через ChatGPT хранится только в памяти.",
        "Only in memory until you sign in with a ChatGPT account.",
    ),
    ("Данные приложения", "App data"),
    ("Новые чаты без проекта", "New chats without a project"),
    (
        "Поиск или восстановление архивного чата.",
        "Find or restore an archived conversation.",
    ),
    ("История чатов", "Chat history"),
    (
        "Вашим аккаунтом и историей чатов управляет установленный Codex CLI.",
        "Your installed Codex CLI manages your account and conversation history.",
    ),
    (
        "Восстановите чат, чтобы продолжить его из боковой панели.",
        "Restore a chat to continue it in your sidebar.",
    ),
    ("Архив пуст", "No archived chats"),
    ("Восстановить", "Restore"),
    ("Закрыть  Esc", "Close  Esc"),
    ("Фильтр файлов…", "Filter files…"),
    ("Поиск по веткам", "Search branches"),
    ("Имя файла", "File name"),
    ("Имя папки", "Folder name"),
    ("Имя вкладки", "Tab name"),
    ("Имя чата", "Chat name"),
    (
        "Какую цель должен выполнить Codex?",
        "What should Codex accomplish?",
    ),
    ("Подпись в боковой панели", "Sidebar label"),
    ("Отображаемое имя", "Display name"),
    ("Имя проекта", "Project name"),
    ("Назовите раздел", "Name your section"),
    ("Имя раздела", "Section name"),
    ("Фильтр архивных чатов", "Filter archived chats"),
    ("Поиск черновиков", "Search drafts"),
    ("Поиск источников", "Search sources"),
    ("Поиск по истории", "Search history"),
    ("Поиск закладок", "Search bookmarks"),
    ("Поиск навыков", "Search skills"),
    ("Поиск приложений и плагинов", "Search apps and plugins"),
    ("Поиск проектов", "Search projects"),
    (
        "Номер строки или строка:столбец",
        "Line number or line:column",
    ),
    (
        "Дождитесь завершения Git перед закрытием.",
        "Wait for Git to finish before closing.",
    ),
    (
        "Дождитесь окончания сохранения файла.",
        "Wait for the file to finish saving.",
    ),
    ("Отслеживание удалённой ветки", "Remote tracking"),
    ("Без проекта", "No project"),
    ("Открыть папку…", "Open a folder…"),
    ("Выбрать локальный проект", "Choose a local project"),
    ("Создать проект", "Create project"),
    (
        "Добавить локальный проект в Codex",
        "Add a local project to Codex",
    ),
    ("Отменить изменения?", "Undo changes?"),
    ("Применить изменения повторно?", "Reapply changes?"),
    ("Перейти к файлу", "Jump to file"),
    ("Добавить комментарий", "Add a comment"),
    ("Сравнить с базовой веткой", "Compare with base branch"),
    ("Создать и открыть ветку", "Create and checkout branch"),
    ("Переключить ветку?", "Switch branch?"),
    ("Новый файл", "New file"),
    ("Новая папка", "New folder"),
    ("Сохранить копию", "Save a copy"),
    ("Переименовать вкладку", "Rename tab"),
    ("Коммит", "Commit"),
    ("Очистить историю?", "Clear history?"),
    ("Добавить вкладку в закладки", "Bookmark this tab"),
    ("Изменить закладку", "Edit bookmark"),
    ("Удалить черновик?", "Discard this draft?"),
    ("К строке", "Go to line"),
    ("Реализовать этот план?", "Implement this plan?"),
    (
        "Отменить несохранённые изменения?",
        "Discard unsaved changes?",
    ),
    ("Поставить цель", "Set a goal"),
    ("Удалить эту цель?", "Remove this goal?"),
    ("Поиск по чатам", "Search chats"),
    ("Поиск по всем чатам", "Search all chats"),
    ("Поиск по всем чатам · Ctrl+Shift+F", "Search all chats · Ctrl+Shift+F"),
    ("Поиск по содержимому всех чатов", "Search across all chat contents"),
    ("Поиск по содержимому всех чатов…", "Search across all chats…"),
    ("Введите текст для поиска по всем локальным чатам", "Type to search across all local chats"),
    ("Совпадений не найдено", "No matches found"),
    ("Показаны первые совпадения. Уточните запрос.", "Showing first matches. Refine your query."),
    ("Локальный чат", "Local chat"),
    ("Без названия", "Untitled"),
    ("Вставленный текст", "Pasted text"),
    ("стр.", "lines"),
    ("Переименовать чат", "Rename chat"),
    ("Имя ярлыка Codex", "Codex shortcut name"),
    ("Новый раздел", "New section"),
    ("Удалить раздел?", "Remove section?"),
    (
        "Добавить выбранный элемент в чат?",
        "Add selected element to chat?",
    ),
    ("Сообщение в очереди", "Queued message"),
    ("Предпросмотр изображения", "Image preview"),
    ("Закрыть дополнительный чат?", "Close side chat?"),
    ("Закрыть временный чат?", "Close temporary chat?"),
    ("Закрыть RCodex?", "Close RCodex?"),
    ("Архивировать чат?", "Archive chat?"),
    (
        "Сравнить коммиты с момента расхождения веток по локальной истории Git.",
        "Compare committed changes since the branches split. Uses local Git history.",
    ),
    (
        "Страницы, файлы и инструменты из загруженных сообщений. Загрузите более ранние сообщения для полного списка.",
        "Pages, files and tools from the loaded messages. Load earlier messages to see more.",
    ),
    (
        "Страницы, посещённые в этом окне. Временные чаты исключены.",
        "Pages visited in this window. Temporary chats are excluded.",
    ),
    ("Очистить историю", "Clear history"),
    ("Страниц пока нет", "No pages yet"),
    ("Файлы не найдены", "No matching files"),
    ("Других веток нет", "No other branches found"),
    ("Закладок нет", "No bookmarks"),
    ("Ничего не найдено", "No results"),
    ("Удалить из истории", "Remove from history"),
    ("Удалить черновик", "Discard draft"),
    ("Добавить в чат", "Add to chat"),
    (
        "Ревью запустится в новом чате только для чтения и использует лимит моделей вашего аккаунта.",
        "This starts a Codex review in a new read-only chat and uses your account’s model allowance.",
    ),
    (
        "Ревью запустится в этом чате и использует лимит моделей вашего аккаунта.",
        "This starts a Codex review in this chat and uses your account’s model allowance.",
    ),
    ("Начать ревью", "Start review"),
    (
        "Независимый клиент Windows на Rust и GPUI. Чат и инструменты работают через локальный сервер Codex. WebView2 обслуживает вкладки браузера.",
        "An independent Windows client built with Rust and GPUI. Chat and tools run through the local Codex app server. WebView2 is used for browser tabs.",
    ),
    ("Подключено к Codex", "Connected to Codex"),
    ("Открыть папку данных", "Open data folder"),
    (
        "После запуска цели Codex продолжит работу в этом чате до её завершения или паузы.",
        "Starting a goal lets Codex continue working in this chat until it finishes or you pause it.",
    ),
    (
        "Удаляет цель и её прогресс. Переписка сохраняется.",
        "Remove the objective and its progress. This keeps your conversation.",
    ),
    (
        "Список страниц в этом окне будет удалён. Открытые вкладки, закладки и данные сайтов сохранятся.",
        "Remove the list of pages from this window. Open tabs, saved bookmarks and site data will stay in place.",
    ),
    (
        "Неотправленное сообщение и его сохранённая копия будут удалены. Вложения останутся на диске.",
        "This removes the unsent message and its saved copy. Attached files stay on disk.",
    ),
    (
        "Чат и черновик будут удалены без возможности восстановления. Созданные файлы останутся на диске.",
        "This chat and its draft will be gone and can’t be recovered. Files you created will stay on disk.",
    ),
    (
        "Временные и дополнительные чаты будут потеряны.",
        "Temporary and side chats will be lost.",
    ),
    (
        "Некоторые черновики не сохранились. Закрытие удалит несохранённый текст.",
        "One or more drafts could not be saved. Closing will discard the unsaved text.",
    ),
    (
        "При закрытии незавершённые загрузки будут отменены.",
        "Closing now will cancel unfinished downloads.",
    ),
    (
        "Несохранённые изменения файлов будут потеряны при закрытии.",
        "Closing will discard your unsaved file edits.",
    ),
    (
        "При закрытии запущенные здесь запросы, записи и локальные терминалы остановятся.",
        "Closing stops turns started here, recordings, and local terminals.",
    ),
    (
        "Раздел будет удалён из Codex. Чаты выйдут из него.",
        "This removes the section from Codex. Chats in it move out of the section.",
    ),
    (
        "Чат переместится в архив Codex. Его можно восстановить позже.",
        "This chat will move to Archived chats in Codex. You can restore it later.",
    ),
    ("Перейти", "Go"),
    ("Отбросить", "Discard"),
    ("Удалить", "Remove"),
    ("Запустить цель", "Start goal"),
    ("Закрыть", "Close"),
    ("Удалить раздел", "Remove section"),
    ("Создать", "Create"),
    ("Сохранить", "Save"),
    ("Копировать детали", "Copy details"),
    ("Область действия", "Scope"),
    ("Назад", "Back"),
    ("Разрешить на сессию", "Allow for session"),
    ("Сессия…", "Session…"),
    ("Разрешить на сессию…", "Allow for session…"),
    (
        "Для этого запроса разовое разрешение недоступно.",
        "This request cannot be approved just once.",
    ),
    ("Вопрос", "Question"),
    ("Пропустить", "Skip"),
    ("Далее", "Next"),
    ("Ответить", "Answer"),
    ("Скрытый ответ", "Hidden answer"),
    ("Введите ответ", "Enter an answer"),
    (
        "В боковой панели нет непрочитанных чатов.",
        "There are no unread chats in the sidebar.",
    ),
    (
        "В боковой панели нет непрочитанных чатов.",
        "No unread chats in the sidebar.",
    ),
    (
        "Изменившиеся и скрытые из панели чаты пропущены.",
        "Chats that changed or left the sidebar were skipped.",
    ),
    (
        "Выключить режим активности  Ctrl+Alt+U",
        "Turn off activity view  Ctrl+Alt+U",
    ),
    ("Приоритетные", "Priority"),
    ("Сегодня", "Today"),
    ("Вчера", "Yesterday"),
    ("Последние 7 дней", "Previous 7 days"),
    ("Последние 30 дней", "Previous 30 days"),
    ("Ранее", "Older"),
    ("Проверка непрочитанных чатов…", "Checking unread chats…"),
    ("Всё прочитано", "Nothing needs attention"),
    ("Всё", "All"),
    ("Чаты", "Chats"),
    ("Действия", "Actions"),
    ("Поиск действий", "Search actions"),
    ("Новое окно", "New Window"),
    ("Открыть в новом окне", "Open in New Window"),
    ("Новый временный чат", "New Temporary Chat"),
    ("Поиск по чатам…", "Search chats…"),
    ("Открыть терминал", "Open terminal"),
    ("Создать ветку", "Create branch"),
    ("Полный вид", "Full view"),
    ("Режим активности", "Activity view"),
    ("Показать субагентов", "View subagents"),
    ("Открыть вкладку «Изменения»", "Open Changes tab"),
    ("История браузера", "Browser history"),
    ("Переключить панель навигации", "Toggle navigation panel"),
    ("Переключить боковую панель", "Toggle sidebar"),
    ("Новый чат без проекта", "New standalone chat"),
    ("Изменить модель", "Change model"),
    ("Изменить скорость", "Change speed"),
    (
        "Повысить интенсивность рассуждений",
        "Increase reasoning effort",
    ),
    (
        "Понизить интенсивность рассуждений",
        "Decrease reasoning effort",
    ),
    ("Переключить режим планирования", "Toggle plan mode"),
    ("Копировать рабочую папку", "Copy working directory"),
    ("Копировать последний блок кода", "Copy last code block"),
    ("Архивировать чат", "Archive chat"),
    ("Назад", "Go back"),
    ("Вперёд", "Go forward"),
    ("Быстрые действия", "Quick actions"),
    ("Недавние чаты", "Recent chats"),
    ("Показать все чаты", "Show all chats"),
    ("Загрузить ещё чаты", "Load more chats"),
    ("Вкладки браузера", "Browser tabs"),
    (
        "Выберите папку для поиска файлов",
        "Choose a folder to search files",
    ),
    ("Показать все файлы", "Show all files"),
    (
        "В загруженных сообщениях нет полного блока кода.",
        "No complete code block in the loaded messages.",
    ),
    ("Поиск…", "Searching…"),
    (
        "Поиск файлов не удался. Повторите попытку",
        "Unable to search files. Try again",
    ),
    (
        "Поиск чатов, действий и файлов проекта",
        "Search chats, actions, and project files",
    ),
    ("Tab   Сменить область поиска", "Tab   Switch search"),
    ("Открыть файлы", "Open Files"),
    ("Сессия", "Session"),
    ("сессия", "session"),
    ("сегодня", "today"),
    ("Кэш", "Cache"),
    ("Контекст", "Context"),
    ("Контекст · Ctrl+I", "Context · Ctrl+I"),
    ("Прокси", "Proxy"),
    ("Прокси ON", "Proxy ON"),
    ("Прокси OFF", "Proxy OFF"),
    ("Переключить прокси", "Toggle proxy"),
    ("Открыть настройки прайсинга", "Open pricing settings"),
    ("Запись в кэш", "Cache write"),
    ("дн. на $20", "days on $20"),
    ("запр.", "req."),
    ("Сегодня запросов ещё нет", "No requests today"),
    ("Наведите на сегмент", "Hover over a segment"),
    ("Без тарифа", "Unknown tariff"),
    (
        "Дождитесь завершения активного запроса.",
        "Wait for the active request to finish.",
    ),
    ("Прокси не сменил состояние", "Proxy status did not change"),
    (
        "Прокси переключён. Переподключитесь после завершения запроса.",
        "Proxy status changed. Reconnect after the request finishes.",
    ),
    ("Задача", "Task"),
    ("Команда проверки", "Verification command"),
    ("Запустить", "Run"),
    ("Найти или ввести URL", "Search or enter URL"),
    ("Поиск файлов или ввод URL", "Search files or enter a URL"),
    ("Только чтение", "Read-only"),
    ("Стандартный доступ", "Standard access"),
    ("Полный доступ", "Full access"),
    ("Ничего", "None"),
    ("Минимальное", "Minimal"),
    ("Лёгкое", "Light"),
    ("Низкое", "Low"),
    ("Среднее", "Medium"),
    ("Высокое", "High"),
    ("Очень высокое", "Extra High"),
    ("Максимальное", "Maximum"),
    ("Профили", "Profiles"),
    ("MCP · Вкл", "MCP · On"),
    ("MCP · Выкл", "MCP · Off"),
    ("Добавить профиль", "Add profile"),
    ("Имя профиля", "Profile name"),
    ("Идентификатор модели", "Model ID"),
    ("Уровень рассуждений", "Reasoning effort"),
    ("Сохранение…", "Saving…"),
    (
        "Укажите имя профиля и идентификатор модели.",
        "Enter a profile name and model ID.",
    ),
    (
        "Не удалось сохранить профиль. Проверьте имя и доступ к папке профилей.",
        "Could not save the profile. Check the name and access to the profiles folder.",
    ),
    ("Модели", "Models"),
    ("Язык", "Language"),
    (
        "Укажите язык интерфейса клиента.",
        "Choose the language for the client interface.",
    ),
    ("мс", "ms"),
    ("Включить", "Enable"),
    ("Выключить", "Disable"),
    ("Готовится", "Preparing"),
    ("Сменить проект", "Change project"),
    ("Уточнить сейчас", "Steer now"),
    ("Поставить уточнение в очередь", "Queue follow-up"),
    ("Опции сортировки", "Sort options"),
    ("Ветка", "Branch"),
    ("из", "of"),
    (
        "Сервер не прислал предварительный просмотр изменений.",
        "The server did not send a change preview.",
    ),
    ("Доступ к сети", "Network access"),
    ("Запрошен", "Requested"),
    ("Отключён", "Disabled"),
    ("Чтение", "Read"),
    ("Запись", "Write"),
    ("Запрет", "Deny"),
    ("Глубина поиска", "Scan depth"),
    ("Запрошенные разрешения", "Requested permissions"),
    (
        "Разрешить Codex выполнить эту команду?",
        "Allow Codex to run this command?",
    ),
    ("Изменение файлов", "File changes"),
    (
        "Разрешить эти изменения файлов?",
        "Allow these file changes?",
    ),
    (
        "Доступ на запись до конца сессии",
        "Write access for the session",
    ),
    ("Изменение файла", "File change"),
    ("Запрос разрешений", "Permission request"),
    (
        "Выдать эти разрешения на один ход?",
        "Grant these permissions for one turn?",
    ),
    (
        "Разрешить это сетевое подключение?",
        "Allow this network connection?",
    ),
    (
        "Разрешить Codex подключиться к {}?",
        "Allow Codex to connect to {}?",
    ),
    ("Адрес", "Address"),
    (
        "Ожидающие запросы к этому адресу могут использовать это разрешение.",
        "Pending requests to this address can use this permission.",
    ),
    ("Требуется подтверждение", "Confirmation required"),
    ("Выполнить эту команду?", "Run this command?"),
    ("Ввод в терминал", "Terminal input"),
    (
        "Разрешить отправку этого ввода в терминал?",
        "Allow sending this input to the terminal?",
    ),
    ("Рабочая папка", "Working directory"),
    ("Окружение", "Environment"),
    (
        "Сохранить эти разрешения до конца сессии.",
        "Keep these permissions for the rest of the session.",
    ),
    (
        "Разрешить изменения этих файлов до конца сессии.",
        "Allow changes to these files for the rest of the session.",
    ),
    (
        "Разрешить совпадающие команды до конца сессии.",
        "Allow matching commands for the rest of the session.",
    ),
    (
        "Разрешить подключения к этому адресу до конца сессии.",
        "Allow connections to this address for the rest of the session.",
    ),
    ("Разрешить на этот ход", "Allow for this turn"),
    ("Выдать запрошенный доступ", "Grant requested access"),
    ("Разрешить один раз", "Allow once"),
    ("Отменить ход", "Cancel turn"),
    ("Отклонить", "Decline"),
    (
        "Показаны последние журналы · {}",
        "Showing latest logs · {}",
    ),
    (
        "Лимит чтения журналов · 64 МиБ за цикл",
        "Log read limit · 64 MiB per scan",
    ),
    (
        "Лимит памяти для неполных строк · 4 МиБ",
        "Memory limit for partial lines · 4 MiB",
    ),
    ("Осталось {}%", "{}% left"),
    ("Сброс {}", "Resets {}"),
    ("Недельный лимит", "Weekly"),
    ("Суточный лимит", "Daily quota"),
    ("{} ч", "{}-hour"),
    ("{} мин", "{}-minute"),
    ("Отметить чаты прочитанными · {}?", "Mark {} chats as read?"),
    (
        "Изменения в {} будут потеряны.",
        "Your changes to {} will be lost.",
    ),
    ("Не найден relay_proxy.py", "relay_proxy.py was not found"),
    ("Вид · Alt+V", "View · Alt+V"),
    ("Загрузки · Ожидание", "Downloads · Waiting"),
    (
        "Откройте ChatGPT и выберите «Рабочая среда → Облако»",
        "Open ChatGPT and choose Work in → Cloud",
    ),
    (
        "Временный чат · Переписка и черновик не сохранятся.",
        "Temporary · Chat and draft won’t be saved to history.",
    ),
    (
        "Перетаскивайте чаты внутри группы, чтобы менять порядок.",
        "Drag chats within a group to reorder them.",
    ),
    ("Работайте в проекте", "Work in a project"),
    ("Предпросмотр", "Preview"),
    ("Рассуждение", "Reasoning"),
    ("Вы", "You"),
    ("Активно", "Active"),
    ("Готово", "Done"),
    ("Выполнена команда {}", "Ran command {}"),
    ("Выполняется команда {}", "Running command {}"),
    (
        "Не удалось выполнить команду {}",
        "Failed to run command {}",
    ),
    ("Выполнено {}", "Ran {} commands"),
    ("Выполнена {} команда", "Ran {} command"),
    ("Отредактировано {}", "Edited {} files"),
    ("Отредактирован {} файл", "Edited {} file"),
    ("Редактирование {}", "Editing {}"),
    ("Редактирование {}", "Edited {}"),
    ("Изменения не применены", "File changes not applied"),
    ("Просмотрено {}", "Viewed {}"),
    ("Просмотрено {}", "Viewed {} images"),
    ("Просмотрено {} изображение", "Viewed {} image"),
    ("Действия · {}", "{} steps"),
    ("Действие · {} шаг", "{} step"),
    ("{} начал работу", "{} started"),
    ("{} начинает работу", "{} starting"),
    ("и", "and"),
    ("{} завершил работу", "{} finished"),
    ("{} завершили работу", "{} finished working"),
    ("{} остановлен", "{} interrupted"),
    ("{} закрыт", "{} closed"),
    ("{} продолжает работу", "{} resumed"),
    ("Ожидание · {}", "Waiting for {}"),
    ("Ожидание завершено · {}", "Waited for {}"),
    ("Ожидание завершено", "Wait completed"),
    ("Обновлено", "Updated"),
    ("Добавить", "Add"),
    ("Плагины", "Plugins"),
    (
        "Прикрепите файлы к сообщению",
        "Attach files to this message",
    ),
    (
        "Поставьте цель, к которой будете двигаться",
        "Set a goal to work toward",
    ),
    (
        "Спланируйте изменения перед выполнением",
        "Plan changes before making them",
    ),
    (
        "Задайте уточнение в боковой панели",
        "Ask a follow-up in the side panel",
    ),
    ("Сообщение отправлено агенту {}", "Message sent to {}"),
    ("Обновление от 1 агента", "Update from 1 agent"),
    ("Аватар", "Avatar"),
    ("Выбрать изображение…", "Choose image…"),
    ("Сбросить аватар", "Reset avatar"),
    ("Цвет инициалов", "Initials background"),
    ("Подготовка аватара…", "Preparing avatar…"),
    (
        "Не удалось открыть изображение. Выберите файл PNG, JPEG или WebP до 32 МБ.",
        "Could not open the image. Choose a PNG, JPEG, or WebP file up to 32 MB.",
    ),
    ("Не удалось сохранить аватар.", "Could not save the avatar."),
    ("Синий", "Blue"),
    ("Графит", "Graphite"),
    ("Сливовый", "Plum"),
    ("Бордовый", "Burgundy"),
    ("Бирюзовый", "Teal"),
    ("Охра", "Ochre"),
    ("Поиск сочетаний клавиш", "Search shortcuts"),
    ("Поиск по нажатию клавиш", "Search by keystrokes"),
    ("Сбросить все", "Reset all"),
    ("Восстановить все сочетания по умолчанию", "Reset all to defaults"),
    ("Сочетания клавиш не найдены", "No matching shortcuts"),
    ("Открыть папку загрузок", "Open Downloads folder"),
    ("Очистить список", "Clear list"),
    ("Загрузок пока нет", "No downloads yet"),
    ("Уведомлять о завершении ответа", "Turn completion notifications"),
    ("Уведомлять о запросах разрешений", "Enable permission notifications"),
    ("Мигать кнопкой на панели задач", "Flash the taskbar"),
    ("Показывать заголовки чатов", "Show chat titles"),
    ("Автоэскалация по тесту", "Escalate automatically based on tests"),
    ("3 попытки с выбором лучшей", "Choose the best of 3 attempts"),
    ("Список субагентов · {}", "Listed {}"),
    ("Обновлено · {}", "Updated {}"),
    ("Использован инструмент {}", "Used {}"),
    ("Вызов инструмента {}", "Using {}"),
    ("Пауза {}", "Waited {}"),
    ("Поиск · {}", "Searched {}"),
    ("Поиск в интернете", "Searched the web"),
    ("Открыто {}", "Opened {}"),
    ("Прочитано {}", "Read {}"),
    ("Чтение {}", "Reading {}"),
    ("Сбой инструмента {}", "Failed to use {}"),
    ("Код выхода {}", "Exit code {}"),
    ("Успешно", "Success"),
    ("Успех", "Success"),
    ("Завершившие работу · {}", "Completed · {}"),
    ("Ожидание", "Waiting"),
    ("Ожидание · {}", "Waiting · {}"),
    ("Остановлен", "Interrupted"),
    ("Закрыт", "Closed"),
    ("Загрузка субагентов…", "Loading subagents…"),
    ("Нет активных субагентов", "No active subagents"),
    ("Нет субагентов", "No subagents"),
    ("Активно · {}", "Active · {}"),
    ("К списку субагентов", "Back to subagents"),
    (
        "Показана часть списка субагентов.",
        "Showing part of the subagent list.",
    ),
    (
        "Некоторые сведения о субагентах недоступны.",
        "Some subagent details are unavailable.",
    ),
    (
        "История субагента недоступна.",
        "The subagent’s conversation is unavailable.",
    ),
    (
        "Показаны последние доступные сообщения.",
        "Showing the latest available messages.",
    ),
    ("Командная строка", "Shell"),
    ("Копировать команду и вывод", "Copy command and output"),
    ("Нет вывода", "No output"),
    (
        "Ссылка не указывает на файл в текущем проекте.",
        "This link does not point to a file in the current project.",
    ),
    (
        "Не удалось открыть локальный файл для предпросмотра.",
        "Could not open the local file for preview.",
    ),
    ("Клиент Codex", "Codex app"),
    (
        "Открыть установленный Codex",
        "Open the installed Codex app",
    ),
    ("Чтение файлов", "Reading files"),
    ("Файлы прочитаны", "Read files"),
    (
        "Чтение файлов и выполнение команд",
        "Reading files and running commands",
    ),
    (
        "Прочитаны файлы и выполнена команда",
        "Read files and ran a command",
    ),
    (
        "Прочитаны файлы и выполнены команды",
        "Read files and ran commands",
    ),
    ("Выполнены команды", "Ran commands"),
    ("Выполняются команды", "Running commands"),
    ("Субагент", "Subagent"),
    ("Открыть изображение", "Open image"),
    ("Изображение недоступно", "Image unavailable"),
    ("Создание изображения", "Generating image"),
    ("Изображение создано", "Generated an image"),
    ("Не удалось создать изображение", "Image generation failed"),
    ("Предыдущее изображение", "Previous image"),
    ("Следующее изображение", "Next image"),
    ("По размеру окна", "Fit"),
    ("Копировать изображение  Ctrl+C", "Copy image  Ctrl+C"),
    (
        "Сохранить изображение как…  Ctrl+S",
        "Save image as…  Ctrl+S",
    ),
    ("Изображение скопировано", "Image copied"),
    ("Путь скопирован", "Copied path"),
    ("Файл не найден", "File not found"),
    ("Проверка завершена", "Review complete"),
    (
        "Контекст автоматически сжат",
        "Context automatically compacted",
    ),
    ("Показать изменения", "View changes"),
    ("Выполняется", "Running"),
    ("Ошибка", "Failed"),
    ("Результат", "Result"),
    ("Основной", "Primary"),
    ("Заблокировано", "Blocked"),
    ("Завершено", "Complete"),
    ("Цель", "Goal"),
    ("Приостановить", "Pause"),
    ("На паузе", "Paused"),
    ("Продолжить", "Resume"),
    ("Отправить по Enter", "Send on Enter"),
    ("Файл проекта", "Project file"),
    ("Нет подключённых серверов MCP", "No MCP servers connected"),
    ("Свободно", "Available"),
    ("{} начали работу", "{} started working"),
    ("Использовал интеграцию {}", "Used {} integration"),
    ("Добавление", "Added"),
    ("Удаление", "Deleted"),
    ("Перемещение", "Moved"),
    ("Повторить изменения", "Reapply"),
    ("Показать изменённые файлы", "View changed files"),
    ("Свернуть файлы", "Collapse files"),
    ("Развернуть файлы", "Expand files"),
    ("Частично", "Partial"),
    ("Показать меньше файлов", "Show fewer files"),
    ("Показать ещё {} файлов", "Show {} more files"),
    ("Пропущено файлов: {}", "{} files omitted"),
    ("Показать все источники", "View all sources"),
    ("Проверка изменений…", "Checking changes…"),
    ("Что будем создавать?", "What will we build?"),
    ("Поручите что угодно", "Ask anything"),
    ("Этот компьютер", "This computer"),
    ("Подробности запроса", "Request details"),
    ("Роль", "Role"),
    ("Время отправки", "Timestamp"),
    ("Длительность", "Duration"),
    ("Всего токенов", "Total tokens"),
    ("Входные токены", "Input tokens"),
    ("Кэшировано", "Cached input"),
    ("Выходные токены", "Output tokens"),
    ("Токены рассуждений", "Reasoning tokens"),
    ("Активность шага", "Turn activity"),
    ("Команды", "Commands"),
    ("Правки файлов", "Edited files"),
    ("Вызовы инструментов", "Tool calls"),
    ("Идентификаторы", "Identifiers"),
    ("Копировать сводку", "Copy details"),
    ("Сообщение не найдено", "Message not found"),
    ("Пользователь", "User"),
    ("Ассистент", "Assistant"),
    ("Нет данных о токенах", "No token data"),
    ("Быстрее расходует лимит", "Consumes usage faster"),
    ("Сбросить настройки", "Reset to default"),
    ("Выбрать модель", "Select model"),
    ("Файлы и папки", "Files and folders"),
    ("Режим планирования включен", "Plan mode is on"),
    ("Включить режим «План»", "Turn plan mode on"),
    ("Выключить режим «План»", "Turn plan mode off"),
    ("Четкая цель", "Clear goal"),
    ("Управление плагинами…", "Manage plugins…"),
    ("Управление скиллами…", "Manage skills…"),
    ("Плагины и MCP", "Plugins & MCP"),
    ("Приложения", "Apps"),
    ("Компьютер", "Computer Use"),
    ("Агенты", "Agents"),
    ("Файлы и чаты", "Files and chats"),
    (
        "Введите запрос для поиска файлов или чатов",
        "Type to search files or chats",
    ),
    ("Встроенный", "Built-in"),
    ("Локальный файл", "Local file"),
    ("Из", "From"),
    ("Установлено администратором", "Admin installed"),
    ("Установленные плагины", "Installed plugins"),
    ("Подключённые приложения", "Connected apps"),
    ("Серверы", "Servers"),
    ("Из плагинов", "From plugins"),
    ("Личные", "Personal"),
    ("Проект", "Project"),
    ("Системные", "System"),
    ("Управляемые", "Managed"),
    ("Использовать", "Use"),
    ("Использовать скилл", "Use skill"),
    ("Рисовать", "Sketch"),
    ("Нарисовать эскиз", "Draw a sketch"),
    ("Прикрепить эскиз", "Attach sketch"),
    ("Режимы", "Modes"),
    ("Папка", "Folder"),
    ("Использовать плагин", "Use plugin"),
    ("Инструкции", "Instructions"),
    ("Загрузка инструкций…", "Loading instructions…"),
    ("Перезагрузка…", "Reloading…"),
    ("Нет доступных скиллов", "No skills found"),
    ("Нет включённых приложений или плагинов", "No apps or plugins enabled"),
    ("Поиск серверов MCP", "Search MCP servers"),
    ("Поиск инструментов", "Search tools"),
    ("Навыки", "Skills"),
    ("Настроить", "Customize"),
    ("Чат", "Chat"),
    ("Рекомендуемые", "Suggested"),
    ("Подсказки адреса", "Address suggestions"),
    ("Проверка обновлений…", "Checking for updates…"),
    ("Среда выполнения app-server", "app-server runtime"),
    ("Текущее подключение", "Current connection"),
    ("Найти WSL/SSH", "Scan WSL/SSH"),
    ("Подключить", "Connect"),
    ("Подключить SSH", "Connect SSH"),
    ("Обновления и диагностика", "Updates & diagnostics"),
    ("Обновление RCodex", "RCodex update"),
    ("Проверить", "Check"),
    ("Диагностический отчёт", "Diagnostic report"),
    (
        "Сохранить сводку состояния и last-error.txt + вызвать feedback/save.",
        "Save state summary and last-error.txt + invoke feedback/save.",
    ),
    ("Экспорт", "Export"),
    ("Новая задача по расписанию", "New scheduled task"),
    ("Активные автоматизации", "Active automations"),
    ("Нет задач", "No tasks"),
    (
        "Создай задачу выше — RCodex выполнит её автоматически, пока открыт.",
        "Create a task above — RCodex runs it automatically while open.",
    ),
    ("Нет сообщений", "No messages"),
    (
        "Результаты запущенных задач появятся здесь.",
        "Results from executed tasks will appear here.",
    ),
    ("Пауза", "Pause"),
    ("Прочитать всё", "Mark all read"),
    ("Статус", "Status"),
    ("Маркетплейсы", "Marketplaces"),
    ("Обновить все", "Update all"),
    ("Сверить", "Reconcile"),
    ("Ошибка маркетплейса", "Marketplace error"),
    ("Подключение к codex app-server…", "Connecting to codex app-server…"),
    ("Загрузка маркетплейсов…", "Loading marketplaces…"),
    (
        "Маркетплейсы не найдены. Добавьте owner/repo или локальный путь, либо нажмите «Обновить».",
        "No marketplaces found. Add owner/repo or a local path, or click Refresh.",
    ),
    ("Список маркетплейсов пуст", "No marketplaces"),
    ("Каталог плагинов", "Plugin catalog"),
    ("Загрузка каталога плагинов…", "Loading plugin catalog…"),
    (
        "В подключённых маркетплейсах нет доступных плагинов.",
        "No plugins available in connected marketplaces.",
    ),
    ("Каталог пуст", "Catalog is empty"),
    ("Установлен · отключён", "Installed · disabled"),
    ("Установить", "Install"),
    ("Подробно", "Details"),
    ("Инфо", "Info"),
    ("Добавить MCP-сервер", "Add MCP server"),
    ("Дополнительные папки навыков", "Extra skill roots"),
    ("Дополнительные папки не добавлены", "No extra folders added"),
    (
        "Стандартные папки (проект, CODEX_HOME/skills, ~/.agents/skills и плагины) подключаются автоматически.",
        "Standard folders (project, CODEX_HOME/skills, ~/.agents/skills, and plugins) load automatically.",
    ),
    ("Убрать", "Remove"),
    ("Подключённые сейчас папки навыков", "Currently loaded skill folders"),
    ("Заблокированное действие Guardian", "Guardian-blocked action"),
    (
        "Разрешить выполнение действия в последнем предупреждении.",
        "Allow the action from the latest warning.",
    ),
    ("Одобрить", "Approve"),
    ("Проверка готовности песочницы Codex.", "Checking Codex sandbox readiness."),
    ("Провайдеры моделей", "Model providers"),
    ("Нет сохранённых провайдеров", "No saved providers"),
    ("Экспериментальные флаги", "Experimental features"),
    ("Нет экспериментальных флагов", "No experimental features"),
    ("Нет настроенных хуков", "No hooks configured"),
    ("Импорт из Claude Code / Cursor", "Import from Claude Code / Cursor"),
    (
        "Импорт инструкций, скиллов, плагинов и хуков",
        "Import instructions, skills, plugins, and hooks",
    ),
    ("История импорта", "Import history"),
    ("Найти", "Detect"),
    ("Импортировать всё", "Import all"),
    ("Выход из аккаунта", "Sign out"),
    (
        "Завершить текущую сессию Codex и очистить состояние окна.",
        "End the current Codex session and clear window state.",
    ),
    ("Выйти", "Sign out"),
    ("Ожидание входа…", "Waiting for sign-in…"),
    (
        "Отменить текущий запрос авторизации в браузере.",
        "Cancel the pending browser authorization request.",
    ),
    ("Fetch (получить ссылки)", "Fetch (update refs)"),
    (
        "Обновить информацию об удалённых ветках без слияния.",
        "Refresh remote branch refs without merging.",
    ),
    (
        "Безопасно подтянуть изменения с удалённой ветки.",
        "Safely fast-forward from the remote branch.",
    ),
    ("Stash (спрятать изменения)", "Stash (save changes)"),
    (
        "Сохранить текущие незакоммиченные правки во временный стек.",
        "Save uncommitted changes onto the stash stack.",
    ),
    ("Stash Pop (вернуть)", "Stash Pop (restore)"),
    ("Восстановить последнее сохранение из stash.", "Restore the latest stash entry."),
    (
        "Открыть PR текущей ветки или проверить статус через gh.",
        "Open the current branch's PR or check status via gh.",
    ),
    ("Открыть PR", "Open PR"),
    ("Создать Draft PR", "Create Draft PR"),
    (
        "Создать черновик Pull Request для текущей ветки через gh.",
        "Create a draft Pull Request for the current branch via gh.",
    ),
    ("Создать PR", "Create PR"),
    ("Открыть папку шаблонов", "Open templates folder"),
    (
        "Глобальные пользовательские .md-шаблоны для меню /",
        "Global custom .md templates for the / menu",
    ),
    ("Точно удалить?", "Really delete?"),
    ("Превью", "Preview"),
    ("Превью в WebView2", "Preview in WebView2"),
    ("Собрать через tectonic / pdflatex", "Compile with tectonic / pdflatex"),
    ("Откатить до этого хода", "Revert to this turn"),
    ("Открыть в VS Code", "Open in VS Code"),
    ("Открыть в Проводнике", "Open in Explorer"),
    ("Действия и панели", "Actions and panels"),
    ("предпросмотр", "preview"),
    ("Пустой файл", "Empty file"),
    ("Перетащите файлы или изображения", "Drop files or images"),
    ("Прайсинг моделей HUD", "HUD model pricing"),
    ("Официальные цены", "Official rates"),
    ("Пользовательские цены", "Custom rates"),
    ("Сколько сэкономил", "Estimated savings"),
    ("Сегодня:", "Today:"),
    ("Сессия:", "Session:"),
    ("Ввод $", "Input $"),
    ("Выход $", "Output $"),
    ("Чтение кэша $", "Cache read $"),
    ("Запись в кэш $", "Cache write $"),
    ("Шаблон артефакта:", "Artifact template:"),
    ("Подготовка предпросмотра Office…", "Preparing Office preview…"),
    ("Загрузить", "Upload"),
    ("Вызов инструмента / чтение ресурса MCP", "Call MCP tool / read resource"),
    ("Вызвать", "Call"),
    ("Ресурс", "Resource"),
    ("Последний ответ MCP", "Last MCP output"),
    ("Возможности провайдера", "Provider capabilities"),
    ("Профиль Daily и Computer Use", "Daily profile & Computer Use"),
    ("Разрешить cua_repl / node_repl в Daily", "Allow cua_repl / node_repl in Daily"),
    (
        "Применяется после переподключения профиля.",
        "Takes effect after reconnecting the profile.",
    ),
    (
        "cua_repl и node_repl разрешены в Daily (перезапустите профиль)",
        "cua_repl and node_repl allowed in Daily (reconnect profile)",
    ),
    (
        "cua_repl и node_repl отключены в Daily (перезапустите профиль)",
        "cua_repl and node_repl disabled in Daily (reconnect profile)",
    ),
    (
        "Нет разрешённых приложений Computer Use",
        "No allowed Computer Use apps",
    ),
    (
        "Добавьте имя окна или процесса для автодопуска.",
        "Add a window or process name to allow.",
    ),
    ("Разрешено для Computer Use", "Allowed for Computer Use"),
    ("Завершено", "Ended"),
    ("Доступна новая версия", "Update available"),
    ("текущая", "current"),
    ("У вас последняя версия", "You are up to date"),
    ("Сохранено", "Saved"),
    ("Компиляция LaTeX…", "Compiling LaTeX…"),
    (
        "Не найден tectonic / pdflatex или ошибка сборки LaTeX.",
        "tectonic / pdflatex not found or LaTeX build failed.",
    ),
    ("Собран PDF", "Built PDF"),
    ("Подключён", "Connected"),
    (
        "Выключен (универсальный провайдер из config.toml / RCODEX_PROXY_URL)",
        "Off (universal provider from config.toml / RCODEX_PROXY_URL)",
    ),
    ("Каждые", "Every"),
    ("плагинов", "plugins"),
    ("Найдено элементов", "Items found"),
    ("Отменить локальные изменения в", "Discard local changes in"),
    (
        "через git restore. Это действие нельзя отменить.",
        "via git restore. This action cannot be undone.",
    ),
    ("В списке CUA", "In CUA allowlist"),
    ("Запрос Computer Use / cua_repl", "Computer Use / cua_repl request"),
    ("Название задачи", "Task name"),
    ("Промпт по расписанию…", "Scheduled prompt…"),
    ("Текстовый документ", "Text document"),
    ("Таблица с разделителями", "Delimited text"),
    ("Файл данных", "Data file"),
    ("Веб-исходник", "Web source"),
    ("Исходный код", "Source code"),
    ("Изображение", "Image"),
    ("Документ PDF", "PDF document"),
    ("Документ", "Document"),
    ("Презентация", "Presentation"),
    ("Таблица", "Spreadsheet"),
    ("Видео", "Video"),
    ("Аудио", "Audio"),
    ("Архив", "Archive file"),
    ("Показать в папке", "Show in folder"),
    ("Выбрать, где открыть", "Choose where to open"),
    ("Серверы, настроенные в Codex", "Servers configured in Codex"),
    (
        "Перезагрузить конфигурацию серверов MCP для этой сессии Codex? Это может переподключить настроенные инструменты.",
        "Reload MCP server configuration for this Codex session? This can reconnect configured tools.",
    ),
    ("Ещё действия", "More actions"),
    ("Забрать", "Fetch"),
    ("Обновить (--ff-only)", "Pull (--ff-only)"),
    ("Обновить", "Pull"),
    ("В stash", "Stash"),
    ("Вернуть из stash", "Pop"),
    ("Скопировано", "Copied"),
    ("Предпросмотр diff недоступен", "No diff preview available"),
    ("Копировать diff", "Copy diff"),
    ("Копировать сообщение", "Copy message"),
    ("Добавить в черновик", "Add to draft"),
    ("Копировать имя инструмента", "Copy tool name"),
    ("Перейти к строке  Ctrl+L", "Go to line  Ctrl+L"),
    ("Просмотреть изображение", "View image"),
    (
        "Применить изменения этого сообщения к рабочей папке. Индексированные изменения останутся в индексе, чат сохранится.",
        "Apply this message’s changes to the working tree. Staged changes stay in the index and the chat is preserved.",
    ),
    ("Нет изменений", "No changes"),
    ("Закрыть боковой чат", "Close side chat"),
    (
        "Задайте уточняющий вопрос здесь, не прерывая основной чат.",
        "Ask a follow-up here without interrupting the main chat.",
    ),
    ("Закрыть поиск  Esc", "Close find  Esc"),
    ("Предыдущий результат  Shift+Enter", "Previous result  Shift+Enter"),
    ("Следующий результат  Enter", "Next result  Enter"),
    ("Загрузка веток…", "Loading branches…"),
    (
        "Обновляет локальный checkout. Другие окна этого проекта увидят те же файлы.",
        "Updates the local checkout. Other windows using this project will see the same files.",
    ),
    ("Копировать ответ", "Copy response"),
    ("В черновик  Enter", "Transcribe to draft  Enter"),
    ("Перейти в чат  Alt+L", "Focus Chat  Alt+L"),
    (
        "Codex ищет в основной папке файлы AGENTS.md, config.toml и файлы навыков",
        "Codex looks in the primary folder for AGENTS.md, config.toml, and skill files",
    ),
    ("Убрать папку", "Remove folder"),
    ("Предпросмотр сообщения в очереди", "Preview queued message"),
    ("Действия с сообщением в очереди", "Queued message actions"),
    ("Добавить в чат  Ctrl+Enter", "Add to chat  Ctrl+Enter"),
    ("Отправить в новый чат  Ctrl+Enter", "Send in new chat  Ctrl+Enter"),
    ("Сбросить по умолчанию", "Restore default"),
    ("Изменить горячую клавишу", "Edit shortcut"),
    ("С учётом регистра", "Match case"),
    ("Завершить сессию терминала", "End terminal session"),
    ("Задайте уточняющий вопрос", "Ask a follow-up"),
    ("команда аргументы… ИЛИ https://…", "command args… OR https://…"),
    ("имя_инструмента ИЛИ resource://uri", "tool_name OR resource://uri"),
    ("owner/repo или локальный путь", "owner/repo or local path"),
    ("user@host или алиас ~/.ssh/config", "user@host or ~/.ssh/config alias"),
    (
        "cua_repl и node_repl отключены в Daily (перезапустите профиль)",
        "cua_repl and node_repl disabled in Daily (restart profile)",
    ),
    (
        "cua_repl и node_repl разрешены в Daily (перезапустите профиль)",
        "cua_repl and node_repl allowed in Daily (restart profile)",
    ),
    (
        "В подключённых маркетплейсах нет доступных плагинов.",
        "No available plugins in connected marketplaces.",
    ),
    (
        "Выключен (универсальный провайдер из config.toml / RCODEX_PROXY_URL)",
        "Off (universal provider from config.toml / RCODEX_PROXY_URL)",
    ),
    (
        "Добавьте имя окна или процесса для автодопуска.",
        "Add a window or process name to allow automatically.",
    ),
    (
        "Импорт инструкций, скиллов, плагинов и хуков",
        "Import instructions, skills, plugins, and hooks",
    ),
    (
        "Маркетплейсы не найдены. Добавьте owner/repo или локальный путь, либо нажмите «Обновить».",
        "No marketplaces found. Add owner/repo or a local path, or click Refresh.",
    ),
    (
        "Не найден tectonic / pdflatex или ошибка сборки LaTeX.",
        "tectonic / pdflatex not found or LaTeX build failed.",
    ),
    (
        "Нет разрешённых приложений Computer Use",
        "No Computer Use allowed apps",
    ),
    (
        "Применяется после переподключения профиля.",
        "Takes effect after reconnecting the profile.",
    ),
    (
        "Разрешить выполнение действия в последнем предупреждении.",
        "Allow the action from the latest warning.",
    ),
    (
        "Результаты запущенных задач появятся здесь.",
        "Completed automation results will appear here.",
    ),
    (
        "Создай задачу выше — RCodex выполнит её автоматически, пока открыт.",
        "Create a task above — RCodex runs it automatically while open.",
    ),
    (
        "Сохранить сводку состояния и last-error.txt + вызвать feedback/save.",
        "Save status summary and last-error.txt + call feedback/save.",
    ),
    (
        "Стандартные папки (проект, CODEX_HOME/skills, ~/.agents/skills и плагины) подключаются автоматически.",
        "Standard roots (project, CODEX_HOME/skills, ~/.agents/skills, and plugins) load automatically.",
    ),
    (
        "Безопасность и корпоративные функции",
        "Security & workspace features",
    ),
    ("Последний ответ сервера", "Latest server response"),
    ("Настройки безопасности", "Security setup"),
    (
        "Проверить состояние account/securitySetup/read.",
        "Check account/securitySetup/read status.",
    ),
    (
        "Сообщения рабочего пространства",
        "Workspace messages",
    ),
    (
        "Запросить уведомления организации (account/workspaceMessages/read).",
        "Fetch organization notices (account/workspaceMessages/read).",
    ),
    (
        "Статус account/gatewayOAuth не запрашивался.",
        "account/gatewayOAuth status has not been checked yet.",
    ),
    (
        "Сессии и вложения app-server",
        "app-server sessions & attachments",
    ),
    ("Загруженные сессии", "Loaded sessions"),
    (
        "Нажмите «Обновить», чтобы запросить активные сессии в памяти.",
        "Click Refresh to query active sessions in memory.",
    ),
    ("Вложения текущего чата", "Current chat attachments"),
    (
        "Запросить постоянные вложения через thread/attachment/list.",
        "Query persistent attachments via thread/attachment/list.",
    ),
    ("Общие плагины", "Shared plugins"),
    ("Поделиться плагинами", "Plugin sharing"),
    (
        "Запросить список опубликованных/общих плагинов (plugin/share/list).",
        "List published/shared plugins (plugin/share/list).",
    ),
    ("Команда shell или exec…", "Shell or exec command…"),
    ("Команда shell или exec", "Shell or exec command"),
    ("Путь для fs/*…", "Path for fs/*…"),
    ("Путь для fs/*", "Path for fs/*"),
    ("Путь к плагину…", "Plugin path…"),
    ("Путь к плагину", "Plugin path"),
    ("Запрос кредитов", "Credits nudge"),
    (
        "Отправить напоминание администратору о пополнении кредитов.",
        "Send a reminder email to your admin to add credits.",
    ),
    ("Элементы", "Items"),
    ("В чате", "In chat"),
    ("Список", "List"),
        ("Опубликовать", "Publish"),
    ("В список", "Make listed"),
    ("Скрыть", "Hide"),
    ("Отметить просмотренным", "Mark viewed"),
    ("Снять отметку просмотра", "Mark unviewed"),
    ("Открыть строку", "Open line"),
    ("Добавить папку", "Add folder"),
    ("Добавьте папки, которые Codex может читать и редактировать", "Add folders Codex can read and edit"),
    ("Ответить на вопрос", "Answer question"),
    ("Изменения синхронизируются со списком проектов в локальном приложении Codex.", "Changes sync with the project list in your local Codex app."),
    ("Проверяю рабочее дерево…", "Checking the working tree…"),
    ("Сообщение коммита", "Commit message"),
    ("Сообщение коммита (оставьте пустым для генерации)…", "Commit message (leave blank to generate)…"),
    ("Коммит в", "Commit to"),
    ("Сравнение коммитов…", "Comparing commits…"),
    ("Создать цель", "Create a goal"),
    ("Сбросить заметки?", "Discard annotations?"),
    ("Редактировать предложенный план", "Edit proposed plan"),
    ("Редактировать сообщение в очереди", "Edit queued message"),
    ("Пусто", "Empty"),
    ("Фильтр файлов", "Filter files"),
    ("Фильтр списка", "Filter list"),
    ("Найти на странице…", "Find in page…"),
    ("Сгенерированные файлы скрыты", "Generated files are hidden"),
    ("Задайте цель для чата. Codex будет работать, пока не выполнит её, не достигнет лимита или вы не поставите на паузу.", "Give this chat an objective. Codex can keep working until it completes the goal, reaches a limit, or you pause it."),
    ("Хуки", "Hooks"),
    ("Включить неиндексированные изменения", "Include unstaged changes"),
    ("Интервал (мин)", "Interval minutes"),
    ("Последнее", "Latest"),
    ("Сделать основной", "Make primary"),
    ("Имя новой ветки", "New branch name"),
    ("Нет активности", "No activity reported"),
    ("Подходящих шрифтов нет", "No matching fonts"),
    ("В обзор помещается только часть этого diff.", "Only part of this diff fits in the review."),
    ("Открытие…", "Opening…"),
    ("Нажмите", "Press"),
    ("Нажмите сочетание для поиска", "Press shortcut to search"),
    ("Удалить локальный проект", "Remove local project"),
    ("Ответить…", "Reply…"),
    ("Сбросить все горячие клавиши?", "Reset all keyboard shortcuts?"),
    ("Комментарий к ревью", "Review comment"),
    ("Проверьте ваши ответы", "Review your answers"),
    ("Сохраняет текущий текст в новый файл. Правки в исходной вкладке останутся без изменений.", "Saves the current text in a new file. Edits in the original tab stay as they are."),
    ("Поиск по чату…", "Search chat…"),
    ("Поиск установленных шрифтов", "Search installed fonts"),
    ("Поиск горячих клавиш", "Search keyboard shortcuts"),
    ("Сначала отправьте сообщение, чтобы создать чат перед добавлением цели.", "Send a first message to create a chat before adding a goal."),
    ("Показан неполный список. Уточните поиск.", "Showing a partial list. Narrow your search."),
    ("Звук", "Sound"),
    ("Исходные папки", "Source folders"),
    ("Запуск диктовки…", "Starting dictation…"),
    ("Предложенный промпт", "Suggested prompt"),
    ("Чат или diff изменились. Скопируйте этот комментарий и выберите строки заново.", "The chat or diff changed. Copy this comment and select the lines again."),
    ("Сообщение изменилось или уже отправлено. Черновик правки не будет применён.", "The message changed or has already been sent. Your draft edit will not be applied."),
    ("План или чат больше недоступны. Закройте окно и проверьте последний ответ.", "The plan or chat is no longer available. Close this dialog and check the latest reply."),
    ("Это сообщение в очереди недоступно.", "This queued message is unavailable."),
    ("Это восстановит значения по умолчанию для всех горячих клавиш, включая скрытые.", "This restores the defaults for every shortcut, including hidden shortcuts."),
    ("Расшифровка…", "Transcribing…"),
    ("Попробовать", "Try it out"),
    ("Голосовой клип", "Voice clip"),
    ("Работаю…", "Working…"),
    ("Да, выполнить этот план", "Yes, implement this plan"),
    ("Нужен ваш ответ", "Your input is needed"),
    ("Прочесть", "Read file"),
    ("Изменено файлов", "Files changed"),
    ("Следить", "Watch"),
    ("Не следить", "Unwatch"),
    ("Установка", "Installing"),
    ("Запуск OAuth", "Starting OAuth"),
    ("Импорт настроек внешних агентов…", "Importing external agent configs…"),
    ("Неверный JSON аргументов", "Invalid JSON args"),
    ("Список приложений Computer-Use сохранён.", "Computer-Use allowlist saved."),
    ("Плагин установлен", "Plugin installed"),
    ("Плагин удалён", "Plugin removed"),
    ("Плагины сверены.", "Plugins reconciled."),
    ("Маркетплейс добавлен", "Marketplace added"),
    ("Маркетплейс удалён", "Marketplace removed"),
    ("Маркетплейсы обновлены.", "Marketplaces updated."),
    ("Данные приложения загружены.", "App details loaded."),
    ("Открыт вход OAuth", "Opened OAuth login"),
    ("Запущен вход OAuth", "OAuth login initiated"),
    ("Провайдер по умолчанию", "Default provider"),
    ("Настройки провайдера сохранены.", "Provider settings saved."),
    ("Дополнительные папки навыков обновлены.", "Extra skill roots updated."),
    ("Запущена настройка Windows Sandbox.", "Windows Sandbox setup started."),
    ("Импорт внешних настроек завершён.", "External config import completed."),
    ("Диагностический пакет сохранён.", "Diagnostic feedback bundle saved."),
    ("Диагностический пакет загружен.", "Diagnostic feedback uploaded."),
    ("готово", "done"),
    ("Ресурс MCP прочитан", "Read MCP resource"),
    ("Конфигурация обновлена", "Config updated"),
    ("История импорта записана.", "Import history recorded."),
    ("Процесс завершён", "Process exited"),
    ("Realtime-сессия запущена", "Realtime session started"),
    ("Ошибка Realtime", "Realtime error"),
    ("Realtime закрыт", "Realtime closed"),
    ("Переключено на", "Switched to"),
    ("Не удалось сохранить вкладки браузера.", "Unable to save browser tabs."),
    ("Не удалось удалить сохранённый черновик.", "Unable to remove the saved draft."),
    ("Не удалось подготовить папку экспорта.", "Cannot prepare the export folder."),
    ("Не удалось сохранить Markdown.", "Cannot save Markdown."),
    ("Создано", "Created"),
    ("Не удалось создать файл или папку.", "Could not create file or folder."),
    ("Не удалось создать артефакт.", "Could not create artifact."),
    ("Папка создана:", "Folder created at"),
    ("Завершён", "Exited"),
    ("Не удалось прикрепить изображение из браузера.", "Could not attach the browser image."),
    ("Имя", "Name"),
    ("для принятия", "to accept"),
    ("Выбрать…", "Choose…"),
    ("Выбрать свой звук…", "Choose custom sound…"),
    ("Локальный WAV-файл до 4 МБ", "Local WAV file up to 4 MB"),
    ("Плагин недоступен", "Plugin unavailable"),
    ("Сузьте поиск, чтобы увидеть остальные инструменты.", "Narrow your search to see the remaining tools."),
    ("Хост SSH", "SSH host"),
    ("Промпт", "Prompt"),
    ("Маркетплейс", "Marketplace"),
    ("Имя MCP", "MCP name"),
    ("Команда или URL", "Command or URL"),
    ("Имя сервера", "Server name"),
    ("Инструмент или URI", "Tool or URI"),
    ("Аргументы JSON", "JSON args"),
    ("Папка навыков", "Skill root"),
    ("ID провайдера", "Provider ID"),
    ("Базовый URL", "Base URL"),
    ("Имя приложения", "App name"),
    ("Ввод", "Input"),
    ("В историю", "Inject"),
    ("Точно?", "Sure?"),
    ("Сбросить лимит", "Reset limit"),
    ("Сброс лимита", "Rate limit reset"),
    ("Повторно использует доступный кредит сброса лимита.", "Redeems an available rate-limit reset credit."),
    ("Потратить доступный кредит сброса лимита?", "Consume an available rate-limit reset credit?"),
    ("Подтвердить", "Confirm"),
    ("Укажите абсолютный путь", "Provide an absolute path"),
    ("Сохранено локально (применится при подключении).", "Saved locally (applies on connect)."),
    ("Вложение добавлено", "Attachment added"),
    ("Вложение удалено", "Attachment removed"),
    ("код", "exit"),
    ("Сообщение скрыто.", "Message dismissed."),
    ("MCP OAuth подключён", "MCP OAuth connected"),
    ("Ошибка MCP OAuth", "MCP OAuth failed"),
    ("Ошибка MCP", "MCP error"),
    ("Внешний импорт настроек завершён.", "External agent config import finished."),
    ("Событие MCP", "MCP event"),
    ("Провайдер", "Provider"),
    ("авторизация восстанавливается", "auth recovering"),
    ("авторизация восстановлена", "auth recovered"),
    ("подключено", "connected"),
    ("отключено", "disconnected"),
    ("Снимок страницы слишком велик для аннотирования.", "This page snapshot is too large to annotate."),
    ("Сначала подключитесь к локальному серверу Codex.", "Connect to your local Codex server first."),
    ("Не удалось сохранить настройки:", "Cannot save preferences:"),
    ("Подключение к Codex ещё выполняется.", "Still connecting to Codex."),
    ("Восстановите этот чат, чтобы продолжить.", "Restore this chat to continue."),
    ("Подождите, пока этот чат загрузится.", "Wait for this chat to load."),
    ("Запустите ревью кода в сохранённом чате.", "Start a code review in a saved chat."),
    ("Выберите свободный подключённый чат для ревью.", "Choose an idle, connected chat to start a review."),
    ("Выберите проект перед запуском ревью.", "Choose a project before starting a review."),
    ("Остановите этот ход из окна, в котором он запущен.", "Use the window that started this turn to stop it."),
    ("Не удалось экспортировать этот разговор.", "Cannot export this conversation."),
    ("Песочница", "Sandbox"),
    ("доступных для записи путей обнаружено.", "world-writable path(s) detected."),
    ("Эта скорость недоступна для выбранной модели.", "That speed is unavailable for the selected model."),
    ("Codex не вернул отдельную ветку.", "Codex did not return a distinct branch."),
    ("Ветка создана. Её можно открыть в недавних.", "Branch created. You can open it in Recents."),
    ("Эта ссылка на чат недоступна в текущем аккаунте.", "This chat link isn’t available in the current account."),
    ("Этот чат недоступен или архивирован.", "This chat is unavailable or archived."),
    ("Обновите список проектов и выберите снова.", "Refresh the project list and choose again."),
    ("Ставьте следующие сообщения в очередь из окна с этим ходом.", "Queue follow-ups in the window running this turn."),
    ("Откройте сохранённый чат, чтобы задать боковой вопрос.", "Open a saved chat to ask a side question."),
    ("Завершите или остановите этот разговор перед закрытием.", "Finish or stop this conversation before closing."),
    ("Откройте сохранённый чат для экспорта транскрипта.", "Open a saved chat to export a transcript."),
    ("Подключитесь к локальному серверу для загрузки всего разговора.", "Connect to the local server to load the full conversation."),
    ("Сначала выберите сохранённый разговор.", "Choose a saved conversation first."),
    ("Не удалось открыть новое окно.", "Couldn’t open a new window."),
    ("Файл находится за пределами текущего проекта.", "The file is outside the current project."),
    ("Не удалось открыть предпросмотр файла:", "Cannot preview file:"),
    ("Дождитесь сохранения текущего проекта.", "Wait for the current project to finish saving."),
    ("Этот черновик уже открыт в другом окне.", "This draft is already open in another window."),
    ("Этот черновик открыт в другом окне.", "This draft is open in another window."),
    ("Этот файл больше не связан с этим чатом.", "This file is no longer linked in this chat."),
    ("Не удалось сохранить последний чат.", "Couldn’t save the last chat."),
    ("Терминал принимает до 64 КБ за одну вставку.", "The terminal accepts up to 64 KB per paste."),
    ("Дождитесь загрузки страницы.", "Wait for the page to finish loading."),
    ("Время получения изображения страницы истекло.", "The page image timed out."),
    ("Добавьте эти комментарии в чат, прежде чем отмечать новые.", "Add these comments to chat before marking more."),
    ("Комментарий должен быть короче 4 000 символов.", "Keep this comment under 4,000 characters."),
    ("Сохраните или отмените правки перед перезагрузкой.", "Save or discard your edits before reloading."),
    ("Не удалось сохранить.", "Save failed."),
    ("Чат или настройки изменились. Проверьте черновик перед отправкой.", "Chat or settings changed. Review the draft before sending."),
    ("Папка проекта недоступна. Очередь приостановлена.", "The project folder is unavailable. Queue paused."),
    ("Подтверждение очереди не завершено. Проверьте сохранённые сообщения перед повтором.", "Queue confirmation was incomplete. Check the saved messages before retrying."),
    ("Это сообщение больше не в очереди.", "This message is no longer queued."),
    ("Очередь изменилась до готовности чата.", "The queue changed before the chat was ready."),
    ("Есть несохранённые изменения", "Unsaved changes"),
    ("Только чтение", "Read only"),
    ("Стр", "Ln"),
    ("Кол", "Col"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_sidebar_time_follow_language() {
        assert_eq!(UiLanguage::Ru.text("Thinking"), "Думаю");
        assert_eq!(UiLanguage::Ru.text("Turn completed"), "Ход завершён");
        assert_eq!(UiLanguage::Ru.text("Chat archived"), "Чат архивирован");
        assert_eq!(UiLanguage::Ru.text("Could not archive chat"), "Не удалось архивировать чат");
        assert_eq!(UiLanguage::Ru.text("Pinned"), "Закреплённые");
        assert_eq!(UiLanguage::En.text("Закреплённые"), "Pinned");
        assert_eq!(UiLanguage::En.text("Маркетплейсы"), "Marketplaces");
        assert_eq!(UiLanguage::En.text("Дополнительные папки навыков"), "Extra skill roots");
        assert_eq!(UiLanguage::En.text("Откатить до этого хода"), "Revert to this turn");
        assert_eq!(UiLanguage::En.text("Прайсинг моделей HUD"), "HUD model pricing");
        assert_eq!(UiLanguage::En.text("Шаблон артефакта:"), "Artifact template:");
        assert_eq!(UiLanguage::Ru.text("Archive"), "Архивировать");
        assert_eq!(UiLanguage::Ru.text("Archive file"), "Архив");
        assert_eq!(UiLanguage::En.text("Архив"), "Archive file");
        assert_eq!(UiLanguage::Ru.text("Restore default"), "Сбросить по умолчанию");
        assert_eq!(UiLanguage::En.text("Вызов инструмента / чтение ресурса MCP"), "Call MCP tool / read resource");
        assert_eq!(UiLanguage::En.text("В списке CUA"), "In CUA allowlist");
        assert_eq!(UiLanguage::En.text("Название задачи"), "Task name");
        assert_eq!(UiLanguage::En.text("Промпт по расписанию…"), "Scheduled prompt…");
        assert_eq!(UiLanguage::Ru.text("Text document"), "Текстовый документ");
        assert_eq!(UiLanguage::Ru.text("Show in folder"), "Показать в папке");
        assert_eq!(UiLanguage::Ru.text("Servers configured in Codex"), "Серверы, настроенные в Codex");
        assert_eq!(UiLanguage::Ru.text("More actions"), "Ещё действия");
        assert_eq!(UiLanguage::Ru.text("Copy diff"), "Копировать diff");
        assert_eq!(UiLanguage::Ru.text("No changes"), "Нет изменений");
        assert_eq!(UiLanguage::Ru.text("Close side chat"), "Закрыть боковой чат");
        assert_eq!(UiLanguage::Ru.text("Copy response"), "Копировать ответ");
        assert_eq!(UiLanguage::Ru.text("Skills"), "Навыки");
        assert_eq!(UiLanguage::Ru.text("Reasoning effort"), "Уровень рассуждений");
        assert_eq!(UiLanguage::Ru.text("Open in Explorer"), "Открыть в Проводнике");
        assert_eq!(UiLanguage::Ru.text("to accept"), "для принятия");
        assert_eq!(UiLanguage::Ru.text("Local WAV file up to 4 MB"), "Локальный WAV-файл до 4 МБ");
        assert_eq!(UiLanguage::En.text("В историю"), "Inject");
        assert_eq!(UiLanguage::En.text("Сбросить лимит"), "Reset limit");
        assert_eq!(UiLanguage::Ru.text("Connect to your local Codex server first."), "Сначала подключитесь к локальному серверу Codex.");
        assert_eq!(UiLanguage::Ru.text("Could not open the local file for preview."), "Не удалось открыть локальный файл для предпросмотра.");
        assert_eq!(UiLanguage::Ru.text("Unsaved changes"), "Есть несохранённые изменения");
        assert_eq!(UiLanguage::Ru.text("Read only"), "Только чтение");
        assert_eq!(UiLanguage::En.text("Доступна новая версия"), "Update available");
        assert_eq!(UiLanguage::Ru.text("Daily"), "Daily");
        assert_eq!(
            UiLanguage::En.diagnostic("Показаны последние журналы · 4096"),
            "Showing latest logs · 4096"
        );
        assert_eq!(
            UiLanguage::En.diagnostic("Лимит чтения журналов · 64 МиБ за цикл"),
            "Log read limit · 64 MiB per scan"
        );
        for (seconds, ru, en) in [
            (0, "сейчас", "now"),
            (240, "4 мин", "4m"),
            (14_400, "4 ч", "4h"),
            (345_600, "4 д", "4d"),
            (2_592_000, "1 м", "1mo"),
        ] {
            assert_eq!(UiLanguage::Ru.elapsed(seconds), ru);
            assert_eq!(UiLanguage::En.elapsed(seconds), en);
        }
    }

    #[test]
    fn language_round_trips_and_defaults_for_old_preferences() {
        use crate::model::Settings;
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.ui_language, UiLanguage::Ru);
        let english: Settings = serde_json::from_str(r#"{"ui_language":"en"}"#).unwrap();
        assert_eq!(english.ui_language, UiLanguage::En);
        assert_eq!(serde_json::to_value(english).unwrap()["ui_language"], "en");
    }
}
