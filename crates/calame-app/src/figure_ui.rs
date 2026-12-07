//! Fenêtre de création d'un graphique ou d'un schéma d'optique : on y tape les formules, on règle le
//! repère, on ajoute lentilles, miroirs, objets… et l'aperçu se met à jour sous le stylet.
//!
//! Le clavier à l'écran (chiffres, `x`, puissances, fonctions) écrit dans la formule qui a le
//! focus : tout se fait sans clavier physique.

use calame_core::figure::{MAX_CURVES, MAX_ELEMENTS};
use calame_core::{Color, Curve, Element, Figure, Point2};
use egui::{Align2, Id, Key, Pos2, Rect, RichText, Sense, Ui, Vec2};

use crate::canvas::paint_figure;
use crate::grafcet_editor::type_into;
use crate::i18n::t;
use crate::theme;
use crate::tools::PALETTE;
use crate::widgets::{self, ButtonStyle};

/// Couleurs proposées aux courbes, dans l'ordre : la suivante est prise pour chaque nouvelle.
const CURVE_COLORS: [Color; 6] = [
    Color::rgb(0x23, 0x40, 0xC4),
    Color::rgb(0xD2, 0x45, 0x2E),
    Color::rgb(0x2F, 0x7A, 0x5C),
    Color::rgb(0x7A, 0x4F, 0xC4),
    Color::rgb(0xE8, 0x7A, 0x22),
    Color::rgb(0x16, 0x76, 0x76),
];

/// Largeur de l'aperçu et hauteur de la zone de réglages, en pixels.
const PREVIEW_WIDTH: f32 = 400.0;
const PREVIEW_HEIGHT: f32 = 320.0;
const CONTROLS_WIDTH: f32 = 396.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Curves,
    Frame,
    Elements,
}

impl Tab {
    const ALL: [Self; 3] = [Self::Curves, Self::Frame, Self::Elements];

    fn label(self) -> &'static str {
        match self {
            Self::Curves => t("figure-tab-curves"),
            Self::Frame => t("figure-tab-frame"),
            Self::Elements => t("figure-tab-elements"),
        }
    }
}

/// Fenêtre ouverte.
pub struct Dialog {
    pub figure: Figure,
    /// Vrai si l'on modifie une figure déjà posée (« Appliquer ») plutôt que d'en créer une.
    pub existing: bool,
    tab: Tab,
    /// Courbe dont le champ a eu le focus en dernier : celle qui reçoit le clavier à l'écran.
    focus: usize,
    /// Vrai avant la première image : donne le focus à la première formule.
    fresh: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Cancel,
    Apply,
}

impl Dialog {
    /// Nouvelle figure : un repère avec une formule vide, prête à être tapée.
    pub fn new(color: Color) -> Self {
        let mut figure = Figure::graph(color);
        figure.curves.push(Curve::new("", CURVE_COLORS[0]));
        Self {
            figure,
            existing: false,
            tab: Tab::Curves,
            focus: 0,
            fresh: true,
        }
    }

    /// Modification d'une figure de la page.
    pub fn edit(figure: Figure) -> Self {
        Self {
            figure,
            existing: true,
            tab: Tab::Curves,
            focus: 0,
            fresh: false,
        }
    }
}

fn curve_id(index: usize) -> Id {
    Id::unique(("calame-figure-curve", index))
}

/// Arrondi au dixième : des valeurs de départ lisibles.
fn tenth(v: f64) -> f32 {
    ((v * 10.0).round() / 10.0) as f32
}

/// Pastille de couleur : un toucher passe à la couleur suivante de la palette.
fn swatch(ui: &mut Ui, color: &mut Color, label: &str) {
    let dark = ui.visuals().dark_mode;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    let shown = theme::display_ink(theme::to_color32(*color), dark);
    ui.painter().circle_filled(rect.center(), 10.0, shown);
    ui.painter().circle_stroke(
        rect.center(),
        11.5,
        egui::Stroke::new(1.0, theme::border(dark)),
    );
    if response.on_hover_text(label).clicked() {
        let colors = &PALETTE[..PALETTE.len() - 1];
        let next = colors
            .iter()
            .position(|c| c.r == color.r && c.g == color.g && c.b == color.b)
            .map_or(0, |i| (i + 1) % colors.len());
        *color = Color {
            a: color.a,
            ..colors[next]
        };
    }
}

