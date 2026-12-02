//! Import des carnets OneNote ouverts sur ce PC.
//!
//! OneNote (version de bureau) garde ses notes dans un cache propriétaire que personne ne sait
//! relire directement. On lui demande donc de les exporter lui-même : un script PowerShell
//! (`onenote.ps1`) parcourt les carnets par l'interface d'automatisation de OneNote et publie
//! chaque page en PDF ; Calame transforme ces PDF en pages à fond d'image, rangées comme dans
//! OneNote : carnet → cahier, groupe de sections et section → dossier, page → page.
//!
//! Tout se passe dans un fil séparé et la fenêtre d'état ne bloque rien : on peut continuer à
//! écrire pendant l'import. Les pages déjà importées sont retenues (réglage `onenote:<id>`) et ne
//! sont pas importées une seconde fois.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use calame_core::{NodeId, NodeKind};
use calame_export::{render_pdf_pages, RenderedPage};
use calame_storage::ImportedPage;

use crate::i18n::t;
use crate::theme::{self, Weight};
use crate::widgets::{Button, ButtonStyle};
use crate::CalameApp;

/// Le script, écrit tel quel dans un fichier temporaire à chaque import.
const SCRIPT: &str = include_str!("onenote.ps1");
/// Pixels par unité de page des pages importées (comme pour un PDF).
const PIXELS_PER_UNIT: f32 = 1.5;
/// Préfixe des réglages qui retiennent les pages déjà importées.
const KNOWN_PREFIX: &str = "onenote:";
/// Temps maximal passé à ranger des pages à chaque image affichée : l'interface reste fluide.
const FRAME_BUDGET: Duration = Duration::from_millis(12);
/// La bibliothèque est rafraîchie (et donc visible) toutes les N pages importées.
const REFRESH_EVERY: usize = 10;

/// Ce que le fil de lecture annonce à l'interface.
enum Msg {
    Total(usize),
    Container {
        depth: usize,
        name: String,
    },
    Page {
        depth: usize,
        id: String,
        name: String,
        pages: Vec<RenderedPage>,
    },
    Skipped,
    Failed {
        name: String,
        message: String,
    },
    /// Clé de traduction du message d'erreur.
    Fatal(&'static str),
    Done,
}

/// Un import en cours (ou terminé, tant que la fenêtre n'est pas fermée).
pub struct Import {
    receiver: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
    /// Matière « OneNote », créée à la première page.
    root: Option<NodeId>,
    /// Carnet puis dossiers en cours : l'élément à la profondeur `d` est à l'indice `d`.
    stack: Vec<NodeId>,
    /// Éléments déjà trouvés ou créés, par parent et par nom.
    created: HashMap<(NodeId, String), NodeId>,
    total: usize,
    /// Pages traitées : importées, ignorées ou en échec.
    handled: usize,
    imported: usize,
    skipped: usize,
    failures: Vec<String>,
    current: String,
    finished: bool,
    cancelled: bool,
    error: Option<&'static str>,
    since_refresh: usize,
}

impl Import {
    fn progress(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.handled as f32 / self.total as f32).min(1.0)
        }
    }
}

fn plural(count: usize) -> &'static str {
    if count > 1 {
        "s"
    } else {
        ""
    }
}

