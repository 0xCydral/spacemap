//! Interactive mode: a read-only, keyboard-driven view of one scan.
use crate::report::{bar_cells, human, HEAVY_SHARE};
use crate::scan::{scan, Ctx, Node};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Alignment, Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};
use ratatui::{DefaultTerminal, Frame};
use std::cmp::Reverse;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const BAR_WIDTH: usize = 20;
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
/// Keep the progress screen up at least this long, so a fast scan is still seen.
const MIN_PROGRESS: Duration = Duration::from_millis(400);
const LOOSE_FILES: &str = "(files in this folder)";
const HINTS: &str = " ↑↓/jk move  →/l/⏎ open  ←/h/⌫ back  g/G top/end  q quit";

/// One line of the list: a sub-folder, or the files that sit directly in the folder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RowKind {
    Dir(usize),
    Loose,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub kind: RowKind,
    pub name: String,
    pub size: u64,
    pub files: u64,
}

/// The rows of one folder, biggest first. Ties keep folders ahead of loose files.
pub fn rows(node: &Node) -> Vec<Row> {
    let mut rows: Vec<Row> = node
        .children
        .iter()
        .enumerate()
        .map(|(i, c)| Row {
            kind: RowKind::Dir(i),
            name: c.name.clone(),
            size: c.size,
            files: c.files,
        })
        .collect();
    if node.own_files > 0 {
        rows.push(Row {
            kind: RowKind::Loose,
            name: LOOSE_FILES.into(),
            size: node.own_size,
            files: node.own_files,
        });
    }
    rows.sort_by_key(|r| Reverse(r.size));
    rows
}

/// Where the user is: the folders opened so far, and the highlighted row at every level.
pub struct Nav {
    dirs: Vec<usize>,
    selected: Vec<usize>,
}

impl Default for Nav {
    fn default() -> Self {
        Self {
            dirs: Vec::new(),
            selected: vec![0],
        }
    }
}

impl Nav {
    pub fn current<'a>(&self, root: &'a Node) -> &'a Node {
        self.dirs.iter().fold(root, |n, &i| &n.children[i])
    }

    pub fn selected(&self) -> usize {
        self.selected[self.selected.len() - 1]
    }

    /// The path of the current folder, joined from the root's name.
    pub fn path(&self, root: &Node) -> PathBuf {
        let mut path = PathBuf::from(&root.name);
        let mut node = root;
        for &i in &self.dirs {
            node = &node.children[i];
            path.push(&node.name);
        }
        path
    }

    pub fn step(&mut self, delta: isize, len: usize) {
        if len == 0 {
            return;
        }
        let at = (self.selected() as isize + delta).clamp(0, len as isize - 1);
        *self.selected.last_mut().unwrap() = at as usize;
    }

    pub fn jump(&mut self, to_end: bool, len: usize) {
        *self.selected.last_mut().unwrap() = if to_end { len.saturating_sub(1) } else { 0 };
    }

    /// Opens the highlighted folder. Returns false when the row is not a folder.
    pub fn enter(&mut self, root: &Node) -> bool {
        let rows = rows(self.current(root));
        match rows.get(self.selected()).map(|r| r.kind) {
            Some(RowKind::Dir(i)) => {
                self.dirs.push(i);
                self.selected.push(0);
                true
            }
            _ => false,
        }
    }

    /// Goes up one level, back onto the folder just left. Returns false at the root.
    pub fn up(&mut self) -> bool {
        if self.dirs.pop().is_some() {
            self.selected.pop();
            true
        } else {
            false
        }
    }
}

pub struct App {
    root: Node,
    nav: Nav,
    list: ListState,
}

impl App {
    pub fn new(root: Node) -> Self {
        Self {
            root,
            nav: Nav::default(),
            list: ListState::default(),
        }
    }

