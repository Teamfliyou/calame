//! Figures : graphiques de fonctions dans un repère, et schémas d'optique (lentilles, miroirs).
//!
//! Une figure est un seul élément de page : un cadre, un repère (axes, graduations, quadrillage), des
//! courbes `y = f(x)` écrites sous forme de texte, et des éléments posés dans ce repère (lentilles,
//! miroirs, objets, écrans, points, textes, vecteurs). Sa géométrie est décrite par des primitives
//! ([`FigPrim`]) que l'écran et l'export SVG dessinent à l'identique.
//!
//! Les courbes se rééchantillonnent à chaque affichage : seul le texte de la formule est enregistré.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::expr::Expr;
use crate::geometry::{dist_to_segment, Color, Point2, Rect2, Similarity};

pub mod optics;

use optics::{Construction, Optic};

pub const DEFAULT_WIDTH: f32 = 420.0;
pub const DEFAULT_HEIGHT: f32 = 300.0;
pub const DEFAULT_FONT: f32 = 12.0;
/// Nombre maximal de courbes et d'éléments : borne le travail de chaque affichage.
pub const MAX_CURVES: usize = 12;
pub const MAX_ELEMENTS: usize = 40;

/// Taille d'une tête de flèche, d'une graduation… en unités de page (avant `scale`).
const HEAD_LENGTH: f32 = 8.0;
const HEAD_HALF_WIDTH: f32 = 3.5;
const TICK: f32 = 3.0;
const GRID_ALPHA: u8 = 48;

/// Une courbe `y = f(x)`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    /// Formule telle qu'elle a été tapée (voir [`Expr`]).
    pub expr: String,
    pub color: Color,
    pub width: f32,
    pub dashed: bool,
    /// Nom écrit au bout de la courbe, facultatif.
    pub label: String,
}

impl Curve {
    pub fn new(expr: &str, color: Color) -> Self {
        Self {
            expr: expr.to_owned(),
            color,
            width: 2.0,
            dashed: false,
            label: String::new(),
        }
    }
}

/// Un élément posé dans le repère. Le numéro de chaque variante est enregistré : on n'ajoute qu'à la fin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Element {
    /// Lentille mince : `focal` positive = convergente, négative = divergente ; `size` : demi-hauteur.
    Lens {
        x: f32,
        focal: f32,
        size: f32,
        color: Color,
    },
    /// Miroir : `focal` positive = concave, négative = convexe, nulle = plan.
    Mirror {
        x: f32,
        focal: f32,
        size: f32,
        color: Color,
    },
    /// Flèche de l'axe à la hauteur `height` (négative : vers le bas). Son image est construite.
    Object {
        x: f32,
        height: f32,
        label: String,
        color: Color,
    },
    Screen {
        x: f32,
        size: f32,
        color: Color,
    },
    Point {
        x: f32,
        y: f32,
        label: String,
        color: Color,
    },
    Label {
        x: f32,
        y: f32,
        text: String,
        color: Color,
    },
    Vector {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        label: String,
        color: Color,
    },
}

impl Element {
    pub fn color(&self) -> Color {
        match self {
            Self::Lens { color, .. }
            | Self::Mirror { color, .. }
            | Self::Object { color, .. }
            | Self::Screen { color, .. }
            | Self::Point { color, .. }
            | Self::Label { color, .. }
            | Self::Vector { color, .. } => *color,
        }
    }

    pub fn set_color(&mut self, c: Color) {
        match self {
            Self::Lens { color, .. }
            | Self::Mirror { color, .. }
            | Self::Object { color, .. }
            | Self::Screen { color, .. }
            | Self::Point { color, .. }
            | Self::Label { color, .. }
            | Self::Vector { color, .. } => *color = c,
        }
    }

    /// Lentille ou miroir ?
    fn optic(&self) -> Option<Optic> {
        match *self {
            Self::Lens { x, focal, .. } => Some(Optic {
                x: f64::from(x),
                f: f64::from(focal),
                mirror: false,
            }),
            Self::Mirror { x, focal, .. } => Some(Optic {
                x: f64::from(x),
                f: f64::from(focal),
                mirror: true,
            }),
            _ => None,
        }
    }
}

/// Une figure posée sur la page. `pos` est son coin haut-gauche.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    pub id: Uuid,
    pub pos: Point2,
    pub width: f32,
    pub height: f32,
    /// Encre du repère, du cadre et des textes.
    pub color: Color,
    /// Fenêtre du repère : ce que montre le cadre.
    pub x_min: f32,
    pub x_max: f32,
    pub y_min: f32,
    pub y_max: f32,
    pub axes: bool,
    pub grid: bool,
    pub frame: bool,
    /// Repère orthonormé : l'échelle verticale se déduit de l'horizontale.
    pub equal: bool,
    /// Trace les rayons de construction des images.
    pub rays: bool,
    pub x_label: String,
    pub y_label: String,
    /// Corps du texte, avant `scale`.
    pub font_size: f32,
    /// Agrandissement de tout ce qui n'est pas en coordonnées du repère (traits, textes, flèches).
    pub scale: f32,
    pub curves: Vec<Curve>,
    pub elements: Vec<Element>,
}

/// Alignement horizontal d'un texte autour de son point d'ancrage ; il est toujours centré en hauteur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Élément de dessin d'une figure.
#[derive(Clone, Debug, PartialEq)]
pub enum FigPrim {
    Polyline {
        points: Vec<Point2>,
        width: f32,
        color: Color,
    },
    Dot {
        at: Point2,
        radius: f32,
        color: Color,
    },
    Text {
        at: Point2,
        align: Align,
        text: String,
        /// Corps du texte, déjà mis à l'échelle.
        size: f32,
        color: Color,
    },
}

/// Fenêtre effective du repère, en `f64`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
}

/// Passage du repère à la page.
#[derive(Clone, Copy)]
struct Map {
    rect: Rect2,
    win: Window,
}

impl Map {
    fn x(&self, x: f64) -> f32 {
        let t = (x - self.win.x_min) / (self.win.x_max - self.win.x_min);
        self.rect.min.x + t.clamp(-1.0e6, 1.0e6) as f32 * self.rect.width()
    }

    fn y(&self, y: f64) -> f32 {
        let t = (self.win.y_max - y) / (self.win.y_max - self.win.y_min);
        self.rect.min.y + t.clamp(-1.0e6, 1.0e6) as f32 * self.rect.height()
    }

    fn at(&self, x: f64, y: f64) -> Point2 {
        Point2::new(self.x(x), self.y(y))
    }
}

impl Default for Figure {
    fn default() -> Self {
        Self::graph(Color::BLACK)
    }
}

