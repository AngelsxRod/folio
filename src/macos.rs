//! Integración nativa con macOS (AppKit): barra de menús, apertura de archivos desde
//! Finder, tema y idioma del sistema, portapapeles de imágenes y apertura de enlaces.
//!
//! winit registra su propio delegado de `NSApplication` y no deja sustituirlo, así que
//! aquí nos enganchamos por las vías documentadas que no lo tocan: notificaciones de
//! arranque, el gestor de Apple Events y un objeto destino propio para los menús.

use crate::i18n::Lang;
use crate::palette::Cmd;
use iced::futures::channel::mpsc;
use iced::futures::{SinkExt, Stream, StreamExt};
use iced::stream;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, Sel};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
    NSApplicationDidFinishLaunchingNotification, NSApplicationWillFinishLaunchingNotification,
    NSBitmapImageFileType, NSBitmapImageRep, NSEvent, NSEventModifierFlags, NSEventType, NSMenu,
    NSMenuItem, NSPasteboard, NSPasteboardTypePNG, NSPasteboardTypeTIFF, NSWorkspace,
};
use objc2_foundation::{
    NSAppleEventDescriptor, NSArray, NSDictionary, NSNotification, NSNotificationCenter,
    NSObjectProtocol, NSPoint, NSProcessInfo, NSString, NSUserDefaults, NSURL,
};
use std::cell::{Cell, OnceCell};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Lo que AppKit le comunica a la aplicación.
#[derive(Debug, Clone)]
pub enum Event {
    /// Finder (o `open`) pide abrir estos archivos.
    Open(Vec<PathBuf>),
    /// Acción elegida en la barra de menús (o con su atajo).
    Menu(Action),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Cmd(Cmd),
    Quit,
    NextTab,
    PrevTab,
}

// ------------------------------------------------------------------ canal

struct Queue {
    pending: Vec<Event>,
    tx: Option<mpsc::UnboundedSender<Event>>,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    pending: Vec::new(),
    tx: None,
});

/// Entrega un evento a la app; si la suscripción aún no arrancó, lo guarda.
fn emit(ev: Event) {
    let Ok(mut q) = QUEUE.lock() else { return };
    if let Some(tx) = &q.tx {
        match tx.unbounded_send(ev) {
            Ok(()) => {}
            Err(e) => {
                q.tx = None;
                q.pending.push(e.into_inner());
            }
        }
    } else {
        q.pending.push(ev);
    }
}

/// Flujo de eventos de AppKit para la suscripción de iced.
pub fn events() -> impl Stream<Item = Event> {
    stream::channel(16, async move |mut out| {
        let (tx, mut rx) = mpsc::unbounded();
        if let Ok(mut q) = QUEUE.lock() {
            for ev in q.pending.drain(..) {
                let _ = tx.unbounded_send(ev);
            }
            q.tx = Some(tx);
        }
        while let Some(ev) = rx.next().await {
            let _ = out.send(ev).await;
        }
        std::future::pending::<()>().await
    })
}

// ------------------------------------------------------- objeto receptor

const TAG_QUIT: isize = 1000;
const TAG_NEXT_TAB: isize = 1001;
const TAG_PREV_TAB: isize = 1002;

/// Códigos de tecla (ANSI) de las acciones de edición que resuelve el propio widget.
const EDIT_KEYS: [(&str, u16); 4] = [("x", 7), ("c", 8), ("v", 9), ("a", 0)];

/// Constantes de Apple Events (FourCharCode).
const K_CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const K_AE_OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
const K_AE_QUIT_APPLICATION: u32 = u32::from_be_bytes(*b"quit");
const KEY_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