fn number(ui: &mut Ui, value: &mut f32, speed: f64) -> egui::Response {
    ui.add(
        egui::DragValue::new(value)
            .speed(speed)
            .range(-10_000.0..=10_000.0)
            .max_decimals(2),
    )
}

fn labeled_number(ui: &mut Ui, label: &str, value: &mut f32, speed: f64) {
    ui.label(label);
    number(ui, value, speed);
}

fn small_button(ui: &mut Ui, text: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(text).size(14.0)).min_size(Vec2::new(30.0, 32.0)))
        .clicked()
}

/// Touches du clavier à l'écran : ce qu'elles affichent et ce qu'elles insèrent.
const KEYS: [[(&str, &str); 8]; 4] = [
    [
        ("x", "x"),
        ("x²", "²"),
        ("xⁿ", "^"),
        ("(", "("),
        (")", ")"),
        ("π", "π"),
        ("e", "e"),
        ("|x|", "abs("),
    ],
    [
        ("7", "7"),
        ("8", "8"),
        ("9", "9"),
        ("÷", "÷"),
        ("sin", "sin("),
        ("cos", "cos("),
        ("tan", "tan("),
        ("√", "√("),
    ],
    [
        ("4", "4"),
        ("5", "5"),
        ("6", "6"),
        ("×", "×"),
        ("ln", "ln("),
        ("exp", "exp("),
        ("1/x", "1/x"),
        ("log", "log("),
    ],
    [
        ("1", "1"),
        ("2", "2"),
        ("3", "3"),
        ("−", "-"),
        ("0", "0"),
        (",", ","),
        ("+", "+"),
        ("←", ""),
    ],
];

/// Clavier à l'écran. Renvoie ce qu'il faut insérer (`Some("")` : retour arrière).
fn keypad(ui: &mut Ui) -> Option<&'static str> {
    let mut typed = None;
    ui.spacing_mut().item_spacing = Vec2::splat(4.0);
    for row in KEYS {
        ui.horizontal(|ui| {
            for (label, piece) in row {
                let button = egui::Button::new(RichText::new(label).size(15.0))
                    .min_size(Vec2::new(41.0, 34.0));
                if ui.add(button).clicked() {
                    typed = Some(piece);
                }
            }
        });
    }
    typed
}

fn curves_tab(ui: &mut Ui, d: &mut Dialog) {
    let errors = d.figure.curve_errors();
    let mut remove = None;
    for (i, curve) in d.figure.curves.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            swatch(ui, &mut curve.color, t("figure-color"));
            ui.label(RichText::new("y =").strong());
            let response = ui.add(
                egui::TextEdit::singleline(&mut curve.expr)
                    .id(curve_id(i))
                    .hint_text(t("figure-curve-hint"))
                    .font(theme::font(17.0, theme::Weight::Regular))
                    .desired_width(190.0),
            );
            if response.has_focus() || response.gained_focus() {
                d.focus = i;
            }
            if d.fresh && i == 0 {
                response.request_focus();
            }
            let dash = if curve.dashed { "- -" } else { "—" };
            if small_button(ui, dash) {
                curve.dashed = !curve.dashed;
            }
            if small_button(ui, "✕") {
                remove = Some(i);
            }
        });
        if let Some(Some(message)) = errors.get(i) {
            ui.label(
                RichText::new(message)
                    .size(12.5)
                    .color(theme::danger(ui.visuals().dark_mode)),
            );
        }
    }
    d.fresh = false;
    if let Some(i) = remove {
        d.figure.curves.remove(i);
        d.focus = d.focus.min(d.figure.curves.len().saturating_sub(1));
    }
    ui.horizontal(|ui| {
        let can_add = d.figure.curves.len() < MAX_CURVES;
        let add = widgets::Button::new(t("figure-add-curve"), ButtonStyle::Secondary)
            .icon(crate::icons::Icon::Plus)
            .height(36.0)
            .enabled(can_add)
            .show(ui);
        if add.clicked() {
            let color = CURVE_COLORS[d.figure.curves.len() % CURVE_COLORS.len()];
            d.figure.curves.push(Curve::new("", color));
            d.focus = d.figure.curves.len() - 1;
            d.fresh = false;
            ui.ctx().memory_mut(|m| m.request_focus(curve_id(d.focus)));
        }
    });
    ui.add_space(4.0);
    if let Some(piece) = keypad(ui) {
        if let Some(curve) = d.figure.curves.get_mut(d.focus) {
            let id = curve_id(d.focus);
            type_into(
                ui.ctx(),
                id,
                &mut curve.expr,
                (!piece.is_empty()).then_some(piece),
            );
        }
    }
}