impl Figure {
    /// Un repère vide, de -5 à 5, avec axes et quadrillage.
    pub fn graph(color: Color) -> Self {
        Self {
            id: Uuid::new_v4(),
            pos: Point2::default(),
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            color,
            x_min: -5.0,
            x_max: 5.0,
            y_min: -3.5,
            y_max: 3.5,
            axes: true,
            grid: true,
            frame: false,
            equal: false,
            rays: false,
            x_label: "x".into(),
            y_label: "y".into(),
            font_size: DEFAULT_FONT,
            scale: 1.0,
            curves: Vec::new(),
            elements: Vec::new(),
        }
    }

    /// Un banc d'optique : axe optique, une lentille convergente et un objet, rayons tracés.
    pub fn optics(color: Color) -> Self {
        Self {
            x_min: -10.0,
            x_max: 10.0,
            y_min: -3.0,
            y_max: 3.0,
            axes: false,
            grid: false,
            equal: true,
            rays: true,
            x_label: String::new(),
            y_label: String::new(),
            height: 252.0,
            elements: vec![
                Element::Lens {
                    x: 0.0,
                    focal: 4.0,
                    size: 2.6,
                    color,
                },
                Element::Object {
                    x: -7.0,
                    height: 1.6,
                    label: "B".into(),
                    color,
                },
            ],
            ..Self::graph(color)
        }
    }

    /// Fenêtre réellement utilisée : bornes ordonnées et non nulles ; en repère orthonormé, la
    /// hauteur se déduit de la largeur et des dimensions du cadre.
    pub fn window(&self) -> Window {
        let fix = |lo: f32, hi: f32| {
            let (mut lo, mut hi) = (f64::from(lo), f64::from(hi));
            if !lo.is_finite() || !hi.is_finite() {
                (lo, hi) = (-1.0, 1.0);
            }
            if lo > hi {
                std::mem::swap(&mut lo, &mut hi);
            }
            if hi - lo < 1e-6 {
                let mid = (hi + lo) / 2.0;
                (lo, hi) = (mid - 0.5, mid + 0.5);
            }
            (lo, hi)
        };
        let (x_min, x_max) = fix(self.x_min, self.x_max);
        let (mut y_min, mut y_max) = fix(self.y_min, self.y_max);
        if self.equal && self.width > 1.0 {
            let center = (y_min + y_max) / 2.0;
            let half = (x_max - x_min) * f64::from(self.height / self.width) / 2.0;
            (y_min, y_max) = (center - half, center + half);
        }
        Window {
            x_min,
            x_max,
            y_min,
            y_max,
        }
    }

    /// Cadre de la figure sur la page.
    pub fn frame_rect(&self) -> Rect2 {
        Rect2 {
            min: self.pos,
            max: Point2::new(self.pos.x + self.width, self.pos.y + self.height),
        }
    }

    fn map(&self) -> Map {
        Map {
            rect: self.frame_rect(),
            win: self.window(),
        }
    }

    /// Du point `p` de la page au point du repère.
    pub fn to_plot(&self, p: Point2) -> (f64, f64) {
        let map = self.map();
        let tx = f64::from(p.x - map.rect.min.x) / f64::from(self.width.max(1e-3));
        let ty = f64::from(p.y - map.rect.min.y) / f64::from(self.height.max(1e-3));
        (
            map.win.x_min + tx * (map.win.x_max - map.win.x_min),
            map.win.y_max - ty * (map.win.y_max - map.win.y_min),
        )
    }

    pub fn bounds(&self) -> Option<Rect2> {
        Some(self.frame_rect().expand(2.0))
    }

    /// Le point est-il dans le cadre (pour sélectionner d'un clic) ?
    pub fn contains(&self, p: Point2) -> bool {
        self.frame_rect().expand(4.0).contains(p)
    }

    /// `true` si `p` est à moins de `radius` d'un trait de la figure. Le vide du cadre ne compte pas :
    /// la gomme qui passe sur une annotation écrite par-dessus n'efface pas la figure.
    pub fn hit(&self, p: Point2, radius: f32) -> bool {
        if !self.frame_rect().expand(radius + 6.0).contains(p) {
            return false;
        }
        self.prims().iter().any(|prim| match prim {
            FigPrim::Polyline { points, width, .. } => points
                .windows(2)
                .any(|w| dist_to_segment(p, w[0], w[1]) <= width / 2.0 + radius + 1.0),
            FigPrim::Dot { at, radius: r, .. } => at.distance(p) <= r + radius,
            FigPrim::Text { .. } => false,
        })
    }

    pub fn transformed(&self, t: &Similarity) -> Self {
        let mut out = self.clone();
        // Une figure reste droite : seules sa position et sa taille suivent.
        out.pos = t.apply(self.pos);
        out.width *= t.scale;
        out.height *= t.scale;
        out.scale *= t.scale;
        out
    }

    /// Change la couleur de tout : repère, courbes et éléments.
    pub fn recolor(&mut self, color: Color) {
        let keep = |old: Color| Color { a: old.a, ..color };
        self.color = keep(self.color);
        for curve in &mut self.curves {
            curve.color = keep(curve.color);
        }
        for element in &mut self.elements {
            element.set_color(keep(element.color()));
        }
    }

    /// Message d'erreur de chaque courbe (`None` : formule lisible ou courbe vide).
    pub fn curve_errors(&self) -> Vec<Option<String>> {
        self.curves
            .iter()
            .map(|c| {
                if c.expr.trim().is_empty() {
                    None
                } else {
                    Expr::parse(&c.expr).err().map(|e| e.0)
                }
            })
            .collect()
    }

    fn size(&self) -> f32 {
        self.font_size.max(4.0) * self.scale
    }

    /// Tout ce que la figure dessine, dans l'ordre : quadrillage, repère, courbes, éléments, cadre.
    pub fn prims(&self) -> Vec<FigPrim> {
        let mut out = Painter::new(self);
        if self.grid {
            self.grid_prims(&mut out);
        }
        if self.axes {
            self.axes_prims(&mut out);
        } else if self.elements.iter().any(|e| e.optic().is_some()) {
            self.optical_axis(&mut out);
        }
        for curve in self.curves.iter().take(MAX_CURVES) {
            self.curve_prims(curve, &mut out);
        }
        for element in self.elements.iter().take(MAX_ELEMENTS) {
            self.element_prims(element, &mut out);
        }
        self.optics_prims(&mut out);
        if self.frame {
            let r = self.frame_rect();
            let corners = [
                r.min,
                Point2::new(r.max.x, r.min.y),
                r.max,
                Point2::new(r.min.x, r.max.y),
                r.min,
            ];
            out.prims.push(FigPrim::Polyline {
                points: corners.to_vec(),
                width: 1.2 * self.scale,
                color: self.color,
            });
        }
        out.prims
    }