impl CalameApp {
    /// Lance l'import de tous les carnets OneNote.
    pub(crate) fn start_onenote_import(&mut self, ctx: &egui::Context) {
        if self.onenote.is_some() {
            self.error = Some(t("onenote-already").into());
            return;
        }
        if !cfg!(windows) {
            self.error = Some(t("onenote-unsupported").into());
            return;
        }
        let known = self.store.setting_keys_with_prefix(KNOWN_PREFIX);
        let known: Vec<String> = self
            .report(known)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|key| key.strip_prefix(KNOWN_PREFIX).map(str::to_owned))
            .collect();
        let (sender, receiver) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let (ctx, cancel) = (ctx.clone(), cancel.clone());
            std::thread::spawn(move || {
                let reporter = Reporter { sender, ctx };
                run_script(&reporter, &known, &cancel);
                reporter.send(Msg::Done);
            });
        }
        self.status = None;
        self.error = None;
        self.onenote = Some(Import {
            receiver,
            cancel,
            root: None,
            stack: Vec::new(),
            created: HashMap::new(),
            total: 0,
            handled: 0,
            imported: 0,
            skipped: 0,
            failures: Vec::new(),
            current: t("onenote-preparing").into(),
            finished: false,
            cancelled: false,
            error: None,
            since_refresh: 0,
        });
        ctx.request_repaint();
    }

    /// Range dans la bibliothèque ce que le fil de lecture a préparé, puis affiche la fenêtre.
    pub(crate) fn poll_onenote(&mut self, ctx: &egui::Context) {
        let Some(mut run) = self.onenote.take() else {
            return;
        };
        let started = Instant::now();
        let was_finished = run.finished;
        while !run.finished && started.elapsed() < FRAME_BUDGET {
            match run.receiver.try_recv() {
                Ok(msg) => self.apply_onenote(&mut run, msg),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    run.finished = true;
                    break;
                }
            }
        }
        if run.finished {
            if !was_finished {
                // Tout est rangé : la bibliothèque montre le résultat, et un message le résume.
                self.refresh();
                self.status = Some(summary(&run));
            }
        } else {
            // On repasse tant qu'il reste des messages ou qu'une page est en cours d'export.
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        if show_window(ctx, &mut run) {
            return;
        }
        self.onenote = Some(run);
    }

    fn apply_onenote(&mut self, run: &mut Import, msg: Msg) {
        match msg {
            Msg::Total(total) => run.total = total,
            Msg::Container { depth, name } => {
                run.current.clone_from(&name);
                self.onenote_container(run, depth, &name);
            }
            Msg::Page {
                depth,
                id,
                name,
                pages,
            } => {
                run.current.clone_from(&name);
                run.handled += 1;
                if self.onenote_page(run, depth, &name, &pages) {
                    self.save_setting(&format!("{KNOWN_PREFIX}{id}"), "1");
                    run.imported += 1;
                    run.since_refresh += 1;
                    if run.since_refresh >= REFRESH_EVERY {
                        self.refresh();
                        run.since_refresh = 1;
                    }
                } else {
                    run.failures.push(name);
                }
            }
            Msg::Skipped => {
                run.handled += 1;
                run.skipped += 1;
            }
            Msg::Failed { name, message } => {
                run.handled += 1;
                run.failures.push(format!("{name} : {message}"));
            }
            Msg::Fatal(key) => run.error = Some(key),
            Msg::Done => {
                run.finished = true;
                run.cancelled = run.cancel.load(Ordering::Relaxed);
            }
        }
    }

    /// Matière qui reçoit les carnets importés.
    fn onenote_root(&mut self, run: &mut Import) -> Option<NodeId> {
        if let Some(root) = run.root {
            return Some(root);
        }
        let name = t("onenote-subject");
        let existing = self
            .tree
            .children(None)
            .iter()
            .find(|n| n.name == name)
            .map(|n| n.id);
        let id = match existing {
            Some(id) => id,
            None => {
                let created = self.store.create_node(None, NodeKind::Subject, name);
                self.report(created)?.id
            }
        };
        run.root = Some(id);
        Some(id)
    }

    /// Trouve ou crée le carnet (profondeur 0) ou le dossier qui porte ce nom.
    fn onenote_container(&mut self, run: &mut Import, depth: usize, name: &str) {
        run.stack.truncate(depth);
        let parent = if depth == 0 {
            self.onenote_root(run)
        } else {
            run.stack.last().copied()
        };
        let Some(parent) = parent else {
            return;
        };
        let key = (parent, name.to_owned());
        let id = if let Some(id) = run.created.get(&key) {
            *id
        } else {
            let existing = self
                .tree
                .children(Some(parent))
                .iter()
                .find(|n| n.kind != NodeKind::Page && n.name == name)
                .map(|n| n.id);
            let id = match existing {
                Some(id) => id,
                None => {
                    let kind = if depth == 0 {
                        NodeKind::Notebook
                    } else {
                        NodeKind::Folder
                    };
                    let created = self.store.create_node(Some(parent), kind, name);
                    match self.report(created) {
                        Some(node) => node.id,
                        None => return,
                    }
                }
            };
            run.created.insert(key, id);
            id
        };
        run.stack.push(id);
    }

    /// Ajoute les pages d'une page OneNote (plusieurs si elle est longue) ; `true` si tout a réussi.
    fn onenote_page(
        &mut self,
        run: &Import,
        depth: usize,
        name: &str,
        pages: &[RenderedPage],
    ) -> bool {
        let Some(parent) = run
            .stack
            .get(depth.saturating_sub(1))
            .or_else(|| run.stack.last())
            .copied()
        else {
            return false;
        };
        for (i, page) in pages.iter().enumerate() {
            let title = if i == 0 {
                name.to_owned()
            } else {
                format!("{name} ({})", i + 1)
            };
            let imported = ImportedPage {
                mime: "image/png".into(),
                width: page.width,
                height: page.height,
                data: page.png.clone(),
            };
            let result = self.store.import_page(parent, &title, &imported);
            if self.report(result).is_none() {
                return false;
            }
        }
        true
    }
}