    /// Applies one key press. Returns true when the user asked to quit.
    pub fn on_key(&mut self, key: KeyEvent) -> bool {
        let len = rows(self.nav.current(&self.root)).len();
        match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => return true,
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Down | KeyCode::Char('j') => self.nav.step(1, len),
            KeyCode::Up | KeyCode::Char('k') => self.nav.step(-1, len),
            KeyCode::Char('g') | KeyCode::Home => self.nav.jump(false, len),
            KeyCode::Char('G') | KeyCode::End => self.nav.jump(true, len),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                self.nav.enter(&self.root);
                self.list = ListState::default(); // new level: scroll from the top
            }
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Backspace => {
                self.nav.up();
                self.list = ListState::default();
            }
            _ => {}
        }
        false
    }
}

/// Cuts `s` from the left to fit `max` cells, so the end of a path stays visible.
fn clip_left(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let tail: String = s.chars().skip(n - max.saturating_sub(1)).collect();
    format!("…{tail}")
}

fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

/// One accent for the selection; ANSI colours so the terminal theme decides the shade.
fn accent() -> Style {
    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
}

/// The percentage is the share of the parent; the bar is relative to the largest sibling,
/// as in ncdu, so a folder whose biggest child holds 20% still reads at a glance.
fn row_line(row: &Row, parent: u64, largest: u64, selected: bool) -> Line<'static> {
    let ratio = |of: u64| {
        if of == 0 {
            0.0
        } else {
            row.size as f64 / of as f64
        }
    };
    let frac = ratio(parent);
    let (filled, empty) = bar_cells(ratio(largest), BAR_WIDTH);
    let bar = if frac >= HEAVY_SHARE {
        Style::new().fg(Color::Yellow)
    } else {
        Style::new()
    };
    let name = match row.kind {
        RowKind::Dir(_) => format!("{}/", row.name),
        RowKind::Loose => row.name.clone(),
    };
    let name_style = match (selected, row.kind) {
        (true, _) => accent(),
        (false, RowKind::Loose) => dim().add_modifier(Modifier::ITALIC),
        (false, RowKind::Dir(_)) => Style::new(),
    };
    Line::from(vec![
        Span::styled(if selected { "▸ " } else { "  " }, accent()),
        Span::styled(
            format!("{:>10}  ", human(row.size)),
            Style::new().add_modifier(Modifier::BOLD),
        ),
        Span::styled("█".repeat(filled), bar),
        Span::styled("·".repeat(empty), dim()),
        Span::raw(format!("  {:>5.1}%  ", frac * 100.0)),
        Span::styled(format!("{:>8}  ", row.files), dim()),
        Span::styled(name, name_style),
    ])
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let node = app.nav.current(&app.root);
    let rows = rows(node);
    let [head, columns, body, files, hints] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(6),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    let width = head.width as usize;

    let path = app.nav.path(&app.root);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                clip_left(&path.display().to_string(), width),
                Style::new().add_modifier(Modifier::BOLD),
            ),
            Line::from(vec![
                Span::styled(human(node.size), Style::new().add_modifier(Modifier::BOLD)),
                Span::styled(format!("  ·  {} files", node.files), dim()),
            ]),
        ]),
        head,
    );
    frame.render_widget(
        Paragraph::new(Line::styled(
            format!(
                "  {:>10}  {:<BAR_WIDTH$}  {:>6}  {:>8}  NAME",
                "SIZE", "SHARE", "", "FILES"
            ),
            dim(),
        )),
        columns,
    );

    let selected = app.nav.selected();
    let items: Vec<ListItem> = if rows.is_empty() {
        vec![ListItem::new(Line::styled("  (empty folder)", dim()))]
    } else {
        // Rows are sorted by size, so the first is the largest; bars scale to it.
        let largest = rows[0].size;
        rows.iter()
            .enumerate()
            .map(|(i, r)| ListItem::new(row_line(r, node.size, largest, i == selected)))
            .collect()
    };
    app.list.select((!rows.is_empty()).then_some(selected));
    frame.render_stateful_widget(List::new(items), body, &mut app.list);

    let block = Block::new()
        .borders(Borders::TOP)
        .border_style(dim())
        .title(Span::styled(" Largest files in this folder ", dim()));
    let inner = block.inner(files);
    frame.render_widget(block, files);
    let room = (inner.width as usize).saturating_sub(14);
    let lines: Vec<Line> = if node.top.is_empty() {
        vec![Line::styled("  no files", dim())]
    } else {
        node.top
            .iter()
            .map(|(size, p)| {
                let rel = p.strip_prefix(&path).unwrap_or(p).display().to_string();
                Line::from(vec![
                    Span::styled(
                        format!("{:>10}  ", human(*size)),
                        Style::new().add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(clip_left(&rel, room)),
                ])
            })
            .collect()
    };
    frame.render_widget(Paragraph::new(lines), inner);
    frame.render_widget(Paragraph::new(Line::styled(HINTS, dim())), hints);
}

