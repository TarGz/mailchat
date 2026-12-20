// The Mac menu bar: an app menu with Settings… (⌘,), and File, View, Message and Window menus.
use std::sync::mpsc::Sender;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    Settings,
    NewMessage,
    AddAccount,
    AllInboxes,
    Sent,
    Starred,
    Search,
    CompactLayout,
    CheckMail,
    Reply,
    ReplyAll,
    Forward,
    Archive,
    ToggleRead,
    MarkSpam,
    Snooze,
}

const ACTIONS: [(&str, MenuAction); 16] = [
    ("settings", MenuAction::Settings),
    ("new_message", MenuAction::NewMessage),
    ("add_account", MenuAction::AddAccount),
    ("all_inboxes", MenuAction::AllInboxes),
    ("sent", MenuAction::Sent),
    ("starred", MenuAction::Starred),
    ("search", MenuAction::Search),
    ("compact", MenuAction::CompactLayout),
    ("check_mail", MenuAction::CheckMail),
    ("reply", MenuAction::Reply),
    ("reply_all", MenuAction::ReplyAll),
    ("forward", MenuAction::Forward),
    ("archive", MenuAction::Archive),
    ("toggle_read", MenuAction::ToggleRead),
    ("spam", MenuAction::MarkSpam),
    ("snooze", MenuAction::Snooze),
];

#[cfg(target_os = "macos")]
pub struct MenuBar {
    _menu: muda::Menu,
}

#[cfg(not(target_os = "macos"))]
pub struct MenuBar;

#[cfg(target_os = "macos")]
pub fn install(ctx: eframe::egui::Context, tx: Sender<MenuAction>) -> Option<MenuBar> {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    let cmd = Modifiers::SUPER;
    let acc = |m: Modifiers, c: Code| Some(Accelerator::new(Some(m), c));
    let item = |id: &str, text: &str, a: Option<Accelerator>| MenuItem::with_id(id, text, true, a);

    let about = AboutMetadata { name: Some("Lofimail".into()), version: Some(env!("CARGO_PKG_VERSION").into()), ..Default::default() };
    let app_menu = Submenu::with_items(
        "Lofimail",
        true,
        &[
            &PredefinedMenuItem::about(Some("About Lofimail"), Some(about)),
            &PredefinedMenuItem::separator(),
            &item("settings", "Settings…", acc(cmd, Code::Comma)),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some("Hide Lofimail")),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(Some("Quit Lofimail")),
        ],
    )
    .ok()?;
    let file = Submenu::with_items(
        "File",
        true,
        &[
            &item("new_message", "New Message", acc(cmd, Code::KeyN)),
            &item("add_account", "Add Account…", None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::close_window(None),
        ],
    )
    .ok()?;
    let view = Submenu::with_items(
        "View",
        true,
        &[
            &item("all_inboxes", "All Inboxes", acc(cmd | Modifiers::ALT, Code::Digit1)),
            &item("sent", "Sent", acc(cmd | Modifiers::ALT, Code::Digit2)),
            &item("starred", "Starred", acc(cmd | Modifiers::ALT, Code::Digit3)),
            &PredefinedMenuItem::separator(),
            &item("search", "Search or Ask", acc(cmd, Code::KeyK)),
            &item("compact", "Compact Layout", None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::fullscreen(None),
        ],
    )
    .ok()?;
    let message = Submenu::with_items(
        "Message",
        true,
        &[
            // ⌘R syncs, wherever you are: Reply is a double press of ⌥, or R.
            &item("check_mail", "Check for New Mail", acc(cmd, Code::KeyR)),
            &PredefinedMenuItem::separator(),
            &item("reply", "Reply", None),
            &item("reply_all", "Reply All", acc(cmd | Modifiers::SHIFT, Code::KeyR)),
            &item("forward", "Forward", acc(cmd | Modifiers::SHIFT, Code::KeyF)),
            &PredefinedMenuItem::separator(),
            &item("archive", "Archive", acc(cmd | Modifiers::CONTROL, Code::KeyA)),
            &item("toggle_read", "Mark as Read / Unread", acc(cmd | Modifiers::SHIFT, Code::KeyU)),
            &item("spam", "Mark as Spam / Not Spam", acc(cmd | Modifiers::SHIFT, Code::KeyJ)),
            &item("snooze", "Snooze…", None),
        ],
    )
    .ok()?;
    let window = Submenu::with_items(
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::maximize(Some("Zoom")),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::bring_all_to_front(None),
        ],
    )
    .ok()?;
    let menu = Menu::with_items(&[&app_menu, &file, &view, &message, &window]).ok()?;
    menu.init_for_nsapp();
    window.set_as_windows_menu_for_nsapp();

    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        if let Some((_, a)) = ACTIONS.iter().find(|(id, _)| e.id.as_ref() == *id) {
            let _ = tx.send(*a);
            ctx.request_repaint();
        }
    }));
    Some(MenuBar { _menu: menu })
}

#[cfg(not(target_os = "macos"))]
pub fn install(_ctx: eframe::egui::Context, _tx: Sender<MenuAction>) -> Option<MenuBar> {
    let _ = ACTIONS;
    None
}
