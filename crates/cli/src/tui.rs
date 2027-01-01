use maestro_core::{Thing, describe, detect, file_name, run, store};
use ratatui::{
    Frame,
    crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    layout::{Constraint, Layout, Position},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Padding, Paragraph, Wrap},
};
use std::{cell::Cell, path::PathBuf, sync::mpsc, thread, time::Duration};

struct Palette {
    bg: Color,
    ink: Color,
    soft: Color,
    line: Color,
    accent: Color,
}

fn palette(t: store::Theme) -> Palette {
    let c = Color::from_u32;
    match t {
        store::Theme::Bosque => {
            Palette { bg: c(0x14251d), ink: c(0xf4f2e8), soft: c(0xa9c2a8), line: c(0x44685a), accent: c(0xe6cf9c) }
        }
        store::Theme::Atardecer => {
            Palette { bg: c(0x2b0616), ink: c(0xfff4ee), soft: c(0xffc2a1), line: c(0x8e1230), accent: c(0xa5e8ff) }
        }
        store::Theme::Color(r, g, b) => {
            let [r, g, b] = [r, g, b].map(i32::from);
            let gray = (r + g + b) / 3;
            // Se apaga lo chillón y se acerca a negro o a blanco según para qué sea.
            let tone = |to: i32, part: i32| {
                let [r, g, b] = [r, g, b].map(|v| {
                    let calm = gray + (v - gray).clamp(-36, 36);
                    (calm + (to - calm) * part / 100).clamp(0, 255) as u8
                });
                Color::Rgb(r, g, b)
            };
            Palette { bg: tone(0, 76), ink: tone(255, 90), soft: tone(255, 45), line: tone(0, 35), accent: c(0xe6cf9c) }
        }
    }
}

#[derive(Default)]
struct Tui {
    input: String,
    theme: store::Theme,
    recents: Vec<PathBuf>,
    notes: Vec<String>,
    selected: Option<usize>,
    message: Option<Result<String, String>>,
    /// `draw` lo ajusta al final real, que depende del ancho.
    scroll: Cell<u16>,
    /// Consulta en marcha: Moodle y los límites tardan y la interfaz no debe congelarse.
    waiting: Option<mpsc::Receiver<Result<String, String>>>,
    quit: bool,
}

pub fn start() -> std::io::Result<()> {
    let mut app = Tui { theme: store::theme(), recents: store::recents(), notes: store::notes(), ..Default::default() };
    // init() restaura la terminal también si algo entra en pánico.
    let mut term = ratatui::init();
    let result = loop {
        if let Err(e) = term.draw(|f| app.draw(f)) {
            break Err(e);
        }
        if app.waiting.is_some() {
            app.poll();
            match event::poll(Duration::from_millis(80)) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(e) => break Err(e),
            }
        }
        match event::read() {
            Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => app.key(k.code, k.modifiers),
            Ok(_) => {}
            Err(e) => break Err(e),
        }
        if app.quit {
            break Ok(());
        }
    };
    ratatui::restore();
    result
}

impl Tui {
    fn key(&mut self, code: KeyCode, mods: KeyModifiers) {
        // AltGr llega como Ctrl+Alt: sin esto no se podrían escribir { [ # @ en un teclado español.
        let ctrl = mods.contains(KeyModifiers::CONTROL) && !mods.contains(KeyModifiers::ALT);
        // Con Bloq Mayús, Windows entrega Ctrl+C como «C».
        let code = match code {
            KeyCode::Char(c) if ctrl => KeyCode::Char(c.to_ascii_lowercase()),
            c => c,
        };
        let scroll = self.scroll.get();
        match code {
            KeyCode::Char('c' | 'q') if ctrl => self.quit = true,
            KeyCode::Char('t') if ctrl => {
                self.theme = self.theme.next();
                if let Err(e) = store::set_theme(self.theme) {
                    self.message = Some(Err(e));
                }
            }
            KeyCode::Char('u') if ctrl => self.edit(String::clear),
            KeyCode::Char(_) if ctrl => {}
            KeyCode::Char(c) => self.edit(|s| s.push(c)),
            KeyCode::Backspace => self.edit(|s| {
                s.pop();
            }),
            KeyCode::Esc if self.input.is_empty() && self.selected.is_none() && self.message.is_none() => {
                self.quit = true
            }
            KeyCode::Esc => self.edit(String::clear),
            KeyCode::PageDown => self.scroll.set(scroll.saturating_add(5)),
            KeyCode::PageUp => self.scroll.set(scroll.saturating_sub(5)),
            KeyCode::Down if self.long() => self.scroll.set(scroll.saturating_add(1)),
            KeyCode::Up if self.long() => self.scroll.set(scroll.saturating_sub(1)),
            KeyCode::Down if !self.recents.is_empty() => {
                self.selected = Some(self.selected.map_or(0, |i| (i + 1).min(self.recents.len() - 1)));
            }
            KeyCode::Up => self.selected = self.selected.and_then(|i| i.checked_sub(1)),
            KeyCode::Enter => self.enter(),
            _ => {}
        }
    }