define_class!(
    // SAFETY: NSObject no impone requisitos a sus subclases y `Handler` no implementa Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FolioMacHandler"]
    struct Handler;

    unsafe impl NSObjectProtocol for Handler {}

    impl Handler {
        /// Antes de terminar el arranque: es el momento documentado para sustituir el
        /// manejador de «abrir documentos», que llega antes de `didFinishLaunching`.
        #[unsafe(method(willFinishLaunching:))]
        fn will_finish(&self, _n: &NSNotification) {
            let mgr = objc2_foundation::NSAppleEventManager::sharedAppleEventManager();
            unsafe {
                let _: () = msg_send![
                    &*mgr,
                    setEventHandler: self,
                    andSelector: sel!(handleOpen:withReply:),
                    forEventClass: K_CORE_EVENT_CLASS,
                    andEventID: K_AE_OPEN_DOCUMENTS
                ];
                // «Salir» desde el Dock, el cierre de sesión o `osascript`: que pase
                // por el mismo camino que ⌘Q (guarda la sesión y avisa de cambios).
                let _: () = msg_send![
                    &*mgr,
                    setEventHandler: self,
                    andSelector: sel!(handleQuit:withReply:),
                    forEventClass: K_CORE_EVENT_CLASS,
                    andEventID: K_AE_QUIT_APPLICATION
                ];
            }
        }

        /// winit instala su menú por defecto al terminar el arranque; lo sustituimos.
        #[unsafe(method(didFinishLaunching:))]
        fn did_finish(&self, _n: &NSNotification) {
            LAUNCHED.with(|l| l.set(true));
            rebuild_menu(self.mtm());
        }

        #[unsafe(method(handleOpen:withReply:))]
        fn handle_open(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            let paths = urls_in(event);
            if !paths.is_empty() {
                emit(Event::Open(paths));
            }
        }

        #[unsafe(method(handleQuit:withReply:))]
        fn handle_quit(&self, _event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            emit(Event::Menu(Action::Quit));
        }

        #[unsafe(method(menuAction:))]
        fn menu_action(&self, sender: &NSMenuItem) {
            let tag = sender.tag();
            let action = match tag {
                TAG_QUIT => Action::Quit,
                TAG_NEXT_TAB => Action::NextTab,
                TAG_PREV_TAB => Action::PrevTab,
                i => match crate::palette::ALL.get(i as usize) {
                    Some(c) => Action::Cmd(*c),
                    None => return,
                },
            };
            emit(Event::Menu(action));
        }

        /// Cortar/copiar/pegar/seleccionar todo: los resuelve el widget enfocado de iced,
        /// así que reenviamos la pulsación ⌘ equivalente a la vista de la ventana.
        #[unsafe(method(editKey:))]
        fn edit_key(&self, sender: &NSMenuItem) {
            if let Some((ch, code)) = EDIT_KEYS.get(sender.tag() as usize) {
                send_key(self.mtm(), ch, *code);
            }
        }
    }
);

impl Handler {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

thread_local! {
    static HANDLER: OnceCell<Retained<Handler>> = const { OnceCell::new() };
    static LANG: Cell<Lang> = const { Cell::new(Lang::En) };
    static LAUNCHED: Cell<bool> = const { Cell::new(false) };
}

fn handler(mtm: MainThreadMarker) -> Retained<Handler> {
    HANDLER.with(|h| h.get_or_init(|| Handler::new(mtm)).clone())
}

/// Prepara la integración. Llamar en el hilo principal antes de arrancar iced.
pub fn install() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let h = handler(mtm);
    let center = NSNotificationCenter::defaultCenter();
    unsafe {
        center.addObserver_selector_name_object(
            &h,
            sel!(willFinishLaunching:),
            Some(NSApplicationWillFinishLaunchingNotification),
            None,
        );
        center.addObserver_selector_name_object(
            &h,
            sel!(didFinishLaunching:),
            Some(NSApplicationDidFinishLaunchingNotification),
            None,
        );
    }
}

/// Cambia el idioma de la barra de menús (la reconstruye si la app ya arrancó).
pub fn set_lang(lang: Lang) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if LANG.with(|l| l.replace(lang)) == lang {
        return;
    }
    if LAUNCHED.with(Cell::get) {
        rebuild_menu(mtm);
    }
}

// ------------------------------------------------------------ Apple Events

fn urls_in(event: &NSAppleEventDescriptor) -> Vec<PathBuf> {
    // `paramDescriptorForKeyword:` (AEKeyword es un FourCharCode).
    let list: Option<Retained<NSAppleEventDescriptor>> =
        unsafe { msg_send![event, paramDescriptorForKeyword: KEY_DIRECT_OBJECT] };
    let Some(list) = list else {
        return Vec::new();
    };
    let n = list.numberOfItems();
    // Un solo archivo puede llegar como descriptor suelto en vez de lista.
    let items: Vec<Retained<NSAppleEventDescriptor>> = if n == 0 {
        vec![list]
    } else {
        (1..=n).filter_map(|i| list.descriptorAtIndex(i)).collect()
    };
    items
        .iter()
        .filter_map(|d| d.fileURLValue())
        .filter_map(|u| u.path())
        .map(|p| PathBuf::from(p.to_string()))
        .collect()
}

