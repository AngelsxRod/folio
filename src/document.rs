//! Documento abierto en una pestaña: texto, historial, guardado, conflictos y vista previa.

use crate::files;
use crate::format::{self, Block, Inline, ListEnter};
use crate::history::{History, Snapshot};
use crate::markdown_text::{self, Heading, Stats};
use crate::search::{self, Match};
use iced::widget::markdown;
use iced::widget::text_editor::{self, Action, Cursor, Edit, Motion, Position};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Read,
    Edit,
    Split,
}

impl ViewMode {
    pub fn shows_editor(self) -> bool {
        self != ViewMode::Read
    }
    pub fn shows_preview(self) -> bool {
        self != ViewMode::Edit
    }
}

/// A partir de este tamaño (bytes) la vista previa se calcula en un hilo aparte.
pub const ASYNC_BYTES: usize = 300_000;

/// Resultado de recalcular vista previa, índice y contadores.
pub struct Refreshed {
    pub frontmatter: Option<String>,
    pub preview: Option<markdown::Content>,
    pub toc: Vec<Heading>,
    pub stats: Stats,
}

pub fn compute(text: &str, with_preview: bool) -> Refreshed {
    let (fm, rest) = markdown_text::split_frontmatter(text);
    Refreshed {
        frontmatter: fm.map(str::to_string),
        preview: with_preview.then(|| markdown::Content::parse(&crate::diagram::substitute(rest))),
        toc: markdown_text::headings(text),
        stats: markdown_text::stats(text),
    }
}

pub struct Conflict {
    pub disk_text: String,
    pub diff: Option<Vec<(char, String)>>,
}

#[derive(Debug, PartialEq)]
pub enum SaveOutcome {
    Saved,
    /// No hay ruta: hay que pedir "Guardar como".
    NeedPath,
    /// El archivo cambió en disco; no se ha escrito nada.
    Conflict,
    Failed(String),
    Nothing,
}

pub struct Document {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub untitled: u32,
    pub recovered: bool,
    pub editor: text_editor::Content,
    pub preview: markdown::Content,
    pub frontmatter: Option<String>,
    pub frontmatter_open: bool,
    pub toc: Vec<Heading>,
    pub stats: Stats,
    pub mode: ViewMode,
    pub history: History,
    pub dirty: bool,
    pub last_edit: Instant,
    pub last_recovery: Option<Instant>,
    pub stale: bool,
    pub disk_hash: Option<u64>,
    pub conflict: Option<Conflict>,
    pub error: Option<String>,
    pub save_error: Option<String>,
    pub scroll_line: usize,
    /// Se incrementa con cada cambio del texto (para descartar refrescos obsoletos).
    pub edit_seq: u64,
    pub refreshing: bool,
    /// Texto pendiente de cargar en el editor (se crea solo al editar: es lo más caro).
    source: Option<String>,
    original: Option<String>,
}

pub fn cursor_pos(c: &text_editor::Content) -> (usize, usize) {
    let p = c.cursor().position;
    (p.line, p.column)
}

impl Document {
    fn blank(id: u64, mode: ViewMode) -> Self {
        Document {
            id,
            path: None,
            untitled: 0,
            recovered: false,
            editor: text_editor::Content::new(),
            preview: markdown::Content::new(),
            frontmatter: None,
            frontmatter_open: false,
            toc: Vec::new(),
            stats: Stats::default(),
            mode,
            history: History::new(String::new()),
            dirty: false,
            last_edit: Instant::now(),
            last_recovery: None,
            stale: false,
            disk_hash: None,
            conflict: None,
            error: None,
            save_error: None,
            scroll_line: 0,
            edit_seq: 0,
            refreshing: false,
            source: None,
            original: None,
        }
    }

    pub fn untitled(id: u64, n: u32, mode: ViewMode) -> Self {
        let mut d = Document::blank(id, mode);
        d.untitled = n;
        d
    }

    pub fn open(id: u64, path: PathBuf, mode: ViewMode) -> Self {
        let mut d = Document::blank(id, mode);
        match files::read_text(&path) {
            Ok(text) => d.set_clean_text(&text),
            Err(e) => d.error = Some(format!("{}: {e}", path.display())),
        }
        d.path = Some(path);
        d
    }