fn frame_tab(ui: &mut Ui, d: &mut Dialog) {
    let f = &mut d.figure;
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut f.axes, t("figure-axes"));
        ui.checkbox(&mut f.grid, t("figure-grid"));
        ui.checkbox(&mut f.frame, t("figure-frame"));
        ui.checkbox(&mut f.equal, t("figure-equal"))
            .on_hover_text(t("figure-equal-hint"));
    });
    ui.add_space(6.0);
    ui.label(RichText::new(t("figure-window")).strong());
    egui::Grid::new("figure-window-grid")
        .num_columns(4)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            labeled_number(ui, "x min", &mut f.x_min, 0.1);
            labeled_number(ui, "x max", &mut f.x_max, 0.1);
            ui.end_row();
            ui.add_enabled_ui(!f.equal, |ui| {
                labeled_number(ui, "y min", &mut f.y_min, 0.1);
            });
            ui.add_enabled_ui(!f.equal, |ui| {
                labeled_number(ui, "y max", &mut f.y_max, 0.1);
            });
            ui.end_row();
        });
    ui.horizontal_wrapped(|ui| {
        if small_button(ui, t("figure-zoom-in")) {
            zoom(f, 0.8);
        }
        if small_button(ui, t("figure-zoom-out")) {
            zoom(f, 1.25);
        }
        if small_button(ui, t("figure-recenter")) {
            f.x_min = -5.0;
            f.x_max = 5.0;
            f.y_min = -3.5;
            f.y_max = 3.5;
        }
    });
    ui.add_space(6.0);
    ui.label(RichText::new(t("figure-labels")).strong());
    ui.horizontal(|ui| {
        ui.label("x");
        ui.add(egui::TextEdit::singleline(&mut f.x_label).desired_width(80.0));
        ui.label("y");
        ui.add(egui::TextEdit::singleline(&mut f.y_label).desired_width(80.0));
        swatch(ui, &mut f.color, t("figure-ink"));
    });
    ui.add_space(6.0);
    ui.label(RichText::new(t("figure-size")).strong());
    ui.horizontal(|ui| {
        ui.label(t("figure-width"));
        ui.add(egui::Slider::new(&mut f.width, 160.0..=720.0).show_value(false));
    });
    ui.horizontal(|ui| {
        ui.label(t("figure-height"));
        ui.add(egui::Slider::new(&mut f.height, 120.0..=640.0).show_value(false));
    });
}

/// Zoom de la fenêtre autour de son centre (`factor` < 1 : rapproche).
fn zoom(f: &mut Figure, factor: f32) {
    let (cx, cy) = ((f.x_min + f.x_max) / 2.0, (f.y_min + f.y_max) / 2.0);
    let (hx, hy) = (
        (f.x_max - f.x_min) / 2.0 * factor,
        (f.y_max - f.y_min) / 2.0 * factor,
    );
    (f.x_min, f.x_max) = (cx - hx, cx + hx);
    (f.y_min, f.y_max) = (cy - hy, cy + hy);
}

/// Le type d'élément à ajouter.
#[derive(Clone, Copy)]
enum NewElement {
    ConvergingLens,
    DivergingLens,
    ConcaveMirror,
    ConvexMirror,
    PlaneMirror,
    Object,
    Screen,
    Point,
    Label,
    Vector,
}

const NEW_ELEMENTS: [(NewElement, &str); 10] = [
    (NewElement::ConvergingLens, "figure-converging"),
    (NewElement::DivergingLens, "figure-diverging"),
    (NewElement::ConcaveMirror, "figure-concave"),
    (NewElement::ConvexMirror, "figure-convex"),
    (NewElement::PlaneMirror, "figure-plane"),
    (NewElement::Object, "figure-object"),
    (NewElement::Screen, "figure-screen"),
    (NewElement::Point, "figure-point"),
    (NewElement::Label, "figure-label"),
    (NewElement::Vector, "figure-vector"),
];