    fn edit(&mut self, f: impl FnOnce(&mut String)) {
        f(&mut self.input);
        self.selected = None;
        self.message = None;
        self.waiting = None;
        self.scroll.set(0);
    }

    fn poll(&mut self) {
        match self.waiting.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(answer)) => self.message = Some(answer),
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.message = Some(Err("La consulta se interrumpió.".into()))
            }
            _ => return,
        }
        self.waiting = None;
    }

    fn long(&self) -> bool {
        let rows = |m: &str| m.lines().map(|l| 1 + l.chars().count() / 70).sum::<usize>();
        matches!(&self.message, Some(Ok(m) | Err(m)) if rows(m) > 7)
    }

    fn enter(&mut self) {
        let thing = match self.selected.and_then(|i| self.recents.get(i)) {
            Some(p) => Thing::Doc(p.clone()),
            None => detect(&self.input),
        };
        if thing == Thing::Empty || self.waiting.is_some() {
            return;
        }
        self.scroll.set(0);
        if matches!(
            thing,
            Thing::Tasks(false)
                | Thing::Attendance
                | Thing::Limits
                | Thing::Machine
                | Thing::Space(_)
                | Thing::Apps
                | Thing::Launch(_)
                | Thing::Search(..)
                | Thing::Random(..)
        ) {
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || tx.send(run(&thing)));
            self.message = None;
            self.waiting = Some(rx);
            return;
        }
        self.message = Some(run(&thing));
        if matches!(thing, Thing::Doc(_) | Thing::Note(_) | Thing::Theme(_)) && matches!(self.message, Some(Ok(_))) {
            self.input.clear();
            self.selected = None;
            self.theme = store::theme();
            self.recents = store::recents();
            self.notes = store::notes();
        }
    }

    fn draw(&self, f: &mut Frame) {
        let p = palette(self.theme);
        let base = Style::new().bg(p.bg).fg(p.ink);
        f.render_widget(Block::new().style(base), f.area());
        // Una respuesta larga se queda con el sitio de las listas.
        let (answer_h, lists_h) = if self.long() {
            (Constraint::Fill(1), Constraint::Length(0))
        } else {
            (Constraint::Max(9), Constraint::Min(4))
        };
        let [head, tray, answer, lists, foot] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(3), answer_h, lists_h, Constraint::Length(1)])
                .horizontal_margin(2)
                .areas(f.area());

        f.render_widget(
            Line::from(vec![
                Span::raw("m").bold(),
                Span::styled("● ", Style::new().fg(p.accent)),
                Span::raw("Maestro").bold(),
            ]),
            head,
        );

        let boxed = |c| {
            Block::bordered()
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(c))
                .padding(Padding::horizontal(1))
        };
        let block = boxed(p.accent);
        let inner = block.inner(tray);
        // Se ve siempre el final de lo escrito, aunque no quepa entero.
        let width = Line::raw(&self.input).width();
        let skip = (width + 1).saturating_sub(inner.width as usize) as u16;
        let text = if self.input.is_empty() {
            Line::styled("Escribe algo y mira qué pasa…", Style::new().fg(p.soft))
        } else {
            Line::raw(&self.input)
        };
        f.render_widget(Paragraph::new(text).block(block).scroll((0, skip)), tray);
        f.set_cursor_position(Position::new(inner.x + width as u16 - skip.min(width as u16), inner.y));

        let thing = detect(&self.input);
        let (title, body, tone) = match &self.message {
            _ if self.waiting.is_some() => ("Consultando…", String::new(), p.ink),
            Some(Ok(m)) => ("Listo", m.clone(), p.ink),
            Some(Err(m)) => ("No se pudo", m.clone(), p.accent),
            None if thing == Thing::Empty => {
                ("", "Un archivo, una cuenta, un color, JSON, un enlace o una nota.".into(), p.soft)
            }
            None => {
                let (t, b) = describe(&thing);
                (t, b, p.ink)
            }
        };
        let mut lines = vec![Line::styled(title, Style::new().fg(p.soft))];
        lines.extend(body.lines().map(|l| Line::styled(l.to_string(), Style::new().fg(tone))));
        let text = Paragraph::new(lines).wrap(Wrap { trim: false }).block(Block::new().padding(Padding::horizontal(2)));
        // Las filas reales: una línea larga ocupa varias.
        let end = text.line_count(answer.width).saturating_sub(answer.height as usize) as u16;
        self.scroll.set(self.scroll.get().min(end));
        f.render_widget(text.scroll((self.scroll.get(), 0)), answer);

        let [left, right] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).spacing(2).areas(lists);
        let recents: Vec<Line> = self
            .recents
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let style = if self.selected == Some(i) {
                    Style::new().bg(p.accent).fg(p.bg).add_modifier(Modifier::BOLD)
                } else {
                    Style::new()
                };
                Line::styled(format!(" {} ", file_name(r)), style)
            })
            .collect();
        let notes: Vec<Line> = self.notes.iter().map(|n| Line::raw(n.as_str())).collect();
        let or = |v: Vec<Line<'static>>, s: &'static str| {
            if v.is_empty() { vec![Line::styled(s, Style::new().fg(p.soft))] } else { v }
        };
        f.render_widget(
            Paragraph::new(or(recents, "Aquí verás lo último que abras.")).block(boxed(p.line).title(" Recientes ")),
            left,
        );
        let notes: Vec<Line<'static>> = notes.into_iter().map(|l| Line::raw(l.to_string())).collect();
        f.render_widget(
            Paragraph::new(or(notes, "Escribe una frase y Enter.")).block(boxed(p.line).title(" Notas ")),
            right,
        );

        f.render_widget(
            Line::styled(
                if self.long() {
                    "↑ ↓ moverse   Esc volver"
                } else {
                    "Enter actuar   ↓ recientes   Ctrl+T tema   Esc salir"
                },
                Style::new().fg(p.soft),
            ),
            foot,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn screen(app: &Tui, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| app.draw(f)).unwrap();
        t.backend().to_string()
    }

    #[test]
    fn responde_mientras_se_escribe() {
        let mut a = Tui::default();
        for c in "2+3*4".chars() {
            a.key(KeyCode::Char(c), KeyModifiers::NONE);
        }
        let s = screen(&a, 80, 24);
        assert!(s.contains("Una cuenta") && s.contains("14"), "{s}");
        a.key(KeyCode::Esc, KeyModifiers::NONE);
        assert!(a.input.is_empty() && !a.quit);
        a.key(KeyCode::Char('{'), KeyModifiers::CONTROL | KeyModifiers::ALT);
        assert_eq!(a.input, "{");
        a.key(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(a.quit);
    }

    #[test]
    fn una_respuesta_larga_se_puede_recorrer() {
        let body: Vec<String> =
            (0..60).map(|i| format!("tarea {i} {}", "de una materia con nombre largo ".repeat(4))).collect();
        let mut a = Tui { message: Some(Ok(body.join("\n"))), ..Default::default() };
        assert!(screen(&a, 80, 24).contains("tarea 5") && !screen(&a, 80, 24).contains("Recientes"));
        for _ in 0..100 {
            a.key(KeyCode::PageDown, KeyModifiers::NONE);
            screen(&a, 80, 24);
        }
        assert!(screen(&a, 80, 24).contains("tarea 59"));
        // Pasarse del final no deja las teclas muertas.
        for _ in 0..6 {
            a.key(KeyCode::PageUp, KeyModifiers::NONE);
        }
        assert!(!screen(&a, 80, 24).contains("tarea 59"));
        a.key(KeyCode::Esc, KeyModifiers::NONE);
        assert!(!a.quit && a.message.is_none());
        a.key(KeyCode::Char('C'), KeyModifiers::CONTROL);
        assert!(a.quit);
    }

    #[test]
    fn cabe_en_cualquier_tamano() {
        let a = Tui {
            input: "ñ".repeat(300),
            recents: vec!["/a/apuntes.md".into()],
            selected: Some(0),
            ..Default::default()
        };
        for (w, h) in [(1, 1), (10, 5), (40, 10), (80, 24), (220, 60)] {
            screen(&a, w, h);
        }
        assert!(screen(&a, 80, 24).contains("apuntes.md"));
    }
}