    // ---- Repère ---------------------------------------------------------------------------

    fn grid_prims(&self, out: &mut Painter) {
        let map = self.map();
        let faint = Color {
            a: GRID_ALPHA,
            ..self.color
        };
        let width = 0.8 * self.scale;
        let (xs, ys) = self.ticks();
        for v in xs {
            if self.axes && v.abs() < 1e-9 {
                continue;
            }
            let x = map.x(v);
            out.line(
                Point2::new(x, map.rect.min.y),
                Point2::new(x, map.rect.max.y),
                width,
                faint,
            );
        }
        for v in ys {
            if self.axes && v.abs() < 1e-9 {
                continue;
            }
            let y = map.y(v);
            out.line(
                Point2::new(map.rect.min.x, y),
                Point2::new(map.rect.max.x, y),
                width,
                faint,
            );
        }
    }

    /// Valeurs des graduations sur chaque axe.
    fn ticks(&self) -> (Vec<f64>, Vec<f64>) {
        let win = self.window();
        let along = |lo: f64, hi: f64, pixels: f32, per_tick: f32| {
            let target = f64::from((pixels / per_tick).clamp(2.0, 20.0));
            let step = nice_step(hi - lo, target);
            let mut values = Vec::new();
            let mut v = (lo / step).ceil() * step;
            while v <= hi + step * 1e-9 && values.len() < 200 {
                values.push(if v.abs() < step * 1e-9 { 0.0 } else { v });
                v += step;
            }
            values
        };
        (
            along(win.x_min, win.x_max, self.width, 64.0 * self.scale),
            along(win.y_min, win.y_max, self.height, 46.0 * self.scale),
        )
    }

    fn axes_prims(&self, out: &mut Painter) {
        let map = self.map();
        let win = map.win;
        let color = self.color;
        let width = 1.5 * self.scale;
        let size = self.size();
        let ay = map.y(0.0f64.clamp(win.y_min, win.y_max));
        let ax = map.x(0.0f64.clamp(win.x_min, win.x_max));
        let (left, right, top, bottom) = (
            map.rect.min.x,
            map.rect.max.x,
            map.rect.min.y,
            map.rect.max.y,
        );
        out.line(Point2::new(left, ay), Point2::new(right, ay), width, color);
        out.line(Point2::new(ax, bottom), Point2::new(ax, top), width, color);
        out.head(Point2::new(right, ay), (1.0, 0.0), width, color);
        out.head(Point2::new(ax, top), (0.0, -1.0), width, color);

        let origin_visible =
            (win.x_min..=win.x_max).contains(&0.0) && (win.y_min..=win.y_max).contains(&0.0);
        let tick = TICK * self.scale;
        let (xs, ys) = self.ticks();
        let x_step = xs.get(1).map_or(1.0, |b| b - xs[0]);
        let y_step = ys.get(1).map_or(1.0, |b| b - ys[0]);
        // Étiquettes sous l'axe horizontal, sauf s'il touche le bas du cadre.
        let below = ay + tick + size * 0.75 <= bottom + size * 0.6;
        for v in xs {
            let x = map.x(v);
            out.line(
                Point2::new(x, ay - tick),
                Point2::new(x, ay + tick),
                width * 0.8,
                color,
            );
            if origin_visible && v == 0.0 {
                continue;
            }
            let y = if below {
                ay + tick + size * 0.7
            } else {
                ay - tick - size * 0.7
            };
            out.text(
                Point2::new(x, y),
                Align::Center,
                &number(v, x_step),
                size * 0.9,
                color,
            );
        }
        // Étiquettes à gauche de l'axe vertical, sauf s'il touche le bord gauche.
        let left_side = ax - tick - 3.0 * self.scale - size * 1.2 >= left - size * 0.5;
        for v in ys {
            let y = map.y(v);
            out.line(
                Point2::new(ax - tick, y),
                Point2::new(ax + tick, y),
                width * 0.8,
                color,
            );
            if origin_visible && v == 0.0 {
                continue;
            }
            let (x, align) = if left_side {
                (ax - tick - 3.0 * self.scale, Align::Right)
            } else {
                (ax + tick + 3.0 * self.scale, Align::Left)
            };
            out.text(
                Point2::new(x, y),
                align,
                &number(v, y_step),
                size * 0.9,
                color,
            );
        }
        if origin_visible {
            let (x, align) = if left_side {
                (ax - tick - 3.0 * self.scale, Align::Right)
            } else {
                (ax + tick + 3.0 * self.scale, Align::Left)
            };
            let y = if below {
                ay + tick + size * 0.7
            } else {
                ay - tick - size * 0.7
            };
            out.text(Point2::new(x, y), align, "O", size * 0.9, color);
        }
        if !self.x_label.is_empty() {
            let y = if ay - size * 1.1 > top {
                ay - size * 0.95
            } else {
                ay + size * 0.95
            };
            out.text(
                Point2::new(right - 4.0 * self.scale, y),
                Align::Right,
                &self.x_label,
                size,
                color,
            );
        }
        if !self.y_label.is_empty() {
            out.text(
                Point2::new(ax + 8.0 * self.scale, top + size * 0.7),
                Align::Left,
                &self.y_label,
                size,
                color,
            );
        }
    }

    /// Axe optique seul, quand le repère complet est masqué.
    fn optical_axis(&self, out: &mut Painter) {
        let map = self.map();
        if !(map.win.y_min..=map.win.y_max).contains(&0.0) {
            return;
        }
        let y = map.y(0.0);
        out.line(
            Point2::new(map.rect.min.x, y),
            Point2::new(map.rect.max.x, y),
            1.2 * self.scale,
            self.color,
        );
    }

    // ---- Courbes --------------------------------------------------------------------------