    /// Texto recuperado tras un cierre inesperado: queda sin guardar.
    pub fn recovered(id: u64, path: Option<PathBuf>, text: &str) -> Self {
        let mut d = Document::blank(id, ViewMode::Edit);
        d.editor = text_editor::Content::with_text(text);
        d.history = History::new(text.to_string());
        d.refresh(true);
        d.recovered = true;
        d.dirty = true;
        if let Some(p) = &path {
            if let Ok(disk) = files::read_text(p) {
                d.disk_hash = Some(files::hash_str(&disk));
                if disk == text {
                    d.dirty = false;
                } else {
                    // Nunca se sobrescribe lo que haya en disco sin que el usuario decida.
                    d.conflict = Some(Conflict {
                        disk_text: disk.clone(),
                        diff: None,
                    });
                }
                d.original = Some(disk);
            }
        }
        d.path = path;
        d
    }

    pub fn recovery_key(&self) -> String {
        format!(
            "doc{:016x}",
            files::hash_str(&format!("{}-{}", self.id, std::process::id()))
        )
    }

    pub fn file_name(&self) -> Option<String> {
        self.path
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
    }

    pub fn text(&self) -> String {
        match &self.source {
            Some(s) => s.clone(),
            None => self.editor.text(),
        }
    }

    /// Crea el editor con el texto pendiente (solo la primera vez).
    pub fn ensure_editor(&mut self) {
        if let Some(s) = self.source.take() {
            self.editor = text_editor::Content::with_text(&s);
        }
    }

    pub fn has_editor(&self) -> bool {
        self.source.is_none()
    }

    pub fn is_large(&self) -> bool {
        self.stats.chars > ASYNC_BYTES
    }

    fn bump(&mut self) {
        self.edit_seq += 1;
        self.stale = true;
    }

    pub fn line_text(&self, i: usize) -> String {
        self.editor
            .line(i)
            .map(|l| l.text.into_owned())
            .unwrap_or_default()
    }

    /// Sustituye todo el contenido por texto que coincide con el disco.
    fn set_clean_text(&mut self, text: &str) {
        self.history.reset(text.to_string());
        self.disk_hash = Some(files::hash_str(text));
        self.original = Some(text.to_string());
        self.dirty = false;
        self.error = None;
        if self.mode.shows_editor() {
            self.editor = text_editor::Content::with_text(text);
            self.source = None;
        } else {
            self.editor = text_editor::Content::new();
            self.source = Some(text.to_string());
        }
        self.edit_seq += 1;
        if text.len() > ASYNC_BYTES {
            // Se calculará en segundo plano para no retrasar el primer fotograma.
            self.stats.chars = text.len();
            self.stale = true;
            self.last_edit = Instant::now() - Duration::from_secs(60);
        } else {
            self.refresh(true);
        }
    }

    /// Recalcula vista previa, índice y contadores (en el hilo actual).
    pub fn refresh(&mut self, with_preview: bool) {
        let r = compute(&self.text(), with_preview);
        self.apply(r);
        self.stale = false;
    }

    /// Refresca ya (documentos pequeños) o deja que el reloj lo haga en segundo plano (grandes).
    pub fn refresh_soon(&mut self) {
        if self.is_large() {
            self.stale = true;
            self.last_edit = Instant::now() - Duration::from_secs(60);
        } else {
            self.refresh(true);
        }
    }

    pub fn apply(&mut self, r: Refreshed) {
        if let Some(p) = r.preview {
            self.preview = p;
            self.frontmatter = r.frontmatter;
        }
        self.toc = r.toc;
        self.stats = r.stats;
    }

    // ---------------------------------------------------------------- edición

    fn paste(&mut self, s: &str) {
        if s.is_empty() {
            self.editor.perform(Action::Edit(Edit::Backspace));
        } else {
            self.editor
                .perform(Action::Edit(Edit::Paste(Arc::new(s.to_string()))));
        }
    }

    /// Reemplaza todo el texto conservando el desplazamiento del editor.
    fn replace_everything(&mut self, text: &str, cursor: (usize, usize)) {
        self.editor.perform(Action::SelectAll);
        self.paste(text);
        self.editor.move_to(Cursor {
            position: Position {
                line: cursor.0,
                column: cursor.1,
            },
            selection: None,
        });
    }

    fn recompute_dirty(&mut self, text: &str) {
        self.dirty = match self.disk_hash {
            Some(h) => h != files::hash_str(text),
            None => !text.is_empty(),
        };
    }