fn draw_scanning(frame: &mut Frame, name: &str, files: u64, tick: usize) {
    let [_, mid, _] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(2),
        Constraint::Fill(1),
    ])
    .areas(frame.area());
    let width = mid.width as usize;
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(vec![
                Span::styled(SPINNER[tick % SPINNER.len()], accent()),
                Span::raw(" Scanning "),
                Span::styled(
                    clip_left(name, width.saturating_sub(12)),
                    Style::new().add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::styled(format!("{files} files counted  ·  q to cancel"), dim()),
        ])
        .alignment(Alignment::Center),
        mid,
    );
}

/// Scans `root` on a worker thread, showing progress, then runs the browser until quit.
pub fn run(root: &Path) -> io::Result<()> {
    let meta = fs::metadata(root)?;
    let ctx = Arc::new(Ctx::new(meta.dev(), 0));
    let name = root.display().to_string();
    let worker = {
        let (ctx, root, name) = (Arc::clone(&ctx), root.to_path_buf(), name.clone());
        thread::spawn(move || scan(&root, name, &ctx))
    };
    let mut terminal = ratatui::init(); // also installs a panic hook that restores the terminal
    let result = browse(&mut terminal, &name, &ctx, worker);
    ratatui::restore();
    result
}

fn browse(
    terminal: &mut DefaultTerminal,
    name: &str,
    ctx: &Ctx,
    worker: thread::JoinHandle<Node>,
) -> io::Result<()> {
    let started = Instant::now();
    let mut tick = 0;
    while !(worker.is_finished() && started.elapsed() >= MIN_PROGRESS) {
        let files = ctx.files.load(Ordering::Relaxed);
        terminal.draw(|f| draw_scanning(f, name, files, tick))?;
        tick += 1;
        if event::poll(Duration::from_millis(80))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press
                    && matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
                {
                    return Ok(()); // the scan thread dies with the process
                }
            }
        }
    }
    let root = worker
        .join()
        .map_err(|_| io::Error::other("scan thread panicked"))?;
    let mut app = App::new(root);
    loop {
        terminal.draw(|f| draw(f, &mut app))?;
        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press && app.on_key(key) {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn node(name: &str, size: u64, files: u64, children: Vec<Node>) -> Node {
        Node {
            name: name.into(),
            size,
            files,
            children,
            ..Node::default()
        }
    }

    /// root (10 MiB) -> big (6 MiB) -> inner (4 MiB); small (1 MiB); 3 MiB of loose files.
    fn sample() -> Node {
        const MIB: u64 = 1 << 20;
        let inner = node("inner", 4 * MIB, 10, vec![]);
        let mut big = node("big", 6 * MIB, 40, vec![inner]);
        big.top = vec![(2 * MIB, PathBuf::from("demo/big/blob.bin"))];
        let small = node("small", MIB, 3, vec![]);
        let mut root = node("demo", 10 * MIB, 50, vec![small, big]);
        root.own_size = 3 * MIB;
        root.own_files = 5;
        root.top = vec![(2 * MIB, PathBuf::from("demo/big/blob.bin"))];
        root
    }

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::from(c)
    }

    fn screen(width: u16, height: u16, app: &mut App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        let buf = terminal.backend().buffer();
        buf.content()
            .chunks(width as usize)
            .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn rows_sort_by_size_and_include_loose_files() {
        let names: Vec<_> = rows(&sample()).into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["big", LOOSE_FILES, "small"]);
    }

    #[test]
    fn rows_keep_folders_ahead_of_equal_loose_files() {
        let mut root = node("r", 4, 2, vec![node("d", 2, 1, vec![])]);
        root.own_size = 2;
        root.own_files = 1;
        assert_eq!(rows(&root)[0].kind, RowKind::Dir(0));
    }

    #[test]
    fn step_clamps_at_both_ends() {
        let mut nav = Nav::default();
        nav.step(-1, 3);
        assert_eq!(nav.selected(), 0);
        nav.step(5, 3);
        assert_eq!(nav.selected(), 2);
        nav.jump(false, 3);
        assert_eq!(nav.selected(), 0);
        nav.jump(true, 3);
        assert_eq!(nav.selected(), 2);
        nav.step(1, 0); // an empty folder has nothing to select
        assert_eq!(nav.selected(), 2);
    }

    #[test]
    fn enter_and_up_walk_the_path_and_restore_the_selection() {
        let root = sample();
        let mut nav = Nav::default();
        assert!(nav.enter(&root), "row 0 is the big folder");
        assert_eq!(nav.path(&root), PathBuf::from("demo/big"));
        assert!(nav.enter(&root));
        assert_eq!(nav.path(&root), PathBuf::from("demo/big/inner"));
        assert!(!nav.enter(&root), "inner has no rows to open");
        assert!(nav.up() && nav.up());
        assert!(!nav.up(), "the root has no parent");
        assert_eq!(nav.selected(), 0);

        nav.step(1, 3); // the loose-files row cannot be opened
        assert!(!nav.enter(&root));
        nav.step(1, 3); // small
        assert!(nav.enter(&root));
        nav.up();
        assert_eq!(nav.selected(), 2, "back on the folder just left");
    }

    #[test]
    fn keys_navigate_and_quit() {
        let mut app = App::new(sample());
        assert!(!app.on_key(key(KeyCode::Char('j'))));
        assert!(!app.on_key(key(KeyCode::Char('k'))));
        assert!(!app.on_key(key(KeyCode::Right)));
        assert_eq!(app.nav.path(&app.root), PathBuf::from("demo/big"));
        assert!(!app.on_key(key(KeyCode::Backspace)));
        assert_eq!(app.nav.path(&app.root), PathBuf::from("demo"));
        assert!(!app.on_key(key(KeyCode::Char('G'))));
        assert_eq!(app.nav.selected(), 2);
        assert!(app.on_key(key(KeyCode::Char('q'))));
        assert!(app.on_key(key(KeyCode::Esc)));
        assert!(app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)));
    }

    #[test]
    fn clip_left_keeps_the_end() {
        assert_eq!(clip_left("abc", 5), "abc");
        assert_eq!(clip_left("abcdefgh", 4), "…fgh");
    }

    #[test]
    fn render_shows_path_rows_files_and_hints() {
        let mut app = App::new(sample());
        let text = screen(100, 24, &mut app);
        for want in [
            "demo",
            "10.0 MiB",
            "50 files",
            "▸",
            "big/",
            "small/",
            LOOSE_FILES,
            "60.0%",
            "Largest files in this folder",
            "big/blob.bin",
            "q quit",
        ] {
            assert!(text.contains(want), "missing {want:?} in:\n{text}");
        }
    }

    #[test]
    fn render_follows_navigation_into_a_folder() {
        let mut app = App::new(sample());
        app.on_key(key(KeyCode::Enter));
        let text = screen(100, 24, &mut app);
        assert!(text.contains("demo/big"), "{text}");
        assert!(text.contains("inner/"), "{text}");
        assert!(
            text.contains("blob.bin") || text.contains("no files"),
            "{text}"
        );
    }

    #[test]
    fn render_survives_a_tiny_terminal() {
        let mut app = App::new(sample());
        let _ = screen(20, 5, &mut app);
        let mut empty = App::new(node("e", 0, 0, vec![]));
        assert!(screen(60, 12, &mut empty).contains("(empty folder)"));
    }
}