    fn curve_prims(&self, curve: &Curve, out: &mut Painter) {
        let Ok(expr) = Expr::parse(&curve.expr) else {
            return;
        };
        let map = self.map();
        let win = map.win;
        let samples = ((self.width / 0.6) as usize).clamp(120, 1500);
        let span_y = win.y_max - win.y_min;
        let limit = span_y * 1.0e4;
        // Points d'échantillonnage : `None` là où la fonction n'est pas définie.
        let mut points: Vec<Option<(f64, f64)>> = Vec::with_capacity(samples + 1);
        for i in 0..=samples {
            let x = win.x_min + (win.x_max - win.x_min) * i as f64 / samples as f64;
            let y = expr.eval(x);
            points.push(y.is_finite().then(|| (x, y.clamp(-limit, limit))));
        }
        let width = curve.width.max(0.5) * self.scale;
        let mut run: Vec<Point2> = Vec::new();
        let mut last_visible: Option<Point2> = None;
        let flush = |run: &mut Vec<Point2>, out: &mut Painter| {
            if run.len() >= 2 {
                if curve.dashed {
                    out.dashed(run, width, curve.color, 7.0 * self.scale, 5.0 * self.scale);
                } else {
                    out.prims.push(FigPrim::Polyline {
                        points: std::mem::take(run),
                        width,
                        color: curve.color,
                    });
                }
            }
            run.clear();
        };
        for pair in points.windows(2) {
            let (Some(a), Some(b)) = (pair[0], pair[1]) else {
                flush(&mut run, out);
                continue;
            };
            // Un pôle ou un saut : on ne relie pas les deux bords.
            if jumps(&expr, a, b, span_y) {
                flush(&mut run, out);
                continue;
            }
            let (pa, pb) = (map.at(a.0, a.1), map.at(b.0, b.1));
            match clip(pa, pb, map.rect) {
                Some((ca, cb)) => {
                    if run.last().map_or(true, |l| l.distance(ca) > 0.05) {
                        flush(&mut run, out);
                        run.push(ca);
                    }
                    run.push(cb);
                    last_visible = Some(cb);
                }
                None => flush(&mut run, out),
            }
        }
        flush(&mut run, out);
        if let (false, Some(end)) = (curve.label.is_empty(), last_visible) {
            let size = self.size();
            out.text(
                Point2::new(
                    end.x - 3.0 * self.scale,
                    (end.y - size * 0.9).max(map.rect.min.y + size * 0.5),
                ),
                Align::Right,
                &curve.label,
                size,
                curve.color,
            );
        }
    }

    // ---- Éléments -------------------------------------------------------------------------