/// Ajoute un élément à une place raisonnable de la fenêtre.
fn add_element(f: &mut Figure, kind: NewElement) {
    if f.elements.len() >= MAX_ELEMENTS {
        return;
    }
    let w = f.window();
    let (cx, span_x, span_y) = (
        (w.x_min + w.x_max) / 2.0,
        w.x_max - w.x_min,
        w.y_max - w.y_min,
    );
    let color = f.color;
    let focal = tenth(span_x * 0.2).max(0.1);
    let size = tenth(span_y * 0.4).max(0.1);
    let element = match kind {
        NewElement::ConvergingLens => Element::Lens {
            x: tenth(cx),
            focal,
            size,
            color,
        },
        NewElement::DivergingLens => Element::Lens {
            x: tenth(cx),
            focal: -focal,
            size,
            color,
        },
        NewElement::ConcaveMirror => Element::Mirror {
            x: tenth(w.x_max - span_x * 0.15),
            focal,
            size,
            color,
        },
        NewElement::ConvexMirror => Element::Mirror {
            x: tenth(w.x_max - span_x * 0.15),
            focal: -focal,
            size,
            color,
        },
        NewElement::PlaneMirror => Element::Mirror {
            x: tenth(w.x_max - span_x * 0.15),
            focal: 0.0,
            size,
            color,
        },
        NewElement::Object => Element::Object {
            x: tenth(cx - span_x * 0.3),
            height: tenth(span_y * 0.25).max(0.1),
            label: "B".into(),
            color,
        },
        NewElement::Screen => Element::Screen {
            x: tenth(cx + span_x * 0.35),
            size,
            color,
        },
        NewElement::Point => Element::Point {
            x: tenth(cx),
            y: 0.0,
            label: "A".into(),
            color,
        },
        NewElement::Label => Element::Label {
            x: tenth(cx),
            y: tenth(span_y * 0.3),
            text: "texte".into(),
            color,
        },
        NewElement::Vector => Element::Vector {
            x0: 0.0,
            y0: 0.0,
            x1: tenth(span_x * 0.15),
            y1: tenth(span_y * 0.2),
            label: "v".into(),
            color,
        },
    };
    f.elements.push(element);
}

fn element_title(element: &Element) -> &'static str {
    match element {
        Element::Lens { focal, .. } if *focal >= 0.0 => t("figure-converging"),
        Element::Lens { .. } => t("figure-diverging"),
        Element::Mirror { focal, .. } if *focal > 0.0 => t("figure-concave"),
        Element::Mirror { focal, .. } if *focal < 0.0 => t("figure-convex"),
        Element::Mirror { .. } => t("figure-plane"),
        Element::Object { .. } => t("figure-object"),
        Element::Screen { .. } => t("figure-screen"),
        Element::Point { .. } => t("figure-point"),
        Element::Label { .. } => t("figure-label"),
        Element::Vector { .. } => t("figure-vector"),
    }
}

/// Champs d'un élément. Renvoie `true` s'il faut le supprimer.
fn element_row(ui: &mut Ui, element: &mut Element) -> bool {
    let mut delete = false;
    let title = element_title(element);
    let mut color = element.color();
    ui.horizontal(|ui| {
        swatch(ui, &mut color, t("figure-color"));
        ui.label(RichText::new(title).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if small_button(ui, "✕") {
                delete = true;
            }
        });
    });
    ui.horizontal_wrapped(|ui| match element {
        Element::Lens { x, focal, size, .. } => {
            labeled_number(ui, "x", x, 0.1);
            labeled_number(ui, "f'", focal, 0.05);
            if small_button(ui, "⇄") {
                *focal = -*focal;
            }
            labeled_number(ui, t("figure-half-height"), size, 0.05);
        }
        Element::Mirror { x, focal, size, .. } => {
            labeled_number(ui, "x", x, 0.1);
            labeled_number(ui, "f", focal, 0.05);
            if small_button(ui, "⇄") {
                *focal = -*focal;
            }
            labeled_number(ui, t("figure-half-height"), size, 0.05);
        }
        Element::Object {
            x, height, label, ..
        } => {
            labeled_number(ui, "x", x, 0.1);
            labeled_number(ui, "h", height, 0.05);
            ui.add(egui::TextEdit::singleline(label).desired_width(54.0));
        }
        Element::Screen { x, size, .. } => {
            labeled_number(ui, "x", x, 0.1);
            labeled_number(ui, t("figure-half-height"), size, 0.05);
        }
        Element::Point { x, y, label, .. } => {
            labeled_number(ui, "x", x, 0.1);
            labeled_number(ui, "y", y, 0.1);
            ui.add(egui::TextEdit::singleline(label).desired_width(70.0));
        }
        Element::Label { x, y, text, .. } => {
            labeled_number(ui, "x", x, 0.1);
            labeled_number(ui, "y", y, 0.1);
            ui.add(egui::TextEdit::singleline(text).desired_width(120.0));
        }
        Element::Vector {
            x0,
            y0,
            x1,
            y1,
            label,
            ..
        } => {
            labeled_number(ui, "x₀", x0, 0.1);
            labeled_number(ui, "y₀", y0, 0.1);
            labeled_number(ui, "x₁", x1, 0.1);
            labeled_number(ui, "y₁", y1, 0.1);
            ui.add(egui::TextEdit::singleline(label).desired_width(54.0));
        }
    });
    element.set_color(color);
    delete
}

