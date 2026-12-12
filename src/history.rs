//! Historial de deshacer/rehacer basado en instantáneas, con fusión por tipeo.

use std::time::{Duration, Instant};

const COALESCE: Duration = Duration::from_millis(800);
const MAX_ENTRIES: usize = 400;
const MAX_BYTES: usize = 96 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub text: String,
    /// (línea, columna) del cursor tras la edición.
    pub cursor: (usize, usize),
}

pub struct History {
    stack: Vec<Snapshot>,
    pos: usize,
    last: Option<Instant>,
}

impl History {
    pub fn new(text: String) -> Self {
        History {
            stack: vec![Snapshot {
                text,
                cursor: (0, 0),
            }],
            pos: 0,
            last: None,
        }
    }

    /// Registra el texto tras una edición. Si `coalesce` y la edición anterior
    /// fue reciente, sustituye la última instantánea en vez de añadir otra.
    pub fn record(&mut self, text: String, cursor: (usize, usize), now: Instant, coalesce: bool) {
        if self.stack[self.pos].text == text {
            return;
        }
        let merge = coalesce
            && self.pos > 0
            && self.pos + 1 == self.stack.len()
            && self.last.is_some_and(|t| now.duration_since(t) < COALESCE);
        self.stack.truncate(self.pos + 1);
        let snap = Snapshot { text, cursor };
        if merge {
            self.stack[self.pos] = snap;
        } else {
            self.stack.push(snap);
            self.pos += 1;
        }
        self.last = if coalesce { Some(now) } else { None };
        self.trim();
    }

    fn trim(&mut self) {
        loop {
            let bytes: usize = self.stack.iter().map(|s| s.text.len()).sum();
            if self.stack.len() > 2 && (self.stack.len() > MAX_ENTRIES || bytes > MAX_BYTES) {
                self.stack.remove(0);
                self.pos -= 1;
            } else {
                break;
            }
        }
    }

    pub fn undo(&mut self) -> Option<&Snapshot> {
        if self.pos == 0 {
            return None;
        }
        self.pos -= 1;
        self.last = None;
        Some(&self.stack[self.pos])
    }

    pub fn redo(&mut self) -> Option<&Snapshot> {
        if self.pos + 1 >= self.stack.len() {
            return None;
        }
        self.pos += 1;
        self.last = None;
        Some(&self.stack[self.pos])
    }

    /// Parte de cero con `text` (p. ej. tras recargar desde disco).
    pub fn reset(&mut self, text: String) {
        *self = History::new(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_basico() {
        let t0 = Instant::now();
        let mut h = History::new("a".into());
        h.record("ab".into(), (0, 2), t0, false);
        h.record("abc".into(), (0, 3), t0, false);
        assert_eq!(h.undo().unwrap().text, "ab");
        assert_eq!(h.undo().unwrap().text, "a");
        assert!(h.undo().is_none());
        assert_eq!(h.redo().unwrap().text, "ab");
        assert_eq!(h.redo().unwrap().text, "abc");
        assert!(h.redo().is_none());
    }

    #[test]
    fn tipeo_se_fusiona() {
        let t0 = Instant::now();
        let mut h = History::new(String::new());
        h.record("h".into(), (0, 1), t0, true);
        h.record("ho".into(), (0, 2), t0 + Duration::from_millis(100), true);
        h.record("hol".into(), (0, 3), t0 + Duration::from_millis(200), true);
        assert_eq!(h.undo().unwrap().text, "");
        assert!(h.undo().is_none());
    }

    #[test]
    fn pausa_larga_separa_pasos() {
        let t0 = Instant::now();
        let mut h = History::new(String::new());
        h.record("a".into(), (0, 1), t0, true);
        h.record("ab".into(), (0, 2), t0 + Duration::from_secs(5), true);
        assert_eq!(h.undo().unwrap().text, "a");
    }

    #[test]
    fn editar_tras_deshacer_descarta_rehacer() {
        let t0 = Instant::now();
        let mut h = History::new("a".into());
        h.record("ab".into(), (0, 2), t0, false);
        h.undo();
        h.record("ax".into(), (0, 2), t0, false);
        assert!(h.redo().is_none());
        assert_eq!(h.undo().unwrap().text, "a");
    }

    #[test]
    fn mil_ediciones_ida_y_vuelta() {
        let t0 = Instant::now();
        let mut h = History::new(String::new());
        let mut text = String::new();
        for i in 0..1000 {
            text.push('x');
            h.record(text.clone(), (0, i), t0, false);
        }
        let mut steps = 0;
        while h.undo().is_some() {
            steps += 1;
        }
        // El historial está acotado, pero siempre se puede deshacer y rehacer.
        assert!(steps >= 300);
        while h.redo().is_some() {}
        assert_eq!(h.undo().unwrap().text.len(), 999);
    }

    #[test]
    fn texto_igual_no_registra() {
        let t0 = Instant::now();
        let mut h = History::new("a".into());
        h.record("a".into(), (0, 1), t0, false);
        assert!(h.undo().is_none());
    }
}