    fn element_prims(&self, element: &Element, out: &mut Painter) {
        let map = self.map();
        let s = self.scale;
        let size = self.size();
        let axis_y = map.y(0.0);
        match element {
            Element::Lens {
                x,
                focal,
                size: half,
                color,
            } => {
                let (x, half) = (f64::from(*x), f64::from(half.abs()));
                let (top, bottom) = (map.at(x, half), map.at(x, -half));
                let width = 1.8 * s;
                out.line(top, bottom, width, *color);
                let converging = *focal >= 0.0;
                for (tip, up) in [(top, true), (bottom, false)] {
                    // Pointes vers l'extérieur (convergente) ou vers l'intérieur (divergente) :
                    // les barbes partent vers le centre de la lentille ou s'en éloignent.
                    let toward_center = if up { 1.0 } else { -1.0 };
                    let sign = if converging {
                        toward_center
                    } else {
                        -toward_center
                    };
                    let (h, k) = (HEAD_HALF_WIDTH * 1.3 * s, HEAD_LENGTH * 0.9 * s);
                    for side in [-1.0, 1.0] {
                        out.line(
                            tip,
                            Point2::new(tip.x + side * h, tip.y + sign * k),
                            width,
                            *color,
                        );
                    }
                }
                // Centre, foyers : nombre de lentilles pour numéroter, si plusieurs.
                let lenses = self
                    .elements
                    .iter()
                    .filter(|e| matches!(e, Element::Lens { .. }))
                    .count();
                let index = self
                    .elements
                    .iter()
                    .filter(|e| matches!(e, Element::Lens { .. }))
                    .position(|e| std::ptr::eq(e, element))
                    .map_or(0, |i| i + 1);
                let tag = |name: &str, prime: bool| {
                    let prime = if prime { "'" } else { "" };
                    if lenses > 1 {
                        format!("{name}{prime}{index}")
                    } else {
                        format!("{name}{prime}")
                    }
                };
                let f = f64::from(*focal);
                let under = axis_y + size * 0.95;
                out.dot(map.at(x, 0.0), 2.2 * s, *color);
                out.text(
                    Point2::new(map.x(x) + 3.0 * s, under),
                    Align::Left,
                    &tag("O", false),
                    size * 0.9,
                    *color,
                );
                if f.abs() > 1e-9 {
                    for (fx, name) in [(x - f, tag("F", false)), (x + f, tag("F", true))] {
                        let p = map.at(fx, 0.0);
                        if p.x >= map.rect.min.x && p.x <= map.rect.max.x {
                            out.line(
                                Point2::new(p.x, axis_y - 3.0 * s),
                                Point2::new(p.x, axis_y + 3.0 * s),
                                1.4 * s,
                                *color,
                            );
                            out.text(
                                Point2::new(p.x, under),
                                Align::Center,
                                &name,
                                size * 0.9,
                                *color,
                            );
                        }
                    }
                }
            }
            Element::Mirror {
                x,
                focal,
                size: half,
                color,
            } => {
                let (x, half) = (f64::from(*x), f64::from(half.abs()));
                let width = 2.0 * s;
                let (top, bottom) = (map.at(x, half), map.at(x, -half));
                // Un miroir courbe se dessine comme une arche de quelques unités de page.
                let bulge = if *focal == 0.0 { 0.0 } else { 9.0 * s };
                let sign = if *focal >= 0.0 { -1.0 } else { 1.0 };
                let steps = 24;
                let mut curve = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let t = i as f32 / steps as f32 * 2.0 - 1.0;
                    let p = top.lerp(bottom, (t + 1.0) / 2.0);
                    curve.push(Point2::new(p.x + sign * bulge * t * t, p.y));
                }
                out.polyline(&curve, width, *color);
                // Hachures sur l'arrière (à droite).
                let hatches = ((bottom.y - top.y).abs() / (9.0 * s)).max(2.0) as usize;
                for i in 0..=hatches {
                    let p = top.lerp(bottom, i as f32 / hatches as f32);
                    let t = i as f32 / hatches as f32 * 2.0 - 1.0;
                    let a = Point2::new(p.x + sign * bulge * t * t, p.y);
                    out.line(
                        a,
                        Point2::new(a.x + 5.0 * s, a.y + 5.0 * s),
                        1.0 * s,
                        *color,
                    );
                }
                let f = f64::from(*focal);
                let under = axis_y + size * 0.95;
                out.dot(map.at(x, 0.0), 2.2 * s, *color);
                out.text(
                    Point2::new(map.x(x) + 8.0 * s, under),
                    Align::Left,
                    "S",
                    size * 0.9,
                    *color,
                );
                if f != 0.0 {
                    for (fx, name) in [(x - f, "F"), (x - 2.0 * f, "C")] {
                        let p = map.at(fx, 0.0);
                        if p.x >= map.rect.min.x && p.x <= map.rect.max.x {
                            out.line(
                                Point2::new(p.x, axis_y - 3.0 * s),
                                Point2::new(p.x, axis_y + 3.0 * s),
                                1.4 * s,
                                *color,
                            );
                            out.text(
                                Point2::new(p.x, under),
                                Align::Center,
                                name,
                                size * 0.9,
                                *color,
                            );
                        }
                    }
                }
            }
            Element::Screen {
                x,
                size: half,
                color,
            } => {
                let (x, half) = (f64::from(*x), f64::from(half.abs()));
                let (top, bottom) = (map.at(x, half), map.at(x, -half));
                out.line(top, bottom, 3.0 * s, *color);
                let hatches = ((bottom.y - top.y).abs() / (9.0 * s)).max(2.0) as usize;
                for i in 0..=hatches {
                    let p = top.lerp(bottom, i as f32 / hatches as f32);
                    out.line(
                        p,
                        Point2::new(p.x + 5.0 * s, p.y + 5.0 * s),
                        1.0 * s,
                        *color,
                    );
                }
            }
            Element::Object {
                x,
                height,
                label,
                color,
            } => {
                let (x, h) = (f64::from(*x), f64::from(*height));
                self.arrow(out, map.at(x, 0.0), map.at(x, h), false, *color, label);
            }
            Element::Point { x, y, label, color } => {
                let p = map.at(f64::from(*x), f64::from(*y));
                out.dot(p, 2.8 * s, *color);
                if !label.is_empty() {
                    out.text(
                        Point2::new(p.x + 5.0 * s, p.y - size * 0.7),
                        Align::Left,
                        label,
                        size,
                        *color,
                    );
                }
            }
            Element::Label { x, y, text, color } => {
                let p = map.at(f64::from(*x), f64::from(*y));
                out.text(p, Align::Center, text, size, *color);
            }
            Element::Vector {
                x0,
                y0,
                x1,
                y1,
                label,
                color,
            } => {
                let a = map.at(f64::from(*x0), f64::from(*y0));
                let b = map.at(f64::from(*x1), f64::from(*y1));
                self.arrow(out, a, b, false, *color, label);
            }
        }
    }

    /// Flèche de `from` à `to`, avec son nom près de la pointe. En pointillés pour une image virtuelle.
    fn arrow(
        &self,
        out: &mut Painter,
        from: Point2,
        to: Point2,
        dashed: bool,
        color: Color,
        label: &str,
    ) {
        let width = 2.0 * self.scale;
        if dashed {
            out.dashed(
                &[from, to],
                width,
                color,
                6.0 * self.scale,
                4.0 * self.scale,
            );
        } else {
            out.line(from, to, width, color);
        }
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let length = dx.hypot(dy);
        if length < 1e-3 {
            return;
        }
        let dir = (dx / length, dy / length);
        out.head(to, dir, width, color);
        if !label.is_empty() {
            let size = self.size();
            // Le nom se place au-delà de la pointe, dans le sens de la flèche.
            let at = Point2::new(to.x + dir.0 * size * 0.9, to.y + dir.1 * size * 0.9);
            out.text(at, Align::Center, label, size, color);
        }
    }

    /// Images et rayons de chaque objet à travers les lentilles et miroirs.
    fn optics_prims(&self, out: &mut Painter) {
        let optics_list = self.optic_list();
        if optics_list.is_empty() {
            return;
        }
        let map = self.map();
        let reach = map.win.x_max - map.win.x_min;
        for element in self.elements.iter().take(MAX_ELEMENTS) {
            let Element::Object {
                x,
                height,
                label,
                color,
            } = element
            else {
                continue;
            };
            let object = (f64::from(*x), f64::from(*height));
            let construction: Construction =
                optics::construct(object, &optics_list, self.rays, reach);
            for segment in &construction.segs {
                let a = map.at(segment.a.0, segment.a.1);
                let b = map.at(segment.b.0, segment.b.1);
                let width = 1.3 * self.scale;
                let faint = Color {
                    a: color.a,
                    ..*color
                };
                let Some((ca, cb)) = clip(a, b, map.rect) else {
                    continue;
                };
                if segment.dashed {
                    out.dashed(&[ca, cb], width, faint, 5.0 * self.scale, 4.0 * self.scale);
                } else {
                    out.line(ca, cb, width, faint);
                }
                if segment.arrow && !segment.dashed {
                    let mid = ca.lerp(cb, 0.5);
                    let (dx, dy) = (cb.x - ca.x, cb.y - ca.y);
                    let length = dx.hypot(dy);
                    if length > 30.0 * self.scale {
                        out.head(mid, (dx / length, dy / length), width * 0.9, faint);
                    }
                }
            }
            for image in &construction.images {
                let tip = map.at(image.x, image.y);
                let foot = map.at(image.x, 0.0);
                if !map.rect.expand(1.0).contains(tip) && !map.rect.expand(1.0).contains(foot) {
                    continue;
                }
                let name = if label.is_empty() {
                    String::new()
                } else {
                    format!("{label}{}", "'".repeat(image.stage + 1))
                };
                self.arrow(out, foot, tip, !image.real, *color, &name);
            }
        }
    }

    fn optic_list(&self) -> Vec<Optic> {
        let mut list: Vec<Optic> = self
            .elements
            .iter()
            .take(MAX_ELEMENTS)
            .filter_map(Element::optic)
            .filter(|o| o.x.is_finite() && o.f.is_finite())
            .collect();
        list.sort_by(|a, b| a.x.total_cmp(&b.x));
        list
    }
}

/// Pas « rond » (1, 2 ou 5 fois une puissance de 10) qui donne environ `target` graduations.
fn nice_step(span: f64, target: f64) -> f64 {
    let raw = (span / target.max(1.0)).max(1e-12);
    let magnitude = 10f64.powf(raw.log10().floor());
    let n = raw / magnitude;
    let factor = if n < 1.5 {
        1.0
    } else if n < 3.5 {
        2.0
    } else if n < 7.5 {
        5.0
    } else {
        10.0
    };
    factor * magnitude
}

