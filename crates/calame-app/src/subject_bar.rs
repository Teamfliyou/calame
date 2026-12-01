//! Bandeau des matières sous la barre du haut : une pastille par matière ; un clic ouvre une petite
//! fenêtre flottante avec ses cahiers, pour passer de l'un à l'autre sans quitter l'éditeur.

use calame_core::{LibraryTree, Node, NodeId, NodeKind};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::i18n::t;
use crate::icons::{self, Icon};
use crate::library_ui::Action;
use crate::theme::{self, Weight};
use crate::toolbar::Command;

/// Hauteur du bandeau.
pub const HEIGHT: f32 = 44.0;

const CHIP_HEIGHT: f32 = 32.0;
const POPUP_WIDTH: f32 = 290.0;

/// Peint le bandeau ; `notebook` est le cahier ouvert (sa matière est mise en avant).
pub fn show(ui: &mut Ui, tree: &LibraryTree, notebook: NodeId, dark: bool) -> Vec<Action> {
    let mut actions = Vec::new();
    let current_subject = tree.get(notebook).and_then(|n| n.parent_id);
    let subjects = tree.children(None);
    egui::ScrollArea::horizontal()
        .id_salt("bandeau-matieres")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add_space(12.0);
                for subject in subjects {
                    if subject.kind != NodeKind::Subject {
                        continue;
                    }
                    let active = Some(subject.id) == current_subject;
                    let chip = subject_chip(ui, subject, active, dark);
                    egui::Popup::menu(&chip).show(|ui| {
                        notebook_list(ui, tree, subject, notebook, active, dark, &mut actions);
                    });
                }
                ui.add_space(12.0);
            });
        });
    actions
}

/// Pastille d'une matière : pictogramme coloré, nom et petit chevron.
fn subject_chip(ui: &mut Ui, subject: &Node, active: bool, dark: bool) -> egui::Response {
    let color = theme::to_color32(subject.color);
    let font = theme::font(
        13.5,
        if active {
            Weight::Semibold
        } else {
            Weight::Medium
        },
    );
    let text_color = if active {
        theme::label(dark)
    } else {
        theme::label_secondary(dark)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(subject.name.clone(), font, text_color);
    let width = 8.0 + 20.0 + 8.0 + galley.size().x.min(170.0) + 6.0 + 12.0 + 10.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, CHIP_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let radius = CHIP_HEIGHT / 2.0;
        let painter = ui.painter();
        if active {
            let tint = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 38);
            painter.rect_filled(rect, radius, tint);
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, color.gamma_multiply(0.7)),
                StrokeKind::Inside,
            );
        } else if response.hovered() {
            painter.rect_filled(rect, radius, theme::hover(dark));
        }
        icons::tile(
            painter,
            Rect::from_center_size(
                pos2(rect.left() + 8.0 + 10.0, rect.center().y),
                vec2(20.0, 20.0),
            ),
            color,
            &subject.icon,
        );
        let text_pos = pos2(rect.left() + 36.0, rect.center().y);
        let clip = Rect::from_min_size(
            text_pos - vec2(0.0, CHIP_HEIGHT / 2.0),
            vec2(170.0, CHIP_HEIGHT),
        );
        painter.with_clip_rect(clip).galley(
            text_pos - vec2(0.0, galley.size().y / 2.0),
            galley.clone(),
            text_color,
        );
        let after = text_pos.x + galley.size().x.min(170.0) + 6.0;
        icons::paint(
            painter,
            Rect::from_center_size(pos2(after + 6.0, rect.center().y), vec2(12.0, 12.0)),
            Icon::ChevronDown,
            theme::label_secondary(dark),
        );
    }
    response
}

/// Contenu de la fenêtre flottante : les cahiers de la matière.
fn notebook_list(
    ui: &mut Ui,
    tree: &LibraryTree,
    subject: &Node,
    open_notebook: NodeId,
    is_current_subject: bool,
    dark: bool,
    actions: &mut Vec<Action>,
) {
    ui.set_min_width(POPUP_WIDTH);
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.label(
        egui::RichText::new(&subject.name)
            .small()
            .color(theme::label_secondary(dark)),
    );
    ui.add_space(2.0);
    let notebooks: Vec<&Node> = tree
        .children(Some(subject.id))
        .into_iter()
        .filter(|n| n.kind == NodeKind::Notebook)
        .collect();
    if notebooks.is_empty() {
        ui.label(egui::RichText::new(t("subject-no-notebook")).color(theme::label_secondary(dark)));
    }
    egui::ScrollArea::vertical()
        .max_height(340.0)
        .show(ui, |ui| {
            for notebook in notebooks {
                if notebook_row(ui, tree, notebook, notebook.id == open_notebook, dark).clicked() {
                    if notebook.id != open_notebook {
                        actions.push(Action::OpenNotebook(notebook.id));
                    }
                    ui.close();
                }
            }
        });
    if is_current_subject {
        ui.separator();
        if ui.button(t("new-notebook-dots")).clicked() {
            actions.push(Action::Command(Command::NewNotebook));
            ui.close();
        }
    }
}

/// Une ligne : petite couverture, nom, nombre de pages, coche si c'est le cahier ouvert.
fn notebook_row(
    ui: &mut Ui,
    tree: &LibraryTree,
    notebook: &Node,
    open: bool,
    dark: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(POPUP_WIDTH, 48.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    if open {
        painter.rect_filled(rect, 12.0, theme::accent_soft(dark));
    } else if response.hovered() {
        painter.rect_filled(rect, 12.0, theme::hover(dark));
    }
    let color = theme::to_color32(notebook.color);
    let cover = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(24.0, 32.0));
    painter.rect_filled(cover, theme::cover_radius(0.5), color);
    painter.line_segment(
        [
            cover.left_top() + vec2(5.0, 2.0),
            cover.left_bottom() + vec2(5.0, -2.0),
        ],
        Stroke::new(1.0, Color32::from_black_alpha(40)),
    );
    let pages = tree.page_count(notebook.id);
    let count = if pages == 1 {
        t("page-one")
    } else {
        t("page-many")
    };
    let name_color = theme::label(dark);
    crate::widgets::truncated(
        painter,
        pos2(rect.left() + 52.0, rect.center().y - 8.0),
        Align2::LEFT_CENTER,
        &notebook.name,
        theme::font(14.0, Weight::Medium),
        name_color,
        POPUP_WIDTH - 52.0 - 36.0,
    );
    painter.text(
        pos2(rect.left() + 52.0, rect.center().y + 10.0),
        Align2::LEFT_CENTER,
        format!("{pages} {count}"),
        theme::font(12.0, Weight::Regular),
        theme::label_secondary(dark),
    );
    if open {
        icons::paint(
            painter,
            Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(16.0, 16.0)),
            Icon::Check,
            theme::accent(dark),
        );
    }
    response
}