fn send_key(mtm: MainThreadMarker, ch: &str, code: u16) {
    let app = NSApplication::sharedApplication(mtm);
    let Some(win) = app.keyWindow() else { return };
    let Some(resp) = win.firstResponder() else {
        return;
    };
    let chars = NSString::from_str(ch);
    let time = NSProcessInfo::processInfo().systemUptime();
    let make = |ty, flags| {
        NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            ty, NSPoint::ZERO, flags, time, win.windowNumber(), None, &chars, &chars, false, code,
        )
    };
    if let Some(down) = make(NSEventType::KeyDown, NSEventModifierFlags::Command) {
        resp.keyDown(&down);
    }
    // Al soltar dejamos los modificadores tal como están de verdad en el teclado.
    if let Some(up) = make(NSEventType::KeyUp, NSEvent::modifierFlags_class()) {
        resp.keyUp(&up);
    }
}

// ------------------------------------------------------------------ menús

enum Item {
    /// Comando de la paleta, con título propio y atajo.
    Cmd(
        Cmd,
        (&'static str, &'static str),
        &'static str,
        NSEventModifierFlags,
    ),
    /// Acción propia (salir, cambiar de pestaña) identificada por etiqueta.
    Tag(
        isize,
        (&'static str, &'static str),
        &'static str,
        NSEventModifierFlags,
    ),
    /// Acción de edición que resuelve el widget enfocado.
    Edit(usize, (&'static str, &'static str)),
    /// Selector estándar de AppKit (ocultar, minimizar…), enviado por la cadena de respuesta.
    Std(
        Sel,
        (&'static str, &'static str),
        &'static str,
        NSEventModifierFlags,
    ),
    Sep,
}

const CMD: NSEventModifierFlags = NSEventModifierFlags::Command;
const NONE: NSEventModifierFlags = NSEventModifierFlags(0);

fn shift_cmd() -> NSEventModifierFlags {
    NSEventModifierFlags::Command | NSEventModifierFlags::Shift
}

fn opt_cmd() -> NSEventModifierFlags {
    NSEventModifierFlags::Command | NSEventModifierFlags::Option
}

fn ctrl_cmd() -> NSEventModifierFlags {
    NSEventModifierFlags::Command | NSEventModifierFlags::Control
}