/// Nombre écrit avec juste ce qu'il faut de décimales pour le pas `step` (virgule décimale).
fn number(v: f64, step: f64) -> String {
    let decimals = if step >= 1.0 {
        0
    } else {
        (-step.log10().floor()).clamp(0.0, 6.0) as usize
    };
    let text = format!("{v:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    let text = if text == "-0" { "0".to_owned() } else { text };
    text.replace('.', ",")
}

/// Y a-t-il un pôle ou un saut entre deux échantillons ? Une courbe raide mais continue se
/// reconnaît à ce que l'écart se réduit quand on resserre l'intervalle ; un saut reste entier.
fn jumps(expr: &Expr, a: (f64, f64), b: (f64, f64), span_y: f64) -> bool {
    if (b.1 - a.1).abs() <= span_y * 2.0 {
        return false;
    }
    let (mut xa, mut ya, mut xb, mut yb) = (a.0, a.1, b.0, b.1);
    let initial = (yb - ya).abs();
    for _ in 0..24 {
        let xm = (xa + xb) / 2.0;
        let ym = expr.eval(xm);
        if !ym.is_finite() {
            return true;
        }
        if (ym - ya).abs() > (yb - ym).abs() {
            (xb, yb) = (xm, ym);
        } else {
            (xa, ya) = (xm, ym);
        }
    }
    (yb - ya).abs() > initial * 0.25
}

/// Partie du segment `[a, b]` qui est dans `rect` (Liang-Barsky).
fn clip(a: Point2, b: Point2, rect: Rect2) -> Option<(Point2, Point2)> {
    let (dx, dy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let edges = [
        (-dx, f64::from(a.x - rect.min.x)),
        (dx, f64::from(rect.max.x - a.x)),
        (-dy, f64::from(a.y - rect.min.y)),
        (dy, f64::from(rect.max.y - a.y)),
    ];
    for (p, q) in edges {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                t0 = t0.max(r);
            } else {
                if r < t0 {
                    return None;
                }
                t1 = t1.min(r);
            }
        }
    }
    let at = |t: f64| Point2::new(a.x + (t * dx) as f32, a.y + (t * dy) as f32);
    Some((at(t0), at(t1)))
}

/// Accumule les primitives d'une figure.
struct Painter {
    prims: Vec<FigPrim>,
    scale: f32,
}

impl Painter {
    fn new(figure: &Figure) -> Self {
        Self {
            prims: Vec::new(),
            scale: figure.scale,
        }
    }

    fn line(&mut self, a: Point2, b: Point2, width: f32, color: Color) {
        self.prims.push(FigPrim::Polyline {
            points: vec![a, b],
            width,
            color,
        });
    }

    fn polyline(&mut self, points: &[Point2], width: f32, color: Color) {
        self.prims.push(FigPrim::Polyline {
            points: points.to_vec(),
            width,
            color,
        });
    }

    fn dot(&mut self, at: Point2, radius: f32, color: Color) {
        self.prims.push(FigPrim::Dot { at, radius, color });
    }

    fn text(&mut self, at: Point2, align: Align, text: &str, size: f32, color: Color) {
        self.prims.push(FigPrim::Text {
            at,
            align,
            text: text.to_owned(),
            size,
            color,
        });
    }

    /// Tête de flèche dont la pointe est en `tip`, la flèche allant dans le sens `dir`.
    fn head(&mut self, tip: Point2, dir: (f32, f32), width: f32, color: Color) {
        let s = self.scale;
        let (len, half) = (HEAD_LENGTH * s, HEAD_HALF_WIDTH * s);
        let base = Point2::new(tip.x - dir.0 * len, tip.y - dir.1 * len);
        let normal = (-dir.1, dir.0);
        self.prims.push(FigPrim::Polyline {
            points: vec![
                Point2::new(base.x + normal.0 * half, base.y + normal.1 * half),
                tip,
                Point2::new(base.x - normal.0 * half, base.y - normal.1 * half),
            ],
            width,
            color,
        });
    }

