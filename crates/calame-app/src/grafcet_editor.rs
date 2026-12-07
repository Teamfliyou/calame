//! Panneau de saisie d'un symbole de grafcet : numéro, réceptivité ou action, avec un clavier
//! d'opérateurs utilisable au stylet, sans clavier physique.

use calame_core::{Activation, GrafcetKind};
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Id, Key, Pos2, Rect, RichText, Ui, Vec2};

use crate::i18n::t;
use crate::theme;
use crate::widgets;

/// Saisie en cours.
pub struct Fields {
    pub kind: GrafcetKind,
    /// Numéro, réceptivité, libellé de l'action ou numéro visé.
    pub text: String,
    /// Condition d'une action.
    pub condition: String,
    pub activation: Activation,
    /// Vrai avant la première image, pour donner le focus au champ.
    pub fresh: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Done,
    Delete,
}

/// Une touche du clavier d'opérateurs : ce qu'elle affiche et ce qu'elle insère.
const OPERATORS: [(&str, &str); 8] = [
    ("↑ montant", "↑"),
    ("↓ descendant", "↓"),
    ("Non  /a", "/"),
    ("ET  ·", "·"),
    ("OU  +", "+"),
    ("(", "("),
    (")", ")"),
    ("= 1", "=1"),
];
const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const LETTERS: [&str; 6] = ["a", "b", "c", "d", "m", "dcy"];
/// Nombre de variables de la page proposées.
const MAX_VARIABLES: usize = 8;

fn main_field() -> Id {
    Id::unique("calame-grafcet-text")
}

fn condition_field() -> Id {
    Id::unique("calame-grafcet-condition")
}

/// Insère `piece` à la place de la sélection du champ `id`, ou efface (`None`) comme la touche
/// retour arrière.
pub fn type_into(ctx: &egui::Context, id: Id, text: &mut String, piece: Option<&str>) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let length = text.chars().count();
    let (mut start, end) = state.cursor.char_range().map_or((length, length), |r| {
        let (a, b) = (r.primary.index.0, r.secondary.index.0);
        (a.min(b).min(length), a.max(b).min(length))
    });
    if piece.is_none() && start == end {
        start = start.saturating_sub(1);
    }
    let piece = piece.unwrap_or("");
    let out: String = text
        .chars()
        .take(start)
        .chain(piece.chars())
        .chain(text.chars().skip(end))
        .collect();
    *text = out;
    let cursor = CCursor::new(start + piece.chars().count());
    state.cursor.set_char_range(Some(CCursorRange::one(cursor)));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

fn key(ui: &mut Ui, label: &str, width: f32) -> bool {
    ui.add(egui::Button::new(RichText::new(label).size(15.0)).min_size(Vec2::new(width, 34.0)))
        .clicked()
}

fn line_edit(ui: &mut Ui, id: Id, text: &mut String, hint: &str, fresh: bool) -> bool {
    let response = ui.add(
        egui::TextEdit::singleline(text)
            .id(id)
            .hint_text(hint)
            .font(theme::font(17.0, theme::Weight::Regular))
            .desired_width(f32::INFINITY),
    );
    if fresh {
        response.request_focus();
    }
    response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Escape))
}

fn title(kind: GrafcetKind) -> &'static str {
    match kind {
        GrafcetKind::Transition => t("grafcet-edit-condition"),
        GrafcetKind::Action => t("grafcet-edit-action"),
        GrafcetKind::Jump => t("grafcet-edit-jump"),
        _ => t("grafcet-edit-step"),
    }
}