    fn edited(&mut self, now: Instant, coalesce: bool) {
        let text = self.text();
        self.history
            .record(text.clone(), cursor_pos(&self.editor), now, coalesce);
        self.recompute_dirty(&text);
        self.last_edit = now;
        self.bump();
        self.save_error = None;
    }

    /// Aplica una acción del editor. Devuelve `true` si cambió el texto.
    pub fn perform(&mut self, action: Action, now: Instant) -> bool {
        self.ensure_editor();
        let is_edit = action.is_edit();
        if let Action::Scroll { lines } = &action {
            let max = self.editor.line_count().saturating_sub(1) as i64;
            self.scroll_line = (self.scroll_line as i64 + *lines as i64).clamp(0, max) as usize;
        }
        self.editor.perform(action);
        if is_edit {
            self.edited(now, true);
        } else {
            let line = cursor_pos(&self.editor).0;
            if line < self.scroll_line || line > self.scroll_line + 40 {
                self.scroll_line = line;
            }
        }
        is_edit
    }

    pub fn undo(&mut self, now: Instant) {
        self.ensure_editor();
        if let Some(s) = self.history.undo().cloned() {
            self.apply_snapshot(s, now);
        }
    }

    pub fn redo(&mut self, now: Instant) {
        self.ensure_editor();
        if let Some(s) = self.history.redo().cloned() {
            self.apply_snapshot(s, now);
        }
    }

    fn apply_snapshot(&mut self, s: Snapshot, now: Instant) {
        self.replace_everything(&s.text, s.cursor);
        self.recompute_dirty(&s.text);
        self.last_edit = now;
        self.bump();
    }

    pub fn apply_inline(&mut self, kind: Inline, now: Instant) {
        self.ensure_editor();
        let sel = self.editor.selection().unwrap_or_default();
        let (new, back) = format::toggle_inline(&sel, kind);
        self.paste(&new);
        for _ in 0..back {
            self.editor.perform(Action::Move(Motion::Left));
        }
        self.edited(now, false);
    }

    pub fn insert_link(&mut self, now: Instant) {
        self.ensure_editor();
        let sel = self.editor.selection().unwrap_or_default();
        let link = format::make_link(&sel);
        self.paste(&link);
        self.edited(now, false);
    }

    fn selected_lines(&self) -> (usize, usize) {
        let c = self.editor.cursor();
        let a = c.position;
        match c.selection {
            None => (a.line, a.line),
            Some(b) => {
                let (s, e) = if (a.line, a.column) <= (b.line, b.column) {
                    (a, b)
                } else {
                    (b, a)
                };
                if e.column == 0 && e.line > s.line {
                    (s.line, e.line - 1)
                } else {
                    (s.line, e.line)
                }
            }
        }
    }

    fn replace_lines(&mut self, s: usize, e: usize, new: &[String]) {
        let end_col = self.line_text(e).len();
        self.editor.move_to(Cursor {
            position: Position {
                line: e,
                column: end_col,
            },
            selection: Some(Position { line: s, column: 0 }),
        });
        self.paste(&new.join("\n"));
    }

    pub fn apply_block(&mut self, kind: Block, now: Instant) {
        self.ensure_editor();
        let (s, e) = self.selected_lines();
        let lines: Vec<String> = (s..=e).map(|i| self.line_text(i)).collect();
        let new = format::toggle_block(&lines, kind);
        self.replace_lines(s, e, &new);
        self.edited(now, false);
    }

    /// Enter con continuación de listas y citas.
    pub fn enter(&mut self, now: Instant) {
        self.ensure_editor();
        let c = self.editor.cursor();
        let line = c.position.line;
        let text = self.line_text(line);
        if c.selection.is_none() && c.position.column == text.len() {
            match format::list_enter(&text) {
                Some(ListEnter::Continue(prefix)) => {
                    self.editor.perform(Action::Edit(Edit::Enter));
                    self.paste(&prefix);
                    self.edited(now, false);
                    return;
                }
                Some(ListEnter::End) => {
                    self.replace_lines(line, line, &[String::new()]);
                    self.edited(now, false);
                    return;
                }
                None => {}
            }
        }
        self.editor.perform(Action::Edit(Edit::Enter));
        self.edited(now, true);
    }

    pub fn insert_table(&mut self, now: Instant) {
        self.ensure_editor();
        let line = cursor_pos(&self.editor).0;
        let prefix = if self.line_text(line).trim().is_empty() {
            ""
        } else {
            "\n\n"
        };
        let t = format!("{prefix}{}\n", format::table_template(2, 3));
        self.paste(&t);
        self.edited(now, false);
    }