    /// Trait pointillé le long de `points` : `on` de trait, `off` de blanc.
    fn dashed(&mut self, points: &[Point2], width: f32, color: Color, on: f32, off: f32) {
        let (on, off) = (on.max(1.0), off.max(1.0));
        let mut drawing = true;
        let mut left = on;
        let mut piece: Vec<Point2> = Vec::new();
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = a.distance(b);
            if length < 1e-6 {
                continue;
            }
            let mut at = 0.0;
            if drawing && piece.is_empty() {
                piece.push(a);
            }
            while at < length {
                let step = left.min(length - at);
                at += step;
                left -= step;
                let p = a.lerp(b, at / length);
                if drawing {
                    piece.push(p);
                }
                if left <= 1e-6 {
                    if drawing {
                        self.polyline(&std::mem::take(&mut piece), width, color);
                    }
                    drawing = !drawing;
                    left = if drawing { on } else { off };
                    if drawing {
                        piece.push(p);
                    }
                }
            }
        }
        if piece.len() >= 2 {
            self.polyline(&piece, width, color);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    fn polylines(prims: &[FigPrim]) -> Vec<&Vec<Point2>> {
        prims
            .iter()
            .filter_map(|p| match p {
                FigPrim::Polyline { points, .. } => Some(points),
                _ => None,
            })
            .collect()
    }

    fn texts(prims: &[FigPrim]) -> Vec<String> {
        prims
            .iter()
            .filter_map(|p| match p {
                FigPrim::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn graph_with(expr: &str) -> Figure {
        let mut f = Figure::graph(Color::BLACK);
        f.curves.push(Curve::new(expr, Color::rgb(200, 0, 0)));
        f
    }

    fn inside(f: &Figure, p: &Point2) -> bool {
        f.frame_rect().expand(0.5).contains(*p)
    }

    #[test]
    fn nice_steps_are_round() {
        assert_eq!(nice_step(10.0, 5.0), 2.0);
        assert_eq!(nice_step(10.0, 10.0), 1.0);
        assert_eq!(nice_step(1.0, 5.0), 0.2);
        assert_eq!(nice_step(100.0, 4.0), 20.0);
    }

    #[test]
    fn numbers_use_a_decimal_comma_and_no_trailing_zeros() {
        assert_eq!(number(2.0, 1.0), "2");
        assert_eq!(number(0.5, 0.5), "0,5");
        assert_eq!(number(-1.25, 0.05), "-1,25");
        assert_eq!(number(-0.0, 1.0), "0");
        assert_eq!(number(1500.0, 500.0), "1500");
    }

    #[test]
    fn curve_stays_inside_the_frame() {
        let f = graph_with("x^2");
        let prims = f.prims();
        let mut points = 0;
        for line in polylines(&prims) {
            for p in line {
                assert!(inside(&f, p), "{p:?} hors du cadre");
                points += 1;
            }
        }
        assert!(points > 100);
    }

    #[test]
    fn curve_passes_where_the_function_says() {
        // y = x : passe par le centre du cadre.
        let mut f = Figure::graph(Color::BLACK);
        f.pos = Point2::new(100.0, 50.0);
        f.curves.push(Curve::new("x", Color::rgb(0, 0, 255)));
        let center = Point2::new(100.0 + f.width / 2.0, 50.0 + f.height / 2.0);
        let curve = f
            .prims()
            .into_iter()
            .find_map(|p| match p {
                FigPrim::Polyline { points, color, .. } if color == Color::rgb(0, 0, 255) => {
                    Some(points)
                }
                _ => None,
            })
            .expect("la courbe est tracée");
        assert!(
            curve
                .windows(2)
                .any(|w| dist_to_segment(center, w[0], w[1]) < 0.5),
            "y = x passe par l'origine"
        );
    }

    #[test]
    fn poles_are_not_joined() {
        // 1/x : deux branches, rien ne traverse x = 0 d'un bord à l'autre.
        let f = graph_with("1/x");
        let prims = f.prims();
        let zero_x = f.pos.x + f.width / 2.0;
        let curve_color = Color::rgb(200, 0, 0);
        let branches: Vec<&Vec<Point2>> = prims
            .iter()
            .filter_map(|p| match p {
                FigPrim::Polyline { points, color, .. } if *color == curve_color => Some(points),
                _ => None,
            })
            .collect();
        assert!(branches.len() >= 2, "{} branche(s)", branches.len());
        for b in branches {
            let left = b.iter().all(|p| p.x < zero_x + 1.0);
            let right = b.iter().all(|p| p.x > zero_x - 1.0);
            assert!(left || right, "une branche traverse le pôle");
        }
    }

    #[test]
    fn tangent_breaks_at_each_asymptote_but_steep_lines_stay_whole() {
        let f = graph_with("tan(x)");
        let curve_color = Color::rgb(200, 0, 0);
        let count = f
            .prims()
            .iter()
            .filter(|p| matches!(p, FigPrim::Polyline { color, .. } if *color == curve_color))
            .count();
        // x de -5 à 5 : asymptotes en ±π/2 et ±3π/2, donc cinq branches.
        assert_eq!(count, 5);
        // Une droite très raide reste d'un seul tenant.
        let f = graph_with("1000x");
        let count = f
            .prims()
            .iter()
            .filter(|p| matches!(p, FigPrim::Polyline { color, .. } if *color == curve_color))
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn undefined_ranges_leave_gaps_and_bad_formulas_draw_nothing() {
        let curve_color = Color::rgb(200, 0, 0);
        let count = |f: &Figure| {
            f.prims()
                .iter()
                .filter(|p| matches!(p, FigPrim::Polyline { color, .. } if *color == curve_color))
                .count()
        };
        let f = graph_with("sqrt(x)");
        let sqrt = f.prims();
        let zero_x = f.pos.x + f.width / 2.0;
        for p in &sqrt {
            if let FigPrim::Polyline { points, color, .. } = p {
                if *color == curve_color {
                    assert!(
                        points.iter().all(|q| q.x >= zero_x - 1.0),
                        "rien à gauche de 0"
                    );
                }
            }
        }
        assert_eq!(count(&graph_with("2+")), 0);
        assert_eq!(count(&graph_with("")), 0);
        assert_eq!(
            graph_with("2+").curve_errors()[0]
                .as_deref()
                .map(|e| !e.is_empty()),
            Some(true)
        );
        assert_eq!(graph_with("").curve_errors()[0], None);
    }

    #[test]
    fn axes_are_labeled_and_origin_is_marked() {
        let f = Figure::graph(Color::BLACK);
        let t = texts(&f.prims());
        assert!(t.contains(&"x".to_owned()) && t.contains(&"y".to_owned()));
        assert!(t.contains(&"O".to_owned()));
        assert!(
            !t.contains(&"0".to_owned()),
            "l'origine est notée O, pas deux zéros"
        );
        assert!(t.contains(&"2".to_owned()) && t.contains(&"-2".to_owned()));
    }

    #[test]
    fn axes_stay_on_the_edge_when_zero_is_out_of_range() {
        let mut f = Figure::graph(Color::BLACK);
        f.x_min = 2.0;
        f.x_max = 8.0;
        f.y_min = 10.0;
        f.y_max = 20.0;
        let prims = f.prims();
        for line in polylines(&prims) {
            for p in line {
                assert!(f.frame_rect().expand(12.0).contains(*p), "{p:?}");
            }
        }
        assert!(!texts(&prims).contains(&"O".to_owned()));
    }

    #[test]
    fn grid_and_frame_can_be_turned_off() {
        let mut f = Figure::graph(Color::BLACK);
        let with_grid = f.prims().len();
        f.grid = false;
        assert!(f.prims().len() < with_grid);
        f.axes = false;
        let bare = f.prims().len();
        assert_eq!(bare, 0);
        f.frame = true;
        assert_eq!(f.prims().len(), 1);
    }

    #[test]
    fn orthonormal_window_follows_the_frame_shape() {
        let mut f = Figure::graph(Color::BLACK);
        f.equal = true;
        f.width = 400.0;
        f.height = 200.0;
        f.x_min = -10.0;
        f.x_max = 10.0;
        f.y_min = 0.0;
        f.y_max = 1.0;
        let w = f.window();
        assert!((w.y_max - w.y_min - 10.0).abs() < 1e-9);
        assert!(
            ((w.y_max + w.y_min) / 2.0 - 0.5).abs() < 1e-9,
            "centré sur le milieu demandé"
        );
    }

    #[test]
    fn degenerate_windows_are_repaired() {
        let mut f = Figure::graph(Color::BLACK);
        f.x_min = 3.0;
        f.x_max = 3.0;
        f.y_min = f32::NAN;
        f.y_max = 1.0;
        let w = f.window();
        assert!(w.x_max > w.x_min && w.y_max > w.y_min);
        f.curves.push(Curve::new("x", Color::BLACK));
        assert!(!f.prims().is_empty());
    }

    #[test]
    fn optics_figure_draws_axis_lens_object_image_and_rays() {
        let f = Figure::optics(Color::BLACK);
        let prims = f.prims();
        let t = texts(&prims);
        for label in ["O", "F", "F'", "B", "B'"] {
            assert!(
                t.contains(&label.to_owned()),
                "il manque « {label} » : {t:?}"
            );
        }
        // Sans rayons : l'image reste, les trois rayons principaux disparaissent.
        let mut without = f.clone();
        without.rays = false;
        assert!(without.prims().len() + 6 < prims.len());
        assert!(texts(&without.prims()).contains(&"B'".to_owned()));
    }

    #[test]
    fn several_lenses_are_numbered() {
        let mut f = Figure::optics(Color::BLACK);
        f.elements.push(Element::Lens {
            x: 8.0,
            focal: 1.5,
            size: 2.0,
            color: Color::BLACK,
        });
        let t = texts(&f.prims());
        for label in ["O1", "F1", "F'1", "O2", "F2", "F'2", "B'", "B''"] {
            assert!(
                t.contains(&label.to_owned()),
                "il manque « {label} » : {t:?}"
            );
        }
    }

    #[test]
    fn virtual_images_are_dashed() {
        let mut f = Figure::optics(Color::rgb(1, 2, 3));
        f.rays = false;
        f.elements[1] = Element::Object {
            x: -2.0,
            height: 1.0,
            label: String::new(),
            color: Color::rgb(1, 2, 3),
        };
        // Objet dans la distance focale : image virtuelle, donc dessinée en plusieurs morceaux.
        let image_pieces = f
            .prims()
            .iter()
            .filter(|p| matches!(p, FigPrim::Polyline { width, .. } if (*width - 2.0).abs() < 1e-3))
            .count();
        assert!(image_pieces > 4, "{image_pieces}");
    }

    #[test]
    fn mirrors_and_screens_and_annotations_draw_something() {
        let mut f = Figure::graph(Color::BLACK);
        f.axes = false;
        f.grid = false;
        let base = f.prims().len();
        for element in [
            Element::Mirror {
                x: 1.0,
                focal: 3.0,
                size: 2.0,
                color: Color::BLACK,
            },
            Element::Mirror {
                x: 1.0,
                focal: -3.0,
                size: 2.0,
                color: Color::BLACK,
            },
            Element::Mirror {
                x: 1.0,
                focal: 0.0,
                size: 2.0,
                color: Color::BLACK,
            },
            Element::Screen {
                x: 2.0,
                size: 2.0,
                color: Color::BLACK,
            },
            Element::Point {
                x: 0.0,
                y: 0.0,
                label: "A".into(),
                color: Color::BLACK,
            },
            Element::Label {
                x: 0.0,
                y: 1.0,
                text: "texte".into(),
                color: Color::BLACK,
            },
            Element::Vector {
                x0: 0.0,
                y0: 0.0,
                x1: 1.0,
                y1: 1.0,
                label: "v".into(),
                color: Color::BLACK,
            },
        ] {
            let mut g = f.clone();
            g.elements.push(element.clone());
            assert!(g.prims().len() > base, "{element:?} ne dessine rien");
        }
    }

    #[test]
    fn hit_ignores_the_empty_inside_so_the_eraser_cannot_delete_a_figure_by_accident() {
        let mut f = Figure::graph(Color::BLACK);
        f.axes = false;
        f.grid = false;
        f.curves.push(Curve::new("x", Color::BLACK));
        let empty = Point2::new(f.pos.x + f.width * 0.9, f.pos.y + f.height * 0.1);
        assert!(!f.hit(empty, 2.0));
        assert!(
            f.contains(empty),
            "mais un clic dans le cadre le sélectionne"
        );
        let on_curve = Point2::new(f.pos.x + f.width / 2.0, f.pos.y + f.height / 2.0);
        assert!(f.hit(on_curve, 2.0));
        assert!(!f.hit(Point2::new(-500.0, -500.0), 2.0));
    }

    #[test]
    fn transform_moves_and_scales_and_stays_upright() {
        let f = graph_with("x");
        let moved = f.transformed(&Similarity {
            pivot: Point2::new(0.0, 0.0),
            scale: 2.0,
            angle: 0.7,
            translate: Point2::new(10.0, 0.0),
        });
        assert_eq!((moved.width, moved.height), (f.width * 2.0, f.height * 2.0));
        assert_eq!(moved.scale, 2.0);
        assert_eq!(moved.curves, f.curves);
        assert_eq!(moved.id, f.id);
    }

    #[test]
    fn recolor_changes_everything_and_keeps_alpha() {
        let mut f = Figure::optics(Color::BLACK);
        f.curves.push(Curve::new("x", Color::rgb(9, 9, 9)));
        f.recolor(Color::rgb(10, 20, 30));
        assert_eq!(f.color, Color::rgb(10, 20, 30));
        assert!(f.curves.iter().all(|c| c.color == Color::rgb(10, 20, 30)));
        assert!(f
            .elements
            .iter()
            .all(|e| e.color() == Color::rgb(10, 20, 30)));
    }

    #[test]
    fn dashes_alternate_and_cover_the_line() {
        let f = Figure::graph(Color::BLACK);
        let mut p = Painter::new(&f);
        p.dashed(
            &[Point2::new(0.0, 0.0), Point2::new(100.0, 0.0)],
            1.0,
            Color::BLACK,
            10.0,
            10.0,
        );
        // Dix tirets pleins sur cent unités : 0-10, 20-30, … 80-90.
        assert_eq!(p.prims.len(), 5);
        if let FigPrim::Polyline { points, .. } = &p.prims[1] {
            assert!(
                (points[0].x - 20.0).abs() < 1e-3
                    && (points.last().map_or(0.0, |q| q.x) - 30.0).abs() < 1e-3
            );
        }
    }

    #[test]
    fn clipping_keeps_the_visible_part() {
        let r = Rect2 {
            min: Point2::new(0.0, 0.0),
            max: Point2::new(10.0, 10.0),
        };
        let (a, b) = clip(Point2::new(-10.0, 5.0), Point2::new(20.0, 5.0), r).expect("traverse");
        assert!((a.x - 0.0).abs() < 1e-4 && (b.x - 10.0).abs() < 1e-4);
        assert!(clip(Point2::new(-5.0, -5.0), Point2::new(-1.0, 20.0), r).is_none());
        assert!(clip(Point2::new(1.0, 1.0), Point2::new(2.0, 2.0), r).is_some());
    }

    #[test]
    fn a_figure_round_trips_through_postcard() {
        let mut f = Figure::optics(Color::rgb(1, 2, 3));
        f.curves.push(Curve::new("sin(x)/x", Color::rgb(4, 5, 6)));
        let bytes = postcard::to_stdvec(&f).expect("sérialisation");
        let back: Figure = postcard::from_bytes(&bytes).expect("lecture");
        assert_eq!(back, f);
    }

    #[test]
    fn plotting_cost_is_bounded() {
        let mut f = Figure::graph(Color::BLACK);
        f.width = 1.0e6;
        for _ in 0..100 {
            f.curves.push(Curve::new("sin(x)", Color::BLACK));
        }
        // Un nombre de points borné malgré une taille démesurée : le test finit vite.
        let curves = f
            .prims()
            .iter()
            .filter(|p| matches!(p, FigPrim::Polyline { .. }))
            .count();
        assert!(curves > 0);
    }
}
