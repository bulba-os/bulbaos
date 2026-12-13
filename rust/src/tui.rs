use crate::install::{reconcile_startup, InstallPolicy, Installer};
use crate::model::RepoEntry;
use crate::repo;
use crate::search::{search, Hit};
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};
use std::path::Path;

struct Row {
    name: String,
    version: String,
    installed: bool,
    desc: String,
}

fn rows(hits: &[Hit]) -> Vec<Row> {
    hits.iter()
        .map(|h| Row {
            name: h.entry.meta.name.clone(),
            version: h.entry.meta.version.clone(),
            installed: h.installed,
            desc: h.entry.meta.desc.clone(),
        })
        .collect()
}

pub fn run(root: &Path, insecure: bool) -> Result<()> {
    reconcile_startup(root)?;
    let (repos, entries) = repo::all(root, insecure)?;
    let mut state = crate::db::load(root)?;
    let mut query = String::new();
    let mut status = String::from("type to search · i install · r remove · q quit");
    let mut search_mode = false;
    let mut selected = 0usize;
    let mut terminal = ratatui::init();
    let result = (|| -> Result<()> {
        loop {
            let hits = search(&entries, &state, &query);
            let view = rows(&hits);
            if selected >= view.len() {
                selected = view.len().saturating_sub(1);
            }
            terminal.draw(|f| {
                let chunks = Layout::vertical([
                    Constraint::Length(3),
                    Constraint::Min(0),
                    Constraint::Length(2),
                ])
                .split(f.area());
                let title = Paragraph::new(Line::from(vec![
                    Span::styled(
                        " bulb ",
                        Style::default()
                            .fg(Color::Black)
                            .bg(Color::Rgb(180, 240, 60)),
                    ),
                    Span::raw(if query.is_empty() {
                        " search packages".to_string()
                    } else {
                        format!(" /{query}")
                    }),
                ]))
                .block(Block::default().borders(Borders::ALL));
                f.render_widget(title, chunks[0]);
                let items: Vec<ListItem> = view
                    .iter()
                    .map(|r| {
                        let mark = if r.installed { "●" } else { " " };
                        ListItem::new(Line::from(vec![
                            Span::styled(mark, Style::default().fg(Color::Green)),
                            Span::raw(format!(" {:<28}", r.name)),
                            Span::styled(
                                format!("{:<14}", r.version),
                                Style::default().fg(Color::DarkGray),
                            ),
                            Span::raw(r.desc.clone()),
                        ]))
                    })
                    .collect();
                let list = List::new(items)
                    .block(
                        Block::default()
                            .borders(Borders::ALL)
                            .title(if search_mode {
                                " search "
                            } else {
                                " packages "
                            }),
                    )
                    .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
                    .highlight_symbol("› ");
                let mut ls = ListState::default();
                if !view.is_empty() {
                    ls.select(Some(selected));
                }
                f.render_stateful_widget(list, chunks[1], &mut ls);
                f.render_widget(
                    Paragraph::new(status.clone()).block(Block::default().borders(Borders::ALL)),
                    chunks[2],
                );
            })?;
            let Event::Key(k) = event::read()? else {
                continue;
            };
            if k.kind != KeyEventKind::Press {
                continue;
            }
            if search_mode {
                match k.code {
                    KeyCode::Esc => {
                        search_mode = false;
                        query.clear();
                    }
                    KeyCode::Enter => search_mode = false,
                    KeyCode::Backspace => {
                        query.pop();
                    }
                    KeyCode::Char(c) => query.push(c),
                    _ => {}
                }
                selected = 0;
                continue;
            }
            match k.code {
                KeyCode::Char('q') => break,
                KeyCode::Char('/') => {
                    search_mode = true;
                    query.clear();
                    selected = 0;
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    if selected + 1 < view.len() {
                        selected += 1;
                    }
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    selected = selected.saturating_sub(1);
                }
                KeyCode::Char('i') => {
                    if let Some(h) = hits.get(selected) {
                        status = format!("installing {}…", h.entry.meta.name);
                        terminal.draw(|f| {
                            f.render_widget(Paragraph::new(status.clone()), f.area());
                        })?;
                        let mut inst = Installer::new(root, &entries, &repos, insecure)?;
                        match inst.install(std::slice::from_ref(&h.entry.meta.name), true) {
                            Ok(v) => status = format!("installed {} package(s)", v.len()),
                            Err(e) => status = format!("error: {e}"),
                        }
                        state = crate::db::load(root)?;
                    }
                }
                KeyCode::Char('r') => {
                    if let Some(h) = hits.get(selected) {
                        status = format!("removing {}…", h.entry.meta.name);
                        let mut inst = Installer::new(root, &entries, &repos, insecure)?;
                        match inst.remove(std::slice::from_ref(&h.entry.meta.name)) {
                            Ok(v) => status = format!("removed {}", v.join(", ")),
                            Err(e) => status = format!("error: {e}"),
                        }
                        state = crate::db::load(root)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}

/// Select one of the search hits. Returns None if the user quits.
pub fn pick(
    entries: &[RepoEntry],
    hits: &[Hit],
    root: &Path,
    insecure: bool,
    policy: InstallPolicy,
) -> Result<Option<RepoEntry>> {
    reconcile_startup(root)?;
    let mut state = crate::db::load(root)?;
    let mut selected = 0usize;
    let (repos, _) = repo::all(root, insecure)?;
    let mut terminal = ratatui::init();
    let mut chosen = None;
    let result = (|| -> Result<()> {
        loop {
            terminal.draw(|f| {
                let chunks =
                    Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).split(f.area());
                f.render_widget(
                    Paragraph::new("choose a package · enter install · q quit"),
                    chunks[0],
                );
                let items: Vec<ListItem> = hits
                    .iter()
                    .map(|h| {
                        ListItem::new(format!(
                            "{:<28} {:<14} {}",
                            h.entry.meta.name, h.entry.meta.version, h.entry.meta.desc
                        ))
                    })
                    .collect();
                let mut ls = ListState::default();
                ls.select(Some(selected));
                f.render_stateful_widget(
                    List::new(items)
                        .highlight_style(Style::default().add_modifier(Modifier::REVERSED)),
                    chunks[1],
                    &mut ls,
                );
            })?;
            let Event::Key(k) = event::read()? else {
                continue;
            };
            if k.kind != KeyEventKind::Press {
                continue;
            }
            match k.code {
                KeyCode::Char('q') | KeyCode::Esc => break,
                KeyCode::Enter => {
                    chosen = hits.get(selected).map(|h| h.entry.clone());
                    break;
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    if selected + 1 < hits.len() {
                        selected += 1;
                    }
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    selected = selected.saturating_sub(1);
                }
                _ => {}
            }
        }
        if let Some(c) = &chosen {
            let mut inst = Installer::new_with_policy(root, entries, &repos, insecure, policy)?;
            inst.install(std::slice::from_ref(&c.meta.name), true)?;
            state = crate::db::load(root)?;
            let _ = state;
        }
        Ok(())
    })();
    ratatui::restore();
    result?;
    Ok(chosen)
}