fn elements_tab(ui: &mut Ui, d: &mut Dialog) {
    ui.label(RichText::new(t("figure-add-element")).strong());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        for (kind, key) in NEW_ELEMENTS {
            if small_button(ui, t(key)) {
                add_element(&mut d.figure, kind);
            }
        }
    });
    let has_optics = d
        .figure
        .elements
        .iter()
        .any(|e| matches!(e, Element::Lens { .. } | Element::Mirror { .. }))
        && d.figure
            .elements
            .iter()
            .any(|e| matches!(e, Element::Object { .. }));
    if has_optics {
        ui.checkbox(&mut d.figure.rays, t("figure-rays"))
            .on_hover_text(t("figure-rays-hint"));
    } else {
        ui.label(
            RichText::new(t("figure-optics-hint"))
                .size(12.5)
                .color(theme::label_secondary(ui.visuals().dark_mode)),
        );
    }
    ui.add_space(4.0);
    let mut delete = None;
    for (i, element) in d.figure.elements.iter_mut().enumerate() {
        if element_row(ui, element) {
            delete = Some(i);
        }
        ui.separator();
    }
    if let Some(i) = delete {
        d.figure.elements.remove(i);
    }
}

/// Aperçu de la figure, ajustée à la zone sur le papier.
fn preview(ui: &mut Ui, figure: &Figure, dark: bool) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(PREVIEW_WIDTH, PREVIEW_HEIGHT), Sense::hover());
    ui.painter().rect_filled(rect, 10.0, theme::paper(dark));
    ui.painter().rect_stroke(
        rect,
        10.0,
        egui::Stroke::new(1.0, theme::border(dark)),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(14.0);
    let k = (inner.width() / figure.width.max(1.0)).min(inner.height() / figure.height.max(1.0));
    let size = Vec2::new(figure.width * k, figure.height * k);
    let origin = Rect::from_center_size(inner.center(), size).min;
    let to_screen =
        |p: Point2| -> Pos2 { origin + Vec2::new(p.x - figure.pos.x, p.y - figure.pos.y) * k };
    paint_figure(
        &ui.painter().with_clip_rect(rect),
        figure,
        &to_screen,
        k,
        1.0,
        dark,
    );
}