fn summary(run: &Import) -> String {
    let mut text = format!(
        "OneNote : {} page{} importée{}",
        run.imported,
        plural(run.imported),
        plural(run.imported)
    );
    if run.skipped > 0 {
        text += &format!(", {} déjà présente{}", run.skipped, plural(run.skipped));
    }
    if !run.failures.is_empty() {
        text += &format!(", {} en échec", run.failures.len());
    }
    text + "."
}

/// Fenêtre d'état, déplaçable et repliable, qui laisse tout le reste utilisable. `true` : fermée.
fn show_window(ctx: &egui::Context, run: &mut Import) -> bool {
    let mut close = false;
    let screen = ctx.content_rect();
    egui::Window::new(
        egui::RichText::new(t("onenote-title")).font(theme::font(15.0, Weight::Semibold)),
    )
    .default_pos(egui::pos2(screen.right() - 372.0, screen.bottom() - 232.0))
    .default_width(340.0)
    .resizable(false)
    .collapsible(true)
    .show(ctx, |ui| {
        ui.set_width(320.0);
        if let Some(key) = run.error {
            ui.colored_label(theme::danger(false), t(key));
        } else if run.finished {
            let key = if run.cancelled {
                "onenote-cancelled"
            } else {
                "onenote-done"
            };
            ui.label(t(key));
        } else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add(egui::Label::new(run.current.as_str()).truncate());
            });
        }
        if run.total > 0 {
            ui.add_space(4.0);
            ui.add(
                egui::ProgressBar::new(run.progress())
                    .text(format!("{} / {}", run.handled, run.total)),
            );
        }
        ui.add_space(4.0);
        ui.label(summary(run));
        if !run.failures.is_empty() {
            egui::CollapsingHeader::new(t("onenote-failures")).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(120.0)
                    .show(ui, |ui| {
                        for failure in &run.failures {
                            ui.add(egui::Label::new(failure.as_str()).wrap());
                        }
                    });
            });
        }
        if !run.finished {
            ui.label(
                egui::RichText::new(t("onenote-keep-working"))
                    .size(12.0)
                    .weak(),
            );
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if run.finished {
                close = Button::new(t("onenote-close"), ButtonStyle::Primary)
                    .height(32.0)
                    .show(ui)
                    .clicked();
            } else if run.cancel.load(Ordering::Relaxed) {
                ui.add_enabled(false, egui::Label::new(t("onenote-cancelling")));
            } else if Button::new(t("onenote-cancel"), ButtonStyle::Secondary)
                .height(32.0)
                .show(ui)
                .clicked()
            {
                run.cancel.store(true, Ordering::Relaxed);
            }
        });
    });
    close
}