fn rebuild_menu(mtm: MainThreadMarker) {
    let lang = LANG.with(Cell::get);
    let t = |s: (&'static str, &'static str)| match lang {
        Lang::Es => s.0,
        Lang::En => s.1,
    };
    let h = handler(mtm);
    let app = NSApplication::sharedApplication(mtm);
    let bar = NSMenu::new(mtm);

    let build = |title: &str, items: Vec<Item>| -> Retained<NSMenu> {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        for it in items {
            let item = match it {
                Item::Sep => NSMenuItem::separatorItem(mtm),
                Item::Cmd(c, title, key, mods) => {
                    let tag = crate::palette::ALL
                        .iter()
                        .position(|x| *x == c)
                        .unwrap_or(0);
                    let i = new_item(mtm, t(title), Some(sel!(menuAction:)), key, mods);
                    unsafe { i.setTarget(Some(&h)) };
                    i.setTag(tag as isize);
                    i
                }
                Item::Tag(tag, title, key, mods) => {
                    let i = new_item(mtm, t(title), Some(sel!(menuAction:)), key, mods);
                    unsafe { i.setTarget(Some(&h)) };
                    i.setTag(tag);
                    i
                }
                Item::Edit(idx, title) => {
                    let i = new_item(mtm, t(title), Some(sel!(editKey:)), EDIT_KEYS[idx].0, CMD);
                    unsafe { i.setTarget(Some(&h)) };
                    i.setTag(idx as isize);
                    i
                }
                Item::Std(s, title, key, mods) => new_item(mtm, t(title), Some(s), key, mods),
            };
            menu.addItem(&item);
        }
        menu
    };
    let attach = |menu: &NSMenu| {
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(menu));
        bar.addItem(&holder);
    };

    // Menú de la aplicación.
    let app_menu = build(
        "Folio",
        vec![
            Item::Std(
                sel!(orderFrontStandardAboutPanel:),
                ("Acerca de Folio", "About Folio"),
                "",
                NONE,
            ),
            Item::Sep,
            Item::Cmd(Cmd::Settings, ("Ajustes…", "Settings…"), ",", CMD),
            Item::Sep,
            Item::Std(sel!(hide:), ("Ocultar Folio", "Hide Folio"), "h", CMD),
            Item::Std(
                sel!(hideOtherApplications:),
                ("Ocultar otros", "Hide Others"),
                "h",
                opt_cmd(),
            ),
            Item::Std(
                sel!(unhideAllApplications:),
                ("Mostrar todo", "Show All"),
                "",
                NONE,
            ),
            Item::Sep,
            Item::Tag(TAG_QUIT, ("Salir de Folio", "Quit Folio"), "q", CMD),
        ],
    );
    // Servicios, como en cualquier app de macOS.
    let services = NSMenu::new(mtm);
    let services_item = new_item(mtm, t(("Servicios", "Services")), None, "", NONE);
    services_item.setSubmenu(Some(&services));
    app_menu.insertItem_atIndex(&services_item, 3);
    app_menu.insertItem_atIndex(&NSMenuItem::separatorItem(mtm), 4);
    app.setServicesMenu(Some(&services));
    attach(&app_menu);

    attach(&build(
        t(("Archivo", "File")),
        vec![
            Item::Cmd(Cmd::NewTab, ("Nueva pestaña", "New Tab"), "t", CMD),
            Item::Cmd(Cmd::Open, ("Abrir…", "Open…"), "o", CMD),
            Item::Cmd(
                Cmd::OpenFolder,
                ("Abrir carpeta…", "Open Folder…"),
                "",
                NONE,
            ),
            Item::Sep,
            Item::Cmd(Cmd::CloseTab, ("Cerrar pestaña", "Close Tab"), "w", CMD),
            Item::Cmd(Cmd::Save, ("Guardar", "Save"), "s", CMD),
            Item::Cmd(Cmd::SaveAs, ("Guardar como…", "Save As…"), "s", shift_cmd()),
            Item::Sep,
            Item::Cmd(
                Cmd::ExportHtml,
                ("Exportar como HTML…", "Export as HTML…"),
                "",
                NONE,
            ),
            Item::Cmd(
                Cmd::ExportPdf,
                ("Exportar como PDF…", "Export as PDF…"),
                "",
                NONE,
            ),
        ],
    ));

    attach(&build(
        t(("Edición", "Edit")),
        vec![
            Item::Cmd(Cmd::Undo, ("Deshacer", "Undo"), "z", CMD),
            Item::Cmd(Cmd::Redo, ("Rehacer", "Redo"), "z", shift_cmd()),
            Item::Sep,
            Item::Edit(0, ("Cortar", "Cut")),
            Item::Edit(1, ("Copiar", "Copy")),
            Item::Cmd(
                Cmd::CopyMarkdown,
                ("Copiar como Markdown", "Copy as Markdown"),
                "c",
                shift_cmd(),
            ),
            Item::Edit(2, ("Pegar", "Paste")),
            Item::Cmd(
                Cmd::PasteImage,
                ("Pegar imagen", "Paste Image"),
                "v",
                shift_cmd(),
            ),
            Item::Edit(3, ("Seleccionar todo", "Select All")),
            Item::Sep,
            Item::Cmd(
                Cmd::Find,
                ("Buscar y reemplazar…", "Find and Replace…"),
                "f",
                CMD,
            ),
        ],
    ));

    attach(&build(
        t(("Formato", "Format")),
        vec![
            Item::Cmd(Cmd::Bold, ("Negrita", "Bold"), "b", CMD),
            Item::Cmd(Cmd::Italic, ("Cursiva", "Italic"), "i", CMD),
            Item::Cmd(Cmd::Strike, ("Tachado", "Strikethrough"), "", NONE),
            Item::Cmd(Cmd::Code, ("Código", "Code"), "`", CMD),
            Item::Cmd(Cmd::Link, ("Enlace…", "Link…"), "k", CMD),
            Item::Sep,
            Item::Cmd(Cmd::H1, ("Encabezado 1", "Heading 1"), "1", CMD),
            Item::Cmd(Cmd::H2, ("Encabezado 2", "Heading 2"), "2", CMD),
            Item::Cmd(Cmd::H3, ("Encabezado 3", "Heading 3"), "3", CMD),
            Item::Sep,
            Item::Cmd(Cmd::Bullet, ("Lista", "Bulleted List"), "", NONE),
            Item::Cmd(Cmd::Numbered, ("Lista numerada", "Numbered List"), "", NONE),
            Item::Cmd(Cmd::Task, ("Lista de tareas", "Task List"), "", NONE),
            Item::Cmd(Cmd::Quote, ("Cita", "Quote"), "", NONE),
            Item::Sep,
            Item::Cmd(Cmd::Table, ("Insertar tabla", "Insert Table"), "", NONE),
            Item::Cmd(Cmd::AlignTable, ("Alinear tabla", "Align Table"), "", NONE),
        ],
    ));

    attach(&build(
        t(("Visualización", "View")),
        vec![
            Item::Cmd(
                Cmd::ToggleEdit,
                ("Alternar lectura y edición", "Toggle Read/Edit"),
                "e",
                CMD,
            ),
            Item::Cmd(
                Cmd::Split,
                ("Vista dividida", "Split View"),
                "e",
                shift_cmd(),
            ),
            Item::Cmd(
                Cmd::Sidebar,
                ("Mostrar barra lateral", "Show Sidebar"),
                "b",
                shift_cmd(),
            ),
            Item::Cmd(Cmd::Explorer, ("Explorador", "Explorer"), "", NONE),
            Item::Cmd(
                Cmd::Toc,
                ("Mostrar índice", "Show Outline"),
                "o",
                shift_cmd(),
            ),
            Item::Sep,
            Item::Cmd(Cmd::ZoomIn, ("Aumentar", "Zoom In"), "+", CMD),
            Item::Cmd(Cmd::ZoomOut, ("Reducir", "Zoom Out"), "-", CMD),
            Item::Cmd(Cmd::ZoomReset, ("Tamaño real", "Actual Size"), "0", CMD),
            Item::Sep,
            Item::Cmd(
                Cmd::Theme,
                ("Tema claro u oscuro", "Light or Dark Theme"),
                "d",
                CMD,
            ),
            Item::Cmd(
                Cmd::Language,
                ("Cambiar idioma", "Switch Language"),
                "",
                NONE,
            ),
            Item::Sep,
            Item::Cmd(
                Cmd::Focus,
                ("Modo sin distracciones", "Focus Mode"),
                "f",
                ctrl_cmd(),
            ),
        ],
    ));

    let window_menu = build(
        t(("Ventana", "Window")),
        vec![
            Item::Std(
                sel!(performMiniaturize:),
                ("Minimizar", "Minimize"),
                "m",
                CMD,
            ),
            Item::Std(sel!(performZoom:), ("Zoom", "Zoom"), "", NONE),
            Item::Sep,
            Item::Tag(
                TAG_PREV_TAB,
                ("Pestaña anterior", "Show Previous Tab"),
                "{",
                CMD,
            ),
            Item::Tag(
                TAG_NEXT_TAB,
                ("Pestaña siguiente", "Show Next Tab"),
                "}",
                CMD,
            ),
            Item::Sep,
            Item::Std(
                sel!(arrangeInFront:),
                ("Traer todo al frente", "Bring All to Front"),
                "",
                NONE,
            ),
        ],
    );
    attach(&window_menu);
    app.setWindowsMenu(Some(&window_menu));

    app.setMainMenu(Some(&bar));
}