/// Affiche la fenêtre. `canvas` : zone de la page, pour la centrer.
pub fn show(ctx: &egui::Context, d: &mut Dialog, canvas: Rect, dark: bool) -> Outcome {
    let mut outcome = Outcome::Open;
    let title = if d.existing {
        t("figure-edit-title")
    } else {
        t("figure-title")
    };
    egui::Window::new(title)
        .id(Id::unique("calame-figure-dialog"))
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::CENTER_CENTER)
        .default_pos(canvas.center())
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(PREVIEW_WIDTH);
                    preview(ui, &d.figure, dark);
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("figure-model")).size(13.0));
                        if small_button(ui, t("figure-model-graph")) {
                            let mut graph = Figure::graph(d.figure.color);
                            graph.id = d.figure.id;
                            graph.pos = d.figure.pos;
                            graph.curves.push(Curve::new("", CURVE_COLORS[0]));
                            d.figure = graph;
                            d.focus = 0;
                            d.tab = Tab::Curves;
                        }
                        if small_button(ui, t("figure-model-optics")) {
                            let mut bench = Figure::optics(d.figure.color);
                            bench.id = d.figure.id;
                            bench.pos = d.figure.pos;
                            d.figure = bench;
                            d.tab = Tab::Elements;
                        }
                    });
                });
                ui.vertical(|ui| {
                    ui.set_width(CONTROLS_WIDTH);
                    let labels: Vec<&str> = Tab::ALL.iter().map(|t| t.label()).collect();
                    let mut selected = Tab::ALL.iter().position(|t| *t == d.tab).unwrap_or(0);
                    if widgets::segmented(ui, &labels, &mut selected) {
                        d.tab = Tab::ALL[selected];
                    }
                    ui.add_space(2.0);
                    egui::ScrollArea::vertical()
                        .id_salt("figure-controls")
                        .max_height(PREVIEW_HEIGHT + 50.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| match d.tab {
                            Tab::Curves => curves_tab(ui, d),
                            Tab::Frame => frame_tab(ui, d),
                            Tab::Elements => elements_tab(ui, d),
                        });
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if widgets::Button::new(t("cancel"), ButtonStyle::Ghost)
                    .show(ui)
                    .clicked()
                {
                    outcome = Outcome::Cancel;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if d.existing {
                        t("figure-apply")
                    } else {
                        t("figure-insert")
                    };
                    if widgets::Button::new(label, ButtonStyle::Primary)
                        .show(ui)
                        .clicked()
                    {
                        outcome = Outcome::Apply;
                    }
                });
            });
        });
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        outcome = Outcome::Cancel;
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_translated() {
        for key in [
            "figure-title",
            "figure-edit-title",
            "figure-tab-curves",
            "figure-tab-frame",
            "figure-tab-elements",
            "figure-color",
            "figure-curve-hint",
            "figure-add-curve",
            "figure-axes",
            "figure-grid",
            "figure-frame",
            "figure-equal",
            "figure-equal-hint",
            "figure-window",
            "figure-zoom-in",
            "figure-zoom-out",
            "figure-recenter",
            "figure-labels",
            "figure-ink",
            "figure-size",
            "figure-width",
            "figure-height",
            "figure-add-element",
            "figure-rays",
            "figure-rays-hint",
            "figure-optics-hint",
            "figure-half-height",
            "figure-model",
            "figure-model-graph",
            "figure-model-optics",
            "figure-apply",
            "figure-insert",
            "cancel",
        ] {
            assert_ne!(t(key), "?", "clé manquante : {key}");
        }
        for (_, key) in NEW_ELEMENTS {
            assert_ne!(t(key), "?", "clé manquante : {key}");
        }
    }

    #[test]
    fn added_elements_land_inside_the_window_and_are_capped() {
        let mut f = Figure::graph(Color::BLACK);
        for (kind, _) in NEW_ELEMENTS {
            add_element(&mut f, kind);
        }
        assert_eq!(f.elements.len(), NEW_ELEMENTS.len());
        let w = f.window();
        for element in &f.elements {
            let x = match element {
                Element::Lens { x, .. }
                | Element::Mirror { x, .. }
                | Element::Object { x, .. }
                | Element::Screen { x, .. }
                | Element::Point { x, .. }
                | Element::Label { x, .. } => f64::from(*x),
                Element::Vector { x1, .. } => f64::from(*x1),
            };
            assert!(x >= w.x_min && x <= w.x_max, "{element:?}");
        }
        for _ in 0..100 {
            add_element(&mut f, NewElement::Point);
        }
        assert_eq!(f.elements.len(), MAX_ELEMENTS);
    }

    #[test]
    fn zoom_keeps_the_center() {
        let mut f = Figure::graph(Color::BLACK);
        zoom(&mut f, 0.5);
        assert_eq!((f.x_min, f.x_max), (-2.5, 2.5));
        zoom(&mut f, 2.0);
        assert_eq!((f.x_min, f.x_max), (-5.0, 5.0));
    }

    #[test]
    fn a_new_dialog_starts_with_one_empty_formula() {
        let d = Dialog::new(Color::BLACK);
        assert_eq!(d.figure.curves.len(), 1);
        assert!(d.figure.curves[0].expr.is_empty());
        assert!(!d.existing);
        assert!(Dialog::edit(d.figure).existing);
    }

    #[test]
    fn what_the_keypad_types_is_understood_by_the_parser() {
        use calame_core::expr::Expr;
        // Chaque touche de fonction ouvre une parenthèse : on la referme pour tester le tout.
        for row in KEYS {
            for (_, piece) in row {
                let text = match piece {
                    "" | "," | "^" | ")" | "-" | "+" | "×" | "÷" | "²" => continue,
                    p if p.ends_with('(') => format!("{p}x)"),
                    p => p.to_owned(),
                };
                assert!(Expr::parse(&text).is_ok(), "{text}");
            }
        }
        for sample in ["x²", "2×x÷3", "x^2", "3,5x-1", "(x)"] {
            assert!(Expr::parse(sample).is_ok(), "{sample}");
        }
    }
}