// ---- Fil de lecture ---------------------------------------------------------------------

struct Reporter {
    sender: Sender<Msg>,
    ctx: egui::Context,
}

impl Reporter {
    fn send(&self, msg: Msg) {
        // Fenêtre fermée entre-temps : personne n'écoute plus, ce n'est pas une erreur.
        let _ = self.sender.send(msg);
        self.ctx.request_repaint();
    }
}

/// Lance le script, lit ses lignes et rend chaque PDF en images.
fn run_script(reporter: &Reporter, known: &[String], cancel: &AtomicBool) {
    let dir = std::env::temp_dir().join(format!("calame-onenote-{}", std::process::id()));
    let result = run_script_in(reporter, known, cancel, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(key) = result {
        reporter.send(Msg::Fatal(key));
    }
}

fn run_script_in(
    reporter: &Reporter,
    known: &[String],
    cancel: &AtomicBool,
    dir: &Path,
) -> Result<(), &'static str> {
    std::fs::create_dir_all(dir).map_err(|_| "onenote-failed")?;
    // PowerShell 5 ne lit l'UTF-8 que s'il est annoncé par une marque en tête de fichier.
    let script_path = dir.join("onenote.ps1");
    std::fs::write(&script_path, format!("\u{feff}{SCRIPT}")).map_err(|_| "onenote-failed")?;
    let known_path = dir.join("known.txt");
    std::fs::write(&known_path, known.join("\n")).map_err(|_| "onenote-failed")?;

    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .arg("-Out")
        .arg(dir.join("pdf"))
        .arg("-Known")
        .arg(&known_path)
        // Pour essayer sans tout importer : CALAME_ONENOTE_LIMIT=3.
        .args(
            std::env::var("CALAME_ONENOTE_LIMIT")
                .ok()
                .filter(|n| n.parse::<u32>().is_ok())
                .map(|n| ["-Limit".to_owned(), n])
                .into_iter()
                .flatten(),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Pas de fenêtre de console qui clignote.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|_| "onenote-failed")?;
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        return Err("onenote-failed");
    };

    let mut reader = BufReader::new(stdout);
    let mut raw = Vec::new();
    let mut finished = false;
    let mut outcome = Ok(());
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            break;
        }
        raw.clear();
        match reader.read_until(b'\n', &mut raw) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&raw);
        match parse_line(line.trim_end_matches(['\r', '\n'])) {
            Line::Total(n) => reporter.send(Msg::Total(n)),
            Line::Container { depth, name } => reporter.send(Msg::Container { depth, name }),
            Line::Skipped => reporter.send(Msg::Skipped),
            Line::Failed { name, message } => reporter.send(Msg::Failed { name, message }),
            Line::Page {
                depth,
                id,
                name,
                pdf,
            } => reporter.send(match render(&pdf) {
                Ok(pages) => Msg::Page {
                    depth,
                    id,
                    name,
                    pages,
                },
                Err(message) => Msg::Failed { name, message },
            }),
            Line::Fatal(code) => {
                outcome = Err(match code.as_str() {
                    "onenote-missing" => "onenote-missing",
                    "onenote-hierarchy" => "onenote-hierarchy",
                    _ => "onenote-failed",
                });
            }
            Line::Done => finished = true,
            Line::Unknown => {}
        }
    }
    let _ = child.wait();
    if outcome.is_ok() && !finished && !cancel.load(Ordering::Relaxed) {
        outcome = Err("onenote-failed");
    }
    outcome
}

/// Lit le PDF publié par OneNote, puis le supprime : il pèse plus lourd que les images.
fn render(pdf: &Path) -> Result<Vec<RenderedPage>, String> {
    let bytes = std::fs::read(pdf).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(pdf);
    render_pdf_pages(bytes, PIXELS_PER_UNIT).map_err(|e| e.to_string())
}