    pub fn align_table(&mut self, now: Instant) {
        self.ensure_editor();
        let cur = cursor_pos(&self.editor).0;
        let start = cur.saturating_sub(200);
        let end = (cur + 200).min(self.editor.line_count().saturating_sub(1));
        let lines: Vec<String> = (start..=end).map(|i| self.line_text(i)).collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        if let Some((s, e)) = format::table_range(&refs, cur - start) {
            let aligned = format::align_table(&refs[s..=e]);
            self.replace_lines(start + s, start + e, &aligned);
            self.edited(now, false);
        }
    }

    /// Inserta texto en el cursor (p. ej. un enlace a una imagen pegada).
    pub fn insert_text(&mut self, text: &str, now: Instant) {
        self.ensure_editor();
        self.paste(text);
        self.edited(now, false);
    }

    // ------------------------------------------------------------ navegación

    pub fn goto_line(&mut self, line: usize) {
        if !self.has_editor() {
            self.scroll_line = line;
            return;
        }
        let line = line.min(self.editor.line_count().saturating_sub(1));
        self.scroll_editor_to(line);
    }

    /// Lleva el cursor a `line` y hace que el editor la muestre.
    /// (`move_to` no desplaza la vista; un movimiento real del cursor sí.)
    fn scroll_editor_to(&mut self, line: usize) {
        // Se revela unas líneas más abajo para que `line` quede hacia la mitad y no pegada al borde.
        let last = self.editor.line_count().saturating_sub(1);
        self.editor.move_to(Cursor {
            position: Position {
                line: (line + 12).min(last),
                column: 0,
            },
            selection: None,
        });
        self.editor.perform(Action::Move(Motion::End));
        self.editor.perform(Action::Move(Motion::Home));
        self.editor.move_to(Cursor {
            position: Position { line, column: 0 },
            selection: None,
        });
        self.scroll_line = line;
    }

    pub fn select_match(&mut self, m: &Match) {
        self.ensure_editor();
        self.scroll_editor_to(m.line);
        self.editor.move_to(Cursor {
            position: Position {
                line: m.line,
                column: m.end,
            },
            selection: Some(Position {
                line: m.line,
                column: m.start,
            }),
        });
    }

    /// Posición relativa (0..1) de una línea del texto, para sincronizar la vista previa.
    pub fn relative_line(&self, line: usize) -> f32 {
        let lines = match &self.source {
            Some(s) => s.bytes().filter(|b| *b == b'\n').count() + 1,
            None => self.editor.line_count(),
        };
        let total = lines.saturating_sub(1).max(1);
        (line as f32 / total as f32).clamp(0.0, 1.0)
    }

    pub fn replace_current(&mut self, query: &str, with: &str, case_sensitive: bool, now: Instant) {
        self.ensure_editor();
        let c = self.editor.cursor();
        if let (Some(sel), Some(_)) = (self.editor.selection(), c.selection) {
            let eq = if case_sensitive {
                sel == query
            } else {
                sel.to_lowercase() == query.to_lowercase()
            };
            if eq {
                self.paste(with);
                self.edited(now, false);
            }
        }
    }

    pub fn replace_all(
        &mut self,
        query: &str,
        with: &str,
        case_sensitive: bool,
        now: Instant,
    ) -> usize {
        self.ensure_editor();
        let text = self.text();
        let (new, n) = search::replace_all(&text, query, with, case_sensitive);
        if n > 0 {
            let cur = cursor_pos(&self.editor);
            self.replace_everything(&new, cur);
            self.edited(now, false);
        }
        n
    }

    // ----------------------------------------------------- guardado y conflictos