fn new_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    key: &str,
    mods: NSEventModifierFlags,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    };
    if !key.is_empty() {
        item.setKeyEquivalentModifierMask(mods);
    }
    item
}

// --------------------------------------------------------------- sistema

/// `true` si macOS está en modo oscuro.
pub fn dark_mode() -> bool {
    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        let names =
            unsafe { NSArray::from_slice(&[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]) };
        if let Some(best) = app
            .effectiveAppearance()
            .bestMatchFromAppearancesWithNames(&names)
        {
            return &*best == unsafe { NSAppearanceNameDarkAqua };
        }
    }
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str("AppleInterfaceStyle"))
        .is_some_and(|s| s.to_string().eq_ignore_ascii_case("dark"))
}

/// Primer idioma preferido del usuario en Ajustes del Sistema (p. ej. «es-GT»).
pub fn preferred_language() -> Option<String> {
    let langs = NSUserDefaults::standardUserDefaults()
        .stringArrayForKey(&NSString::from_str("AppleLanguages"))?;
    langs.firstObject().map(|s| s.to_string())
}

/// Imagen PNG del portapapeles general (convierte TIFF si es lo único que hay).
pub fn clipboard_png() -> Option<Vec<u8>> {
    let pb = NSPasteboard::generalPasteboard();
    if let Some(data) = pb.dataForType(unsafe { NSPasteboardTypePNG }) {
        return Some(data.to_vec());
    }
    let tiff = pb.dataForType(unsafe { NSPasteboardTypeTIFF })?;
    let rep = NSBitmapImageRep::imageRepWithData(&tiff)?;
    let png = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }?;
    Some(png.to_vec())
}

/// Abre una URL o un archivo con la aplicación predeterminada (LaunchServices).
pub fn open_url(url: &str) {
    if let Some(u) = NSURL::URLWithString(&NSString::from_str(url)) {
        NSWorkspace::sharedWorkspace().openURL(&u);
    }
}

pub fn open_path(path: &Path) {
    let u = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSWorkspace::sharedWorkspace().openURL(&u);
}