#[derive(Debug, PartialEq)]
enum Line {
    Total(usize),
    Container {
        depth: usize,
        name: String,
    },
    Page {
        depth: usize,
        id: String,
        name: String,
        pdf: PathBuf,
    },
    Skipped,
    Failed {
        name: String,
        message: String,
    },
    Fatal(String),
    Done,
    Unknown,
}

/// Une ligne du script (voir l'en-tête de `onenote.ps1`).
fn parse_line(line: &str) -> Line {
    let fields: Vec<&str> = line.split('\t').collect();
    let depth = |i: usize| fields.get(i).and_then(|f| f.parse::<usize>().ok());
    let text = |i: usize| fields.get(i).map_or_else(String::new, |f| (*f).to_owned());
    match (fields.first().copied(), fields.len()) {
        (Some("T"), 2) => fields[1].parse().map_or(Line::Unknown, Line::Total),
        (Some("C"), 3) => depth(1).map_or(Line::Unknown, |depth| Line::Container {
            depth,
            name: text(2),
        }),
        (Some("P"), 5) => depth(1).map_or(Line::Unknown, |depth| Line::Page {
            depth,
            id: text(2),
            name: text(3),
            pdf: PathBuf::from(text(4)),
        }),
        (Some("S"), 3) => Line::Skipped,
        (Some("F"), 4) => Line::Failed {
            name: text(2),
            message: text(3),
        },
        (Some("E"), 2) => Line::Fatal(text(1)),
        (Some("D"), 1) => Line::Done,
        _ => Line::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_lines_are_understood() {
        assert_eq!(parse_line("T\t44"), Line::Total(44));
        assert_eq!(
            parse_line("C\t1\tTd -1"),
            Line::Container {
                depth: 1,
                name: "Td -1".into()
            }
        );
        assert_eq!(
            parse_line("P\t2\t{A}{1}{B}\tExercice 1\tC:\\tmp\\00001.pdf"),
            Line::Page {
                depth: 2,
                id: "{A}{1}{B}".into(),
                name: "Exercice 1".into(),
                pdf: PathBuf::from("C:\\tmp\\00001.pdf")
            }
        );
        assert_eq!(parse_line("S\t2\tDéjà là"), Line::Skipped);
        assert_eq!(
            parse_line("F\t2\tPage\tpas de fichier"),
            Line::Failed {
                name: "Page".into(),
                message: "pas de fichier".into()
            }
        );
        assert_eq!(
            parse_line("E\tonenote-missing"),
            Line::Fatal("onenote-missing".into())
        );
        assert_eq!(parse_line("D"), Line::Done);
        assert_eq!(parse_line("n'importe quoi"), Line::Unknown);
        assert_eq!(parse_line("P\tx\ty"), Line::Unknown);
    }

    #[test]
    fn the_script_documents_every_line_it_emits() {
        for code in ["T", "C", "P", "S", "F", "E", "D"] {
            assert!(
                SCRIPT.contains(&format!("#   {code}")),
                "ligne {code} non documentée"
            );
        }
    }

    /// Essai réel, avec le OneNote de ce PC : `cargo test -p calame-app -- --ignored onenote`.
    #[test]
    #[ignore = "demande OneNote de bureau et des carnets ouverts"]
    fn real_onenote_pages_are_exported_and_rendered() {
        std::env::set_var("CALAME_ONENOTE_LIMIT", "2");
        let (sender, receiver) = channel();
        let reporter = Reporter {
            sender,
            ctx: egui::Context::default(),
        };
        let cancel = AtomicBool::new(false);
        run_script(&reporter, &[], &cancel);
        drop(reporter);
        let (mut pages, mut containers, mut failed) = (0, 0, 0);
        for msg in receiver {
            match msg {
                Msg::Page { pages: p, .. } => {
                    assert!(!p.is_empty() && p.iter().all(|r| r.png.len() > 1000));
                    pages += 1;
                }
                Msg::Container { .. } => containers += 1,
                Msg::Failed { .. } | Msg::Fatal(_) => failed += 1,
                _ => {}
            }
        }
        assert_eq!((pages, failed), (2, 0));
        assert!(containers > 0);
    }
}