/// Affiche le panneau près du symbole (`anchor`, à l'écran) sans sortir de `canvas`. `variables` :
/// les noms déjà employés sur la page. Renvoie la suite à donner et la zone occupée par le panneau.
pub fn show(
    ctx: &egui::Context,
    fields: &mut Fields,
    anchor: Rect,
    canvas: Rect,
    variables: &[String],
) -> (Outcome, Rect) {
    let dark = ctx.global_style().visuals.dark_mode;
    let formula = matches!(fields.kind, GrafcetKind::Transition | GrafcetKind::Action);
    let width = if formula { 460.0 } else { 340.0 };
    // Sous le symbole s'il reste de la place, sinon au-dessus.
    let height = match fields.kind {
        GrafcetKind::Action => 330.0,
        GrafcetKind::Transition => 250.0,
        _ => 180.0,
    };
    let below =
        anchor.bottom() + 14.0 + height <= canvas.bottom() || anchor.top() - canvas.top() < height;
    let (pivot, pos) = if below {
        (
            egui::Align2::CENTER_TOP,
            Pos2::new(anchor.center().x, anchor.bottom() + 14.0),
        )
    } else {
        (
            egui::Align2::CENTER_BOTTOM,
            Pos2::new(anchor.center().x, anchor.top() - 14.0),
        )
    };
    let fresh = fields.fresh;
    fields.fresh = false;
    let mut outcome = Outcome::Open;
    let area = egui::Area::new(Id::unique("calame-grafcet-editor"))
        .order(egui::Order::Foreground)
        .pivot(pivot)
        .fixed_pos(pos)
        .constrain_to(canvas)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::surface(dark))
                .stroke(egui::Stroke::new(1.0, theme::border(dark)))
                .corner_radius(14)
                .shadow(theme::dock_shadow(dark))
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                    ui.label(RichText::new(title(fields.kind)).strong());
                    // Le clavier écrit dans le champ de l'expression.
                    let target = match fields.kind {
                        GrafcetKind::Action => condition_field(),
                        _ => main_field(),
                    };
                    let hint = match fields.kind {
                        GrafcetKind::Transition => t("grafcet-condition-example"),
                        GrafcetKind::Action => t("grafcet-action-example"),
                        _ => "",
                    };
                    if line_edit(ui, main_field(), &mut fields.text, hint, fresh) {
                        outcome = Outcome::Done;
                    }
                    if fields.kind == GrafcetKind::Action {
                        ui.label(t("grafcet-edit-assign"));
                        if line_edit(
                            ui,
                            condition_field(),
                            &mut fields.condition,
                            t("grafcet-condition-example"),
                            false,
                        ) {
                            outcome = Outcome::Done;
                        }
                        let mut selected = match fields.activation {
                            Activation::Continuous => 0,
                            Activation::OnEntry => 1,
                            Activation::OnExit => 2,
                        };
                        let labels = [
                            t("grafcet-continuous"),
                            t("grafcet-on-entry"),
                            t("grafcet-on-exit"),
                        ];
                        if widgets::segmented(ui, &labels, &mut selected) {
                            fields.activation = match selected {
                                1 => Activation::OnEntry,
                                2 => Activation::OnExit,
                                _ => Activation::Continuous,
                            };
                        }
                    }
                    let field = match fields.kind {
                        GrafcetKind::Action => &mut fields.condition,
                        _ => &mut fields.text,
                    };
                    let mut typed: Option<Option<String>> = None;
                    if formula {
                        ui.horizontal_wrapped(|ui| {
                            for (label, piece) in OPERATORS {
                                if key(ui, label, 34.0) {
                                    typed = Some(Some(piece.to_owned()));
                                }
                            }
                            if key(ui, t("grafcet-timer"), 34.0) {
                                typed = Some(Some("5s/X1".to_owned()));
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            let mut names: Vec<&str> = variables
                                .iter()
                                .map(String::as_str)
                                .take(MAX_VARIABLES)
                                .collect();
                            for letter in LETTERS {
                                if !names.contains(&letter) {
                                    names.push(letter);
                                }
                            }
                            for name in names {
                                if key(ui, name, 34.0) {
                                    typed = Some(Some(name.to_owned()));
                                }
                            }
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        let size = if formula { 34.0 } else { 27.0 };
                        for digit in DIGITS {
                            if key(ui, digit, size) {
                                typed = Some(Some(digit.to_owned()));
                            }
                        }
                        if key(ui, "←", 44.0) {
                            typed = Some(None);
                        }
                    });
                    if let Some(piece) = typed {
                        type_into(ui.ctx(), target, field, piece.as_deref());
                    }
                    ui.horizontal(|ui| {
                        if key(ui, t("delete"), 90.0) {
                            outcome = Outcome::Delete;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if key(ui, t("grafcet-ok"), 90.0) {
                                outcome = Outcome::Done;
                            }
                        });
                    });
                });
        });
    (outcome, area.response.rect)
}