    pub fn save(&mut self, store: &Path, force: bool) -> SaveOutcome {
        let Some(path) = self.path.clone() else {
            return SaveOutcome::NeedPath;
        };
        let text = self.text();
        let hash = files::hash_str(&text);
        if !force {
            if let Some(known) = self.disk_hash {
                match files::read_text(&path) {
                    Ok(disk) if files::hash_str(&disk) != known => {
                        self.conflict = Some(Conflict {
                            disk_text: disk,
                            diff: None,
                        });
                        return SaveOutcome::Conflict;
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return self.fail(e.to_string()),
                }
            }
        }
        if self.disk_hash == Some(hash) && path.exists() {
            self.dirty = false;
            return SaveOutcome::Nothing;
        }
        if let Some(orig) = self.original.take() {
            files::backup_original(store, &path, &orig);
        }
        match files::write_atomic(&path, &text) {
            Ok(()) => {
                self.disk_hash = Some(hash);
                self.dirty = false;
                self.conflict = None;
                self.save_error = None;
                files::clear_recovery(store, &self.recovery_key());
                SaveOutcome::Saved
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    fn fail(&mut self, msg: String) -> SaveOutcome {
        self.save_error = Some(msg.clone());
        self.last_edit = Instant::now();
        SaveOutcome::Failed(msg)
    }

    /// Asigna una ruta nueva y guarda ahí (Guardar como).
    pub fn save_as(&mut self, path: PathBuf, store: &Path) -> SaveOutcome {
        self.path = Some(path);
        self.disk_hash = None;
        self.original = None;
        self.recovered = false;
        self.save(store, true)
    }

    pub fn wants_autosave(&self, now: Instant, delay: Duration) -> bool {
        self.dirty
            && self.path.is_some()
            && self.conflict.is_none()
            && self.error.is_none()
            && now.duration_since(self.last_edit) >= delay
    }

    /// El archivo cambió en disco. Si no hay cambios míos se recarga; si los hay, hay conflicto.
    pub fn on_disk_change(&mut self, store: &Path, now: Instant) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let Ok(disk) = files::read_text(&path) else {
            return;
        };
        let h = files::hash_str(&disk);
        if self.disk_hash == Some(h) {
            return; // escritura propia o sin cambios reales
        }
        if !self.dirty && !self.has_editor() {
            self.history.reset(disk.clone());
            self.source = Some(disk.clone());
            self.disk_hash = Some(h);
            self.original = Some(disk);
            self.error = None;
            self.bump();
            self.refresh(true);
        } else if !self.dirty {
            let cur = cursor_pos(&self.editor);
            self.replace_everything(&disk, cur);
            self.history
                .record(disk.clone(), cursor_pos(&self.editor), now, false);
            self.disk_hash = Some(h);
            self.original = Some(disk);
            self.dirty = false;
            self.error = None;
            self.refresh(true);
        } else if self.conflict.is_none() {
            files::save_recovery(store, &self.recovery_key(), Some(&path), &self.text());
            self.conflict = Some(Conflict {
                disk_text: disk,
                diff: None,
            });
        } else if let Some(c) = self.conflict.as_mut() {
            c.disk_text = disk;
            c.diff = None;
        }
    }

    pub fn conflict_reload(&mut self, store: &Path, now: Instant) {
        if let Some(c) = self.conflict.take() {
            let cur = cursor_pos(&self.editor);
            self.replace_everything(&c.disk_text, cur);
            self.history
                .record(c.disk_text.clone(), cursor_pos(&self.editor), now, false);
            self.disk_hash = Some(files::hash_str(&c.disk_text));
            self.dirty = false;
            files::clear_recovery(store, &self.recovery_key());
            self.refresh(true);
        }
    }

    pub fn conflict_keep_mine(&mut self, now: Instant) {
        if let Some(c) = self.conflict.take() {
            // Aceptamos sobrescribir la versión de disco actual con la mía.
            self.disk_hash = Some(files::hash_str(&c.disk_text));
            self.dirty = true;
            self.last_edit = now - Duration::from_secs(60);
        }
    }

    pub fn conflict_toggle_diff(&mut self) {
        let mine = self.text();
        if let Some(c) = self.conflict.as_mut() {
            c.diff = match c.diff.take() {
                Some(_) => None,
                None => Some(line_diff(&mine, &c.disk_text)),
            };
        }
    }

    /// Guarda una copia de recuperación si hay texto que solo vive en memoria.
    pub fn maybe_save_recovery(&mut self, store: &Path, now: Instant) {
        let at_risk = self.dirty && (self.path.is_none() || self.conflict.is_some());
        if !at_risk {
            return;
        }
        if self
            .last_recovery
            .is_some_and(|t| now.duration_since(t) < Duration::from_secs(2))
            || self.last_recovery.is_some_and(|t| t >= self.last_edit)
        {
            return;
        }
        files::save_recovery(
            store,
            &self.recovery_key(),
            self.path.as_deref(),
            &self.text(),
        );
        self.last_recovery = Some(now);
    }
}

/// Diferencias línea a línea: ('+' solo en disco, '-' solo mías, ' ' común).
pub fn line_diff(mine: &str, disk: &str) -> Vec<(char, String)> {
    use similar::{ChangeTag, TextDiff};
    TextDiff::from_lines(mine, disk)
        .iter_all_changes()
        .map(|c| {
            let tag = match c.tag() {
                ChangeTag::Delete => '-',
                ChangeTag::Insert => '+',
                ChangeTag::Equal => ' ',
            };
            (tag, c.value().trim_end_matches('\n').to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("folio-doc-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn doc_with(text: &str) -> Document {
        let mut d = Document::untitled(1, 1, ViewMode::Edit);
        d.set_clean_text(text);
        d
    }

    #[test]
    fn el_texto_ida_y_vuelta_conserva_el_salto_final() {
        let d = doc_with("a\nb\n");
        assert_eq!(d.text(), "a\nb\n");
    }

    #[test]
    fn escribir_deshacer_y_rehacer() {
        let mut d = doc_with("hola");
        let t0 = Instant::now();
        d.editor.perform(Action::Move(Motion::End));
        d.perform(Action::Edit(Edit::Insert('!')), t0);
        assert_eq!(d.text(), "hola!");
        assert!(d.dirty);
        d.undo(t0);
        assert_eq!(d.text(), "hola");
        assert!(!d.dirty);
        d.redo(t0);
        assert_eq!(d.text(), "hola!");
    }

    #[test]
    fn negrita_sobre_seleccion() {
        let mut d = doc_with("hola mundo");
        d.editor.perform(Action::SelectAll);
        d.apply_inline(Inline::Bold, Instant::now());
        assert_eq!(d.text(), "**hola mundo**");
        d.editor.perform(Action::SelectAll);
        d.apply_inline(Inline::Bold, Instant::now());
        assert_eq!(d.text(), "hola mundo");
    }

    #[test]
    fn negrita_sin_seleccion_deja_cursor_dentro() {
        let mut d = doc_with("");
        d.apply_inline(Inline::Bold, Instant::now());
        assert_eq!(d.text(), "****");
        assert_eq!(cursor_pos(&d.editor), (0, 2));
    }

    #[test]
    fn lista_en_varias_lineas() {
        let mut d = doc_with("uno\ndos\ntres");
        d.editor.perform(Action::SelectAll);
        d.apply_block(Block::Bullet, Instant::now());
        assert_eq!(d.text(), "- uno\n- dos\n- tres");
    }

    #[test]
    fn enter_continua_lista_y_la_termina() {
        let mut d = doc_with("- uno");
        d.editor.perform(Action::Move(Motion::End));
        d.enter(Instant::now());
        assert_eq!(d.text(), "- uno\n- ");
        d.enter(Instant::now());
        assert_eq!(d.text(), "- uno\n");
    }

    #[test]
    fn alinea_tabla_bajo_el_cursor() {
        let mut d = doc_with("|a|b|\n|-|-|\n|cc|d|");
        d.align_table(Instant::now());
        assert_eq!(d.text(), "| a   | b   |\n| --- | --- |\n| cc  | d   |");
    }

    #[test]
    fn reemplazar_todo() {
        let mut d = doc_with("a b a");
        let n = d.replace_all("a", "x", true, Instant::now());
        assert_eq!(n, 1 + 1);
        assert_eq!(d.text(), "x b x");
    }

    #[test]
    fn guardar_y_autoguardado() {
        let dir = tmp("save");
        let store = dir.join("state");
        let f = dir.join("n.md");
        fs::write(&f, "uno").unwrap();
        let mut d = Document::open(2, f.clone(), ViewMode::Edit);
        d.editor.perform(Action::Move(Motion::End));
        let t0 = Instant::now();
        d.perform(Action::Edit(Edit::Insert('!')), t0);
        assert!(!d.wants_autosave(t0, Duration::from_secs(1)));
        assert!(d.wants_autosave(t0 + Duration::from_secs(2), Duration::from_secs(1)));
        assert_eq!(d.save(&store, false), SaveOutcome::Saved);
        assert_eq!(fs::read_to_string(&f).unwrap(), "uno!");
        assert!(!d.dirty);
        // Se hizo copia de la versión original.
        assert_eq!(fs::read_dir(store.join("backup")).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nunca_sobrescribe_un_cambio_externo() {
        let dir = tmp("conflict");
        let store = dir.join("state");
        let f = dir.join("c.md");
        fs::write(&f, "original").unwrap();
        let mut d = Document::open(3, f.clone(), ViewMode::Edit);
        d.editor.perform(Action::Move(Motion::End));
        d.perform(Action::Edit(Edit::Insert('!')), Instant::now());
        fs::write(&f, "externo").unwrap();
        assert_eq!(d.save(&store, false), SaveOutcome::Conflict);
        assert_eq!(fs::read_to_string(&f).unwrap(), "externo");
        assert!(d.conflict.is_some());
        // Conservar los míos permite guardar.
        d.conflict_keep_mine(Instant::now());
        assert_eq!(d.save(&store, false), SaveOutcome::Saved);
        assert_eq!(fs::read_to_string(&f).unwrap(), "original!");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cambio_externo_sin_ediciones_recarga() {
        let dir = tmp("reload");
        let store = dir.join("state");
        let f = dir.join("r.md");
        fs::write(&f, "uno").unwrap();
        let mut d = Document::open(4, f.clone(), ViewMode::Read);
        fs::write(&f, "dos").unwrap();
        d.on_disk_change(&store, Instant::now());
        assert_eq!(d.text(), "dos");
        assert!(d.conflict.is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cambio_externo_con_ediciones_es_conflicto_y_recargar_lo_resuelve() {
        let dir = tmp("reload2");
        let store = dir.join("state");
        let f = dir.join("r.md");
        fs::write(&f, "uno").unwrap();
        let mut d = Document::open(5, f.clone(), ViewMode::Edit);
        d.editor.perform(Action::Move(Motion::End));
        d.perform(Action::Edit(Edit::Insert('x')), Instant::now());
        fs::write(&f, "externo").unwrap();
        d.on_disk_change(&store, Instant::now());
        assert!(d.conflict.is_some());
        assert!(!d.wants_autosave(
            Instant::now() + Duration::from_secs(9),
            Duration::from_secs(1)
        ));
        d.conflict_toggle_diff();
        assert!(d.conflict.as_ref().unwrap().diff.is_some());
        d.conflict_reload(&store, Instant::now());
        assert_eq!(d.text(), "externo");
        assert!(!d.dirty);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nuevo_sin_ruta_pide_guardar_como() {
        let dir = tmp("new");
        let store = dir.join("state");
        let mut d = Document::untitled(6, 1, ViewMode::Edit);
        d.perform(Action::Edit(Edit::Insert('a')), Instant::now());
        assert_eq!(d.save(&store, false), SaveOutcome::NeedPath);
        d.maybe_save_recovery(&store, Instant::now());
        assert_eq!(files::list_recovery(&store).len(), 1);
        assert_eq!(d.save_as(dir.join("nuevo.md"), &store), SaveOutcome::Saved);
        assert_eq!(fs::read_to_string(dir.join("nuevo.md")).unwrap(), "a");
        assert!(files::list_recovery(&store).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn el_diff_marca_cambios() {
        let d = line_diff("a\nb\n", "a\nc\n");
        assert!(d.contains(&('-', "b".into())));
        assert!(d.contains(&('+', "c".into())));
        assert!(d.contains(&(' ', "a".into())));
    }
}

#[cfg(test)]
mod medicion {
    use super::*;

    /// Medición manual: FOLIO_BIG=/ruta/archivo cargo test --release medicion -- --nocapture
    #[test]
    fn tiempos_con_archivo_grande() {
        let Ok(path) = std::env::var("FOLIO_BIG") else {
            return;
        };
        let text = std::fs::read_to_string(path).unwrap();
        let t = Instant::now();
        let ed: text_editor::Content = text_editor::Content::with_text(&text);
        println!("editor Content::with_text: {:?}", t.elapsed());
        let t = Instant::now();
        let s = ed.text();
        println!("editor.text(): {:?} ({} bytes)", t.elapsed(), s.len());
        let t = Instant::now();
        let _h = markdown_text::headings(&text);
        println!("headings: {:?}", t.elapsed());
        let t = Instant::now();
        let _s = markdown_text::stats(&text);
        println!("stats: {:?}", t.elapsed());
        let t = Instant::now();
        let md = markdown::Content::parse(&text);
        println!(
            "markdown::Content::parse: {:?} ({} items)",
            t.elapsed(),
            md.items().len()
        );
        let t = Instant::now();
        let _ = files::hash_str(&text);
        println!("hash: {:?}", t.elapsed());
    }
}
