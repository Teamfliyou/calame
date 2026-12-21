//! Canevas vectoriel : zoom, déplacement, outils de dessin, gommes, lasso, texte, grafcet et pipette.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use calame_core::background::{paper_rect, PAGE_HEIGHT, PAGE_WIDTH};
use calame_core::figure::{Align, FigPrim};
use calame_core::formula;
use calame_core::grafcet::{self, Anchor, Prim};
use calame_core::{
    snap, ActionText, Activation, AssetId, Background, BrushKind, Color, Edge, Figure, GrafcetKind,
    GrafcetSymbol, Handle, History, ImageBox, Instrument, InstrumentKind, Item, Page, Point2,
    Rect2, Similarity, Stroke, StrokePoint, TextBox, UNITS_PER_MM,
};
use calame_input::pen;
use calame_input::touch::Fingers;
use calame_shapes::{recognize_stroke, Recognized, ShapeKind};
use egui::epaint::{TextShape, Vertex};
use egui::{Color32, FontId, Mesh, Painter, Pos2, Rect, Sense, Shape, Vec2};
use uuid::Uuid;

use crate::grafcet_editor::{self, Fields, Outcome};
use crate::instruments_ui;
use crate::render_cache::{RenderCache, SMOOTHING};
use crate::theme;
use crate::tools::{PenAction, Tool, ToolSettings};

/// Vue sur la page infinie : `offset` est le point de page affiché au coin haut-gauche.
#[derive(Clone, Copy)]
pub struct View {
    pub offset: Vec2,
    pub zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            offset: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl View {
    fn to_screen(self, origin: Pos2, p: Point2) -> Pos2 {
        origin + (Vec2::new(p.x, p.y) - self.offset) * self.zoom
    }

    fn to_page(self, origin: Pos2, s: Pos2) -> Point2 {
        let v = (s - origin) / self.zoom + self.offset;
        Point2::new(v.x, v.y)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Mouse,
    /// Doigt ou stylet, avec l'identifiant du contact : chacun ne mène que son propre geste.
    Touch(u64),
}

/// Geste de dessin ou de manipulation commencé par un doigt, qu'un second doigt peut reprendre.
#[derive(Clone, Copy)]
struct FingerStroke {
    id: u64,
    pos: Pos2,
    since: Instant,
}

enum TransformOp {
    Move { start: Point2 },
    Scale { pivot: Point2, start_dist: f32 },
    Rotate { pivot: Point2, start_angle: f32 },
}

enum InstrumentOp {
    Move { last: Point2 },
    Handle(Handle),
}

/// Un appui bref et immobile : sur un symbole de grafcet il ouvre sa saisie, et juste après une
/// saisie il la referme sans laisser de point.
#[derive(Clone, Copy)]
struct Tap {
    /// Symbole touché.
    target: Option<Uuid>,
    start: Pos2,
    since: Instant,
}

enum Gesture {
    None,
    /// Page tirée avec un bouton du stylet ou de la souris ; `last` est à l'écran.
    Pan {
        last: Pos2,
        source: Source,
    },
    Draw {
        stroke: Stroke,
        /// Bord d'instrument sur lequel le trait est guidé, s'il a commencé à son contact.
        lock: Option<Edge>,
        /// Dernier point où le stylet a réellement bougé, et quand : sert à détecter le maintien.
        anchor: Point2,
        last_move: Instant,
        /// Forme reconnue pendant un maintien immobile, qui remplacera le trait au relâchement.
        snapped: Option<Recognized>,
        /// `Some` tant que ce trait peut encore être un simple toucher sur un grafcet.
        tap: Option<Tap>,
        source: Source,
    },
    Instrument {
        index: usize,
        op: InstrumentOp,
        source: Source,
    },
    EraseStroke {
        hits: HashSet<Uuid>,
        last: Point2,
        source: Source,
    },
    EraseArea {
        /// Pour chaque trait touché (clé : identifiant d'origine), les morceaux restants.
        pieces: HashMap<Uuid, Vec<Stroke>>,
        last: Point2,
        source: Source,
    },
    Lasso {
        points: Vec<Point2>,
        source: Source,
    },
    /// Liaison ou divergence de grafcet en cours de tracé.
    GrafcetLine {
        kind: GrafcetKind,
        from: Point2,
        to: Point2,
        source: Source,
    },
    Transform {
        op: TransformOp,
        current: Similarity,
        source: Source,
    },
}

impl Gesture {
    fn source(&self) -> Option<Source> {
        match self {
            Self::None => None,
            Self::Draw { source, .. }
            | Self::Pan { source, .. }
            | Self::EraseStroke { source, .. }
            | Self::EraseArea { source, .. }
            | Self::Lasso { source, .. }
            | Self::GrafcetLine { source, .. }
            | Self::Instrument { source, .. }
            | Self::Transform { source, .. } => Some(*source),
        }
    }
}

/// Zone de texte en cours de saisie. Texte vide à la validation : l'élément disparaît.
struct TextEdit {
    /// `Some` si l'on modifie un texte existant.
    id: Option<Uuid>,
    pos: Point2,
    text: String,
    font_size: f32,
    color: Color,
    angle: f32,
    /// Vrai avant la première image, pour donner le focus au champ.
    fresh: bool,
}

/// Symbole de grafcet en cours de saisie, déjà posé sur la page.
struct SymbolEdit {
    symbol: GrafcetSymbol,
    fields: Fields,
}

impl SymbolEdit {
    fn new(symbol: GrafcetSymbol) -> Self {
        let (text, condition, activation) = if symbol.kind == GrafcetKind::Action {
            let action = ActionText::parse(&symbol.text);
            (action.label, action.condition, action.activation)
        } else {
            (symbol.text.clone(), String::new(), Activation::Continuous)
        };
        Self {
            fields: Fields {
                kind: symbol.kind,
                text,
                condition,
                activation,
                fresh: true,
            },
            symbol,
        }
    }

    /// Le symbole tel qu'il serait validé maintenant.
    fn result(&self) -> GrafcetSymbol {
        let text = if self.fields.kind == GrafcetKind::Action {
            ActionText {
                label: self.fields.text.clone(),
                condition: self.fields.condition.clone(),
                activation: self.fields.activation,
            }
            .compose()
        } else {
            self.fields.text.trim().to_owned()
        };
        let mut symbol = self.symbol.clone();
        symbol.set_text(text);
        symbol
    }
}

enum Event {
    /// La dernière valeur est l'action du bouton tenu, qui remplace l'outil le temps du geste.
    Down(Source, Pos2, f32, Option<PenAction>),
    Move(Source, Pos2, f32),
    Up(Source, Pos2),
}

/// Textures des images déjà chargées, avec leur taille en unités de page.
pub type ImageTextures = HashMap<AssetId, (egui::TextureHandle, Vec2)>;

/// Ce dont les gestes ont besoin en dehors du canevas.
struct Cx<'a> {
    page: &'a mut Page,
    history: &'a mut History,
    tools: &'a mut ToolSettings,
    painter: &'a Painter,
    images: &'a ImageTextures,
}

pub struct Canvas {
    pub view: View,
    gesture: Gesture,
    selection: HashSet<Uuid>,
    text_edit: Option<TextEdit>,
    symbol_edit: Option<SymbolEdit>,
    last_tool: Tool,
    /// Doigts qui déplacent ou zooment la page.
    fingers: Fingers,
    finger_stroke: Option<FingerStroke>,
    /// Contacts actuellement posés : tant qu'il y en a, la souris qu'ils imitent est ignorée.
    touching: HashSet<u64>,
    /// Bouton de souris qui mène le geste en cours.
    mouse_button: egui::PointerButton,
    /// Règle, équerre, rapporteur et compas posés sur la page (non enregistrés avec elle).
    pub instruments: Vec<Instrument>,
    active_instrument: Option<usize>,
    /// Centre de la zone visible, en coordonnées de page : là où apparaissent les nouveaux instruments.
    viewport_center: Point2,
    /// Lissage et rectangles englobants des traits, calculés une fois (voir `render_cache`).
    render_cache: RenderCache,
    /// Dernière forme reconnue, affichée un instant pour indiquer comment l'annuler.
    notice: Option<(ShapeKind, Instant)>,
    /// Faux tant que la page n'a pas été centrée dans la zone visible.
    centered: bool,
    /// Zone du canevas à l'écran lors de la dernière image.
    last_rect: Rect,
    /// Feuille de base (A4 ou image de fond) de la dernière image, pour le mode A4.
    sheet: Rect2,
    /// Feuille de base (A4 ou image de fond) à la dernière image : limite du mode A4.
    base_sheet: Rect2,
    /// Dernière position (écran) et pression du trait en cours : le défilement au bord s'en sert
    /// même quand le stylet ne bouge plus.
    pen_screen: Option<(Pos2, f32)>,
    /// Depuis quand le stylet est dans la zone de bord, pour ne pas défiler à un simple frôlement.
    edge_since: Option<Instant>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            view: View::default(),
            gesture: Gesture::None,
            selection: HashSet::new(),
            text_edit: None,
            symbol_edit: None,
            last_tool: Tool::Pen,
            fingers: Fingers::default(),
            finger_stroke: None,
            touching: HashSet::new(),
            mouse_button: egui::PointerButton::Primary,
            instruments: Vec::new(),
            active_instrument: None,
            viewport_center: Point2::default(),
            render_cache: RenderCache::default(),
            notice: None,
            centered: false,
            last_rect: Rect::NOTHING,
            sheet: Rect2 {
                min: Point2::new(0.0, 0.0),
                max: Point2::new(PAGE_WIDTH, PAGE_HEIGHT),
            },
            base_sheet: Rect2 {
                min: Point2::new(0.0, 0.0),
                max: Point2::new(PAGE_WIDTH, PAGE_HEIGHT),
            },
            pen_screen: None,
            edge_since: None,
        }
    }
}

/// Espace laissé au-dessus de la page centrée, en pixels.
const TOP_MARGIN: f32 = 28.0;
/// Largeur maximale de la page à l'écran au centrage, en pixels.
const PAGE_MAX_PX: f32 = 840.0;
/// Pas des points du bureau, en pixels à l'écran au zoom 1.
const DESK_STEP: f32 = 22.0;
const MIN_ZOOM: f32 = 0.1;
const MAX_ZOOM: f32 = 8.0;
/// Rayon de capture des poignées de la sélection, en pixels d'écran.
const HANDLE_RADIUS: f32 = 12.0;
const ROTATE_HANDLE_OFFSET: f32 = 28.0;
/// Décalage d'un collage par rapport à l'original, en unités de page.
const PASTE_OFFSET: f32 = 24.0;
/// Largeur maximale d'une image à son arrivée sur la page, en unités de page.
const PLACED_IMAGE_MAX_WIDTH: f32 = PAGE_WIDTH * 0.9;
/// Largeur maximale d'un texte collé, en unités de page.
const PASTED_TEXT_MAX_WIDTH: f32 = PAGE_WIDTH * 0.85;
/// Distance à partir de laquelle un trait commençant près d'un bord s'y accroche, en pixels d'écran.
const SNAP_PX: f32 = 16.0;
/// Un second doigt posé avant ce délai annule le trait du premier : c'était un début de zoom.
const SECOND_FINGER_DELAY: Duration = Duration::from_millis(350);
/// Un appui est un toucher s'il dure moins que cela et ne bouge pas davantage (pixels d'écran).
const TAP_TIME: Duration = Duration::from_millis(500);
const TAP_SLOP_PX: f32 = 8.0;
/// Marge de toucher autour d'un symbole de grafcet, en pixels d'écran.
const TAP_REACH_PX: f32 = 16.0;
/// Durée d'immobilité du stylet, trait posé, qui déclenche la reconnaissance de forme.
const HOLD_DELAY: Duration = Duration::from_millis(600);
/// Déplacement toléré pendant le maintien, en pixels d'écran.
const HOLD_SLOP_PX: f32 = 3.0;
const NOTICE_DURATION: Duration = Duration::from_millis(2500);
/// Largeur de la zone de bord qui déclenche le défilement, en pixels d'écran (bornes).
const EDGE_ZONE_MIN_PX: f32 = 40.0;
const EDGE_ZONE_MAX_PX: f32 = 96.0;
/// Le stylet doit rester ce temps dans la zone avant que la page ne bouge : un frôlement ne défile pas.
const EDGE_DWELL: Duration = Duration::from_millis(200);
/// Vitesse maximale (pixels d'écran par seconde, stylet tout au bord) selon le réglage 1, 2, 3.
const EDGE_SPEEDS: [f32; 3] = [260.0, 520.0, 950.0];
/// Débord autorisé autour de la feuille, en pixels d'écran.
const EDGE_OVERSCROLL_PX: f32 = 120.0;

fn color32(c: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Couleur d'affichage d'une encre : éclaircie sur le papier sombre.
fn ink(c: Color, dark: bool) -> Color32 {
    theme::display_ink(color32(c), dark)
}

impl Canvas {
    pub fn has_selection(&self) -> bool {
        !self.selection.is_empty()
    }

    /// Zone du canevas à l'écran lors de la dernière image.
    pub fn rect(&self) -> Rect {
        self.last_rect
    }

    /// Recentre la page à la prochaine image, à un zoom qui la montre sur toute sa largeur.
    pub fn recenter(&mut self) {
        self.centered = false;
    }

    /// Zoom (ou dézoom) autour du centre de la zone visible.
    pub fn zoom_by(&mut self, factor: f32) {
        let rect = self.last_rect;
        if !rect.is_positive() {
            return;
        }
        let center = rect.center();
        let before = self.view.to_page(rect.min, center);
        self.view.zoom = (self.view.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let after = self.view.to_page(rect.min, center);
        self.view.offset += Vec2::new(before.x - after.x, before.y - after.y);
    }

    /// Zone de la sélection à l'écran, pour y poser la barre d'actions (rien pendant un geste).
    pub fn selection_screen_rect(&self, page: &Page) -> Option<Rect> {
        if !matches!(self.gesture, Gesture::None) {
            return None;
        }
        let bounds = self.selection_bounds(page, None)?;
        let origin = self.last_rect.min;
        Some(Rect::from_min_max(
            self.view.to_screen(origin, bounds.min),
            self.view.to_screen(origin, bounds.max),
        ))
    }

    /// Duplique la sélection (décalée) et sélectionne la copie.
    pub fn duplicate_selection(&mut self, page: &mut Page, history: &mut History) {
        let items = self.selected_items(page);
        if !items.is_empty() {
            self.paste(page, history, &items);
        }
    }

    /// Remplace chaque trait sélectionné par la forme qu'il évoque (droite, cercle, rectangle…).
    /// Renvoie le nombre de traits redressés.
    pub fn straighten_selection(&mut self, page: &mut Page, history: &mut History) -> usize {
        let mut replacements = HashMap::new();
        for item in self.selected_items(page) {
            if let Item::Stroke(stroke) = &item {
                if let Some(shape) = recognize_stroke(stroke, false) {
                    self.selection.remove(&stroke.id);
                    self.selection.insert(shape.stroke.id);
                    replacements.insert(stroke.id, vec![Item::Stroke(shape.stroke)]);
                }
            }
        }
        let count = replacements.len();
        if count > 0 {
            history.replace_items(page, replacements);
        }
        count
    }

    /// Informe le canevas d'un changement d'outil voulu par l'application : la sélection est conservée.
    pub fn sync_tool(&mut self, tool: Tool) {
        self.last_tool = tool;
    }

    pub fn add_instrument(&mut self, kind: InstrumentKind) {
        self.instruments
            .push(Instrument::new(kind, self.viewport_center));
        self.active_instrument = Some(self.instruments.len() - 1);
    }

    pub fn remove_active_instrument(&mut self) {
        if let Some(i) = self.active_instrument.take() {
            if i < self.instruments.len() {
                self.instruments.remove(i);
            }
        }
    }

    pub fn clear_instruments(&mut self) {
        self.instruments.clear();
        self.active_instrument = None;
    }

    pub fn instrument_count(&self) -> usize {
        self.instruments.len()
    }

    pub fn has_active_instrument(&self) -> bool {
        self.active_instrument.is_some()
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    pub fn select_all(&mut self, page: &Page) {
        self.selection = page.items.iter().map(Item::id).collect();
    }

    /// Copie des éléments sélectionnés, dans l'ordre de la page.
    pub fn selected_items(&self, page: &Page) -> Vec<Item> {
        page.items
            .iter()
            .filter(|i| self.selection.contains(&i.id()))
            .cloned()
            .collect()
    }

    pub fn delete_selection(&mut self, page: &mut Page, history: &mut History) {
        let ids: Vec<Uuid> = self.selection.drain().collect();
        history.remove_items(page, &ids);
    }

    /// Applique `color` aux éléments sélectionnés (la transparence du surligneur est conservée).
    pub fn recolor_selection(&self, page: &mut Page, history: &mut History, color: Color) {
        let replacements = self
            .selected_items(page)
            .into_iter()
            .map(|mut item| {
                let id = item.id();
                item.set_color(color);
                (id, vec![item])
            })
            .collect();
        history.replace_items(page, replacements);
    }

    /// La figure sélectionnée, si la sélection est une figure et rien d'autre.
    pub fn selected_figure(&self, page: &Page) -> Option<Figure> {
        if self.selection.len() != 1 {
            return None;
        }
        match page
            .items
            .iter()
            .find(|i| self.selection.contains(&i.id()))?
        {
            Item::Figure(f) => Some(f.clone()),
            _ => None,
        }
    }

    /// Pose une nouvelle figure au centre de la zone visible, sans déborder en haut ni à gauche
    /// de la page, et la sélectionne.
    pub fn add_figure(&mut self, page: &mut Page, history: &mut History, mut figure: Figure) {
        let center = self.viewport_center;
        figure.pos = Point2::new(
            (center.x - figure.width / 2.0).max(0.0),
            (center.y - figure.height / 2.0).max(0.0),
        );
        self.selection = HashSet::from([figure.id]);
        history.add_item(page, Item::Figure(figure));
    }

    /// Remplace une figure déjà sur la page par sa version modifiée (un seul « Annuler »).
    pub fn replace_figure(&mut self, page: &mut Page, history: &mut History, figure: Figure) {
        if page.item(figure.id).is_none() {
            return;
        }
        self.selection = HashSet::from([figure.id]);
        let id = figure.id;
        history.replace_items(page, HashMap::from([(id, vec![Item::Figure(figure)])]));
    }

    /// Colle des éléments copiés (avec de nouveaux identifiants) et les sélectionne.
    pub fn paste(&mut self, page: &mut Page, history: &mut History, items: &[Item]) {
        let shift = Similarity::translation(PASTE_OFFSET, PASTE_OFFSET);
        let pasted: Vec<Item> = items
            .iter()
            .map(|i| i.duplicated().transformed(&shift))
            .collect();
        self.selection = pasted.iter().map(Item::id).collect();
        history.add_items(page, pasted);
    }

    /// Pose une image au centre de la zone visible, sans déborder en haut ni à gauche de la page
    /// (ce qui l'agrandirait), et la sélectionne.
    pub fn add_image(
        &mut self,
        page: &mut Page,
        history: &mut History,
        asset: AssetId,
        width: f32,
        height: f32,
    ) {
        let shrink = (PLACED_IMAGE_MAX_WIDTH / width.max(1.0)).min(1.0);
        let (width, height) = (width * shrink, height * shrink);
        let center = self.viewport_center;
        let pos = Point2::new(
            (center.x - width / 2.0).max(0.0),
            (center.y - height / 2.0).max(0.0),
        );
        let image = ImageBox::new(asset, pos, width, height);
        self.selection = HashSet::from([image.id]);
        history.add_item(page, Item::Image(image));
    }

    /// Pose un texte collé depuis une autre application au centre de la zone visible, et le
    /// sélectionne.
    pub fn paste_text(
        &mut self,
        ctx: &egui::Context,
        page: &mut Page,
        history: &mut History,
        text: &str,
        font_size: f32,
        color: Color,
    ) {
        let text = wrap_lines(text.trim(), font_size);
        if text.is_empty() {
            return;
        }
        let font = FontId::proportional(font_size.max(1.0));
        let galley = ctx.fonts_mut(|f| f.layout(text.clone(), font, Color32::BLACK, f32::INFINITY));
        let mut item = TextBox::new(self.viewport_center, text, font_size, color);
        item.width = galley.size().x;
        item.height = galley.size().y;
        self.selection = HashSet::from([item.id]);
        history.add_item(page, Item::Text(item));
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        page: &mut Page,
        history: &mut History,
        tools: &mut ToolSettings,
        backdrop: &Backdrop,
        images: &ImageTextures,
    ) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let origin = rect.min;
        self.last_rect = rect;
        self.sheet = self.paper_area(page, backdrop, false);
        self.base_sheet = self.paper_area(page, backdrop, false);
        if !self.centered {
            self.center_page(rect, backdrop);
        }

        self.navigate(ui, &response, origin);
        self.viewport_center = self.view.to_page(origin, rect.center());

        let mut cx = Cx {
            page,
            history,
            tools,
            painter: &painter,
            images,
        };
        if cx.tools.tool != self.last_tool {
            self.last_tool = cx.tools.tool;
            self.commit_text(&mut cx);
            self.gesture = Gesture::None;
            self.selection.clear();
        }
        self.capture(ui, &response, rect, &mut cx);
        self.edge_scroll(ui, rect, &mut cx);
        self.detect_hold();
        self.paint(ui, &response, rect, &cx, backdrop);
        self.text_editor(ui, origin, &mut cx);
        self.symbol_editor(ui, rect, &mut cx);

        if !matches!(self.gesture, Gesture::None) {
            ui.ctx().request_repaint();
        }
        if matches!(self.gesture, Gesture::Pan { .. }) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(match cx.tools.tool {
                Tool::Text => egui::CursorIcon::Text,
                Tool::Lasso | Tool::Instruments => egui::CursorIcon::Default,
                Tool::EraserStroke | Tool::EraserArea => egui::CursorIcon::None,
                _ => egui::CursorIcon::Crosshair,
            });
        }
    }

    /// Centre la page horizontalement, en haut de la zone, au plus 840 pixels de large.
    fn center_page(&mut self, rect: Rect, backdrop: &Backdrop) {
        let width = backdrop
            .image
            .map_or(PAGE_WIDTH, |(_, size)| size.x.max(1.0));
        let zoom = ((rect.width() - 48.0).min(PAGE_MAX_PX) / width).clamp(MIN_ZOOM, 1.0);
        self.view.zoom = zoom;
        self.view.offset = Vec2::new(
            width / 2.0 - rect.width() / (2.0 * zoom),
            -TOP_MARGIN / zoom,
        );
        self.centered = true;
    }

    /// Papier sous le contenu : la page A4 (ou l'image de fond), agrandie au contenu comme à
    /// l'export. Les rectangles englobants viennent du cache de rendu.
    fn paper_area(&self, page: &Page, backdrop: &Backdrop, infinite: bool) -> Rect2 {
        let (width, height) = backdrop
            .image
            .map_or((PAGE_WIDTH, PAGE_HEIGHT), |(_, size)| (size.x, size.y));
        let base = Rect2 {
            min: Point2::new(0.0, 0.0),
            max: Point2::new(width, height),
        };
        // Feuille A4 fixe : le papier ne grandit pas avec le contenu.
        if !infinite {
            return base;
        }
        let content = page
            .items
            .iter()
            .filter_map(|item| self.render_cache.bounds(item))
            .reduce(Rect2::union);
        paper_rect(base, content)
    }

    /// Fait défiler la page quand on écrit près d'un bord : la vitesse croît avec la proximité du
    /// bord (le rythme reste celui de la main) et s'arrête dès que le stylet s'éloigne ou se lève.
    fn edge_scroll(&mut self, ui: &egui::Ui, rect: Rect, cx: &mut Cx<'_>) {
        let level = cx.tools.input.edge_scroll;
        let drawing = matches!(self.gesture, Gesture::Draw { .. });
        let Some((pos, pressure)) = self.pen_screen.filter(|_| drawing && level > 0) else {
            self.edge_since = None;
            if !drawing {
                self.pen_screen = None;
            }
            return;
        };
        let zone =
            (rect.width().min(rect.height()) * 0.08).clamp(EDGE_ZONE_MIN_PX, EDGE_ZONE_MAX_PX);
        // Profondeur dans la zone, de 0 (limite) à 1 (au bord ou au-delà), avec le sens.
        let depth = |value: f32, min: f32, max: f32| -> f32 {
            if value < min + zone {
                -((min + zone - value) / zone).clamp(0.0, 1.0)
            } else if value > max - zone {
                ((value - (max - zone)) / zone).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        let dir = Vec2::new(
            depth(pos.x, rect.left(), rect.right()),
            depth(pos.y, rect.top(), rect.bottom()),
        );
        if dir == Vec2::ZERO {
            self.edge_since = None;
            return;
        }
        let since = *self.edge_since.get_or_insert_with(Instant::now);
        if since.elapsed() < EDGE_DWELL {
            return;
        }
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let top_speed = EDGE_SPEEDS[usize::from(level.clamp(1, 3)) - 1];
        // Courbe douce : très lent à l'entrée de la zone, pleine vitesse seulement au bord.
        let step = |d: f32| d.signum() * d.abs().powi(2) * top_speed * dt / self.view.zoom;
        let before = self.view.offset;
        let mut next = before + Vec2::new(step(dir.x), step(dir.y));
        // On ne s'éloigne pas de la feuille de plus d'une marge ; la page infinie reste libre vers le bas.
        let margin = EDGE_OVERSCROLL_PX / self.view.zoom;
        let view_size = rect.size() / self.view.zoom;
        let lo = Vec2::new(self.sheet.min.x - margin, self.sheet.min.y - margin);
        let hi = Vec2::new(
            self.sheet.max.x + margin - view_size.x,
            if cx.tools.infinite_page {
                f32::INFINITY
            } else {
                self.sheet.max.y + margin - view_size.y
            },
        );
        for axis in 0..2 {
            let (old, new) = (before[axis], &mut next[axis]);
            if *new > old {
                *new = new.min(hi[axis].max(old));
            } else {
                *new = new.max(lo[axis].min(old));
            }
        }
        if next == before {
            return;
        }
        self.view.offset = next;
        // Le stylet n'a pas bougé à l'écran, mais la page, si : le trait continue sous la pointe.
        let origin = rect.min;
        self.on_move(pos, pressure, origin, cx);
    }

    /// Reconnaît la forme d'un trait quand le stylet reste immobile, trait posé.
    fn detect_hold(&mut self) {
        let Gesture::Draw {
            stroke,
            lock,
            last_move,
            snapped,
            ..
        } = &mut self.gesture
        else {
            return;
        };
        if snapped.is_some() || lock.is_some() || last_move.elapsed() < HOLD_DELAY {
            return;
        }
        // Un maintien est une demande explicite : on accepte aussi le simple lissage.
        *snapped = recognize_stroke(stroke, true);
        match snapped {
            Some(shape) => self.notice = Some((shape.kind, Instant::now())),
            // Rien de reconnaissable : on réessaiera après un nouveau délai d'immobilité.
            None => *last_move = Instant::now(),
        }
    }

    /// Zoom (Ctrl + molette ou pavé tactile) et défilement (molette). Les doigts et les boutons
    /// sont traités par `capture`.
    fn navigate(&mut self, ui: &egui::Ui, response: &egui::Response, origin: Pos2) {
        // egui tire aussi un zoom de deux doigts : il s'ajouterait à celui de `touch`.
        if response.hovered() && !ui.input(|i| i.any_touches()) {
            let (zoom_delta, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            if (zoom_delta - 1.0).abs() > f32::EPSILON {
                if let Some(cursor) = response.hover_pos() {
                    let before = self.view.to_page(origin, cursor);
                    self.view.zoom = (self.view.zoom * zoom_delta).clamp(MIN_ZOOM, MAX_ZOOM);
                    let after = self.view.to_page(origin, cursor);
                    self.view.offset += Vec2::new(before.x - after.x, before.y - after.y);
                }
            } else if scroll != Vec2::ZERO {
                self.view.offset -= scroll / self.view.zoom;
            }
        }
    }

    // ---- Entrées ------------------------------------------------------------------------

    /// Transforme les événements pointeur/tactile en gestes. Le tactile transporte la pression
    /// du stylet ; la souris utilise une pression constante.
    fn capture(&mut self, ui: &egui::Ui, response: &egui::Response, rect: Rect, cx: &mut Cx<'_>) {
        let (events, any_touches) = ui.input(|i| (i.events.clone(), i.any_touches()));
        let touched = events
            .iter()
            .any(|e| matches!(e, egui::Event::Touch { .. }));
        // Un relâchement perdu (changement d'écran ou de fenêtre) ne doit pas rester en mémoire.
        if !touched && !any_touches {
            self.forget_touches();
        }
        // egui-winit imite la souris avec le premier contact : ces événements sont des doublons.
        let emulated = touched || !self.touching.is_empty();
        for event in events {
            match event {
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    ..
                } if !emulated && response.contains_pointer() => {
                    let action = match button {
                        egui::PointerButton::Primary => None,
                        egui::PointerButton::Secondary => Some(cx.tools.input.first_button),
                        egui::PointerButton::Middle => Some(cx.tools.input.second_button),
                        _ => continue,
                    };
                    if action == Some(PenAction::Nothing) || self.gesture.source().is_some() {
                        continue;
                    }
                    if action == Some(PenAction::Undo) {
                        self.undo_from_button(cx);
                        continue;
                    }
                    self.mouse_button = button;
                    self.handle(Event::Down(Source::Mouse, pos, 0.5, action), rect.min, cx);
                }
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    ..
                } if !emulated && button == self.mouse_button => {
                    self.handle(Event::Up(Source::Mouse, pos), rect.min, cx);
                }
                egui::Event::PointerMoved(pos) if !emulated => {
                    self.handle(Event::Move(Source::Mouse, pos, 0.5), rect.min, cx);
                }
                egui::Event::Touch {
                    id,
                    phase,
                    pos,
                    force,
                    ..
                } => {
                    let pressure = force.map_or(0.5, |f| f.clamp(0.0, 1.0));
                    match phase {
                        egui::TouchPhase::Start => {
                            self.touching.insert(id.0);
                            // Pas sous le dock, la bulle ou la barre de sélection posés sur la page.
                            if rect.contains(pos)
                                && ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
                            {
                                self.touch_down(id.0, pos, pressure, rect.min, cx);
                            }
                        }
                        egui::TouchPhase::Move => {
                            self.touch_move(id.0, pos, pressure, rect.min, cx);
                        }
                        egui::TouchPhase::End | egui::TouchPhase::Cancel => {
                            self.touching.remove(&id.0);
                            if !self.fingers.up(id.0) {
                                self.handle(Event::Up(Source::Touch(id.0), pos), rect.min, cx);
                            }
                            if self.finger_stroke.is_some_and(|f| f.id == id.0) {
                                self.finger_stroke = None;
                            }
                        }
                    }
                }
                egui::Event::WindowFocused(false) => self.forget_touches(),
                _ => {}
            }
        }
        // Boutons du stylet réglés sur « Annuler » : un appui suffit, même en survol.
        let (first, second) = pen::take_presses();
        let input = cx.tools.input;
        if (first && input.first_button == PenAction::Undo)
            || (second && input.second_button == PenAction::Undo)
        {
            self.undo_from_button(cx);
        }
    }

    fn undo_from_button(&mut self, cx: &mut Cx<'_>) {
        if matches!(self.gesture, Gesture::None) {
            cx.history.undo(cx.page);
        }
    }

    fn forget_touches(&mut self) {
        self.touching.clear();
        self.fingers.clear();
        self.finger_stroke = None;
    }

    fn touch_down(&mut self, id: u64, pos: Pos2, pressure: f32, origin: Pos2, cx: &mut Cx<'_>) {
        let source = Source::Touch(id);
        if let Some(buttons) = pen::contact(id) {
            // Le stylet passe devant les doigts : la main posée avant lui ne compte plus.
            self.end_finger_stroke(cx);
            self.fingers.clear();
            let input = cx.tools.input;
            let action = if buttons.eraser {
                Some(PenAction::Eraser)
            } else if buttons.first {
                Some(input.first_button)
            } else if buttons.second {
                Some(input.second_button)
            } else {
                None
            };
            // « Rien » : le bouton ne change pas l'outil. « Annuler » : appliqué à l'appui.
            match action {
                Some(PenAction::Undo) => {}
                Some(PenAction::Nothing) => {
                    self.handle(Event::Down(source, pos, pressure, None), origin, cx);
                }
                _ => self.handle(Event::Down(source, pos, pressure, action), origin, cx),
            }
            return;
        }
        // Un doigt pendant que le stylet travaille : ignoré.
        if matches!(self.gesture.source(), Some(Source::Touch(other)) if pen::contact(other).is_some())
        {
            return;
        }
        let at = (pos.x, pos.y);
        if let Some(first) = self.finger_stroke {
            // Second doigt : on passe au zoom, avec les deux.
            self.end_finger_stroke(cx);
            self.fingers.down(first.id, (first.pos.x, first.pos.y));
            self.fingers.down(id, at);
        } else if !self.fingers.is_empty()
            || (cx.tools.input.finger_pans() && !self.finger_grabs(pos, origin, cx))
        {
            self.fingers.down(id, at);
        } else {
            self.handle(Event::Down(source, pos, pressure, None), origin, cx);
            if self.gesture.source() == Some(source) {
                self.finger_stroke = Some(FingerStroke {
                    id,
                    pos,
                    since: Instant::now(),
                });
            }
        }
    }

    fn touch_move(&mut self, id: u64, pos: Pos2, pressure: f32, origin: Pos2, cx: &mut Cx<'_>) {
        if let Some(motion) = self.fingers.moved(id, (pos.x, pos.y)) {
            let from = Pos2::new(motion.from.0, motion.from.1);
            let to = Pos2::new(motion.to.0, motion.to.1);
            let anchor = self.view.to_page(origin, from);
            self.view.zoom = (self.view.zoom * motion.zoom).clamp(MIN_ZOOM, MAX_ZOOM);
            self.view.offset = Vec2::new(anchor.x, anchor.y) - (to - origin) / self.view.zoom;
            return;
        }
        if let Some(finger) = self.finger_stroke.as_mut().filter(|f| f.id == id) {
            finger.pos = pos;
        }
        self.handle(Event::Move(Source::Touch(id), pos, pressure), origin, cx);
    }

    /// Termine le geste d'un doigt quand un autre contact le remplace : un début de trait est
    /// abandonné, un trait déjà écrit est gardé.
    fn end_finger_stroke(&mut self, cx: &mut Cx<'_>) {
        let Some(finger) = self.finger_stroke.take() else {
            return;
        };
        if self.gesture.source() != Some(Source::Touch(finger.id)) {
            return;
        }
        if finger.since.elapsed() < SECOND_FINGER_DELAY {
            self.gesture = Gesture::None;
        } else {
            self.on_up(cx);
        }
    }

    /// Quand le doigt déplace la page, il peut quand même saisir un instrument ou la sélection.
    fn finger_grabs(&self, pos: Pos2, origin: Pos2, cx: &Cx<'_>) -> bool {
        let p = self.view.to_page(origin, pos);
        match cx.tools.tool {
            Tool::Instruments => {
                let on_handle = self
                    .active_instrument
                    .and_then(|i| self.instruments.get(i))
                    .is_some_and(|instrument| {
                        instrument.handles().into_iter().any(|(_, at)| {
                            pos.distance(self.view.to_screen(origin, at)) <= HANDLE_RADIUS
                        })
                    });
                on_handle || self.instruments.iter().any(|i| i.contains(p))
            }
            Tool::Lasso => self
                .selection_bounds(cx.page, None)
                .is_some_and(|b| b.expand(ROTATE_HANDLE_OFFSET / self.view.zoom).contains(p)),
            _ => false,
        }
    }

    fn handle(&mut self, event: Event, origin: Pos2, cx: &mut Cx<'_>) {
        match event {
            Event::Down(source, pos, pressure, action) => {
                if let Some(active) = self.gesture.source() {
                    // Une souris émulée par le tactile peut avoir démarré le geste juste avant :
                    // le tactile, plus riche (pression), prend le relais.
                    if active == Source::Mouse && source != Source::Mouse {
                        self.gesture = Gesture::None;
                    } else {
                        return;
                    }
                }
                self.on_down(source, pos, pressure, action, origin, cx);
                self.pen_screen = Some((pos, pressure));
            }
            Event::Move(source, pos, pressure) => {
                if self.gesture.source() == Some(source) {
                    self.on_move(pos, pressure, origin, cx);
                    self.pen_screen = Some((pos, pressure));
                }
            }
            Event::Up(source, pos) => {
                if self.gesture.source() == Some(source) {
                    self.on_move(pos, 0.5, origin, cx);
                    self.on_up(cx);
                }
            }
        }
    }

    fn on_down(
        &mut self,
        source: Source,
        pos: Pos2,
        pressure: f32,
        action: Option<PenAction>,
        origin: Pos2,
        cx: &mut Cx<'_>,
    ) {
        if action == Some(PenAction::Pan) {
            self.gesture = Gesture::Pan { last: pos, source };
            return;
        }
        // Toucher la page valide un texte en cours de saisie.
        let typing_symbol = self.symbol_edit.is_some();
        self.commit_text(cx);
        let p = self.view.to_page(origin, pos);
        match action {
            Some(PenAction::Eraser) => {
                self.start_eraser(cx.tools.eraser, source, p);
                self.on_move(pos, pressure, origin, cx);
                return;
            }
            Some(PenAction::Lasso) => {
                self.lasso_down(source, pos, origin, cx);
                return;
            }
            _ => {}
        }
        // En mode A4, on n'écrit pas sur le bureau, hors de la feuille.
        if !cx.tools.infinite_page
            && matches!(
                cx.tools.tool,
                Tool::Pen | Tool::Highlighter | Tool::Text | Tool::Grafcet
            )
        {
            let sheet = self.base_sheet;
            if p.x < sheet.min.x || p.x > sheet.max.x || p.y < sheet.min.y || p.y > sheet.max.y {
                return;
            }
        }
        match cx.tools.tool {
            Tool::Pen | Tool::Highlighter => {
                self.selection.clear();
                if let Some(brush) = cx.tools.brush() {
                    // Un trait qui commence au contact d'un instrument suit son bord.
                    let lock = snap(&self.instruments, p, SNAP_PX / self.view.zoom);
                    let mut stroke = Stroke::new(brush);
                    stroke.push(StrokePoint {
                        pos: lock.map_or(p, |edge| edge.project(p)),
                        pressure,
                        tilt: None,
                    });
                    let target = self.symbol_at(cx.page, p, true).map(|g| g.id);
                    let tap = (typing_symbol || target.is_some()).then(|| Tap {
                        target,
                        start: pos,
                        since: Instant::now(),
                    });
                    self.gesture = Gesture::Draw {
                        stroke,
                        lock,
                        anchor: p,
                        last_move: Instant::now(),
                        snapped: None,
                        tap,
                        source,
                    };
                }
            }
            Tool::EraserStroke | Tool::EraserArea => {
                self.start_eraser(cx.tools.tool, source, p);
                self.on_move(pos, pressure, origin, cx);
            }
            Tool::Lasso => self.lasso_down(source, pos, origin, cx),
            Tool::Instruments => self.instrument_down(source, pos, origin),
            Tool::Text => {
                self.selection.clear();
                self.text_down(p, cx);
            }
            Tool::Grafcet => {
                self.selection.clear();
                self.grafcet_down(source, p, typing_symbol, cx);
            }
            Tool::Pipette => {
                let reach = 4.0 / self.view.zoom;
                let picked = cx
                    .page
                    .items
                    .iter()
                    .rev()
                    .filter(|i| i.hit(p, reach))
                    .find_map(Item::color);
                if let Some(color) = picked {
                    cx.tools.color = color;
                    cx.tools.tool = cx.tools.previous;
                }
            }
        }
    }

    /// Commence à gommer, par traits entiers ou par zone selon `eraser`.
    fn start_eraser(&mut self, eraser: Tool, source: Source, last: Point2) {
        self.selection.clear();
        self.gesture = if eraser == Tool::EraserArea {
            Gesture::EraseArea {
                pieces: HashMap::new(),
                last,
                source,
            }
        } else {
            Gesture::EraseStroke {
                hits: HashSet::new(),
                last,
                source,
            }
        };
    }

    fn instrument_down(&mut self, source: Source, pos: Pos2, origin: Pos2) {
        let view = self.view;
        let p = view.to_page(origin, pos);
        if let Some(index) = self.active_instrument {
            let handle = self.instruments.get(index).and_then(|instrument| {
                instrument
                    .handles()
                    .into_iter()
                    .find(|(_, at)| pos.distance(view.to_screen(origin, *at)) <= HANDLE_RADIUS)
                    .map(|(handle, _)| handle)
            });
            if let Some(handle) = handle {
                self.gesture = Gesture::Instrument {
                    index,
                    op: InstrumentOp::Handle(handle),
                    source,
                };
                return;
            }
        }
        match self.instruments.iter().rposition(|i| i.contains(p)) {
            Some(i) => {
                // L'instrument saisi passe au premier plan.
                let instrument = self.instruments.remove(i);
                self.instruments.push(instrument);
                let top = self.instruments.len() - 1;
                self.active_instrument = Some(top);
                self.gesture = Gesture::Instrument {
                    index: top,
                    op: InstrumentOp::Move { last: p },
                    source,
                };
            }
            None => self.active_instrument = None,
        }
    }

    fn lasso_down(&mut self, source: Source, pos: Pos2, origin: Pos2, cx: &mut Cx<'_>) {
        let view = self.view;
        let p = view.to_page(origin, pos);
        if let Some(bounds) = self.selection_bounds(cx.page, None) {
            let corners = corners_of(bounds);
            let center = bounds.center();
            let rotate_handle = view.to_screen(origin, Point2::new(center.x, bounds.min.y))
                - Vec2::new(0.0, ROTATE_HANDLE_OFFSET);
            let op = if pos.distance(rotate_handle) <= HANDLE_RADIUS {
                Some(TransformOp::Rotate {
                    pivot: center,
                    start_angle: (p.y - center.y).atan2(p.x - center.x),
                })
            } else if let Some(i) = corners
                .iter()
                .position(|c| pos.distance(view.to_screen(origin, *c)) <= HANDLE_RADIUS)
            {
                let pivot = corners[(i + 2) % 4];
                Some(TransformOp::Scale {
                    pivot,
                    start_dist: p.distance(pivot).max(1e-3),
                })
            } else if bounds.contains(p) {
                Some(TransformOp::Move { start: p })
            } else {
                None
            };
            if let Some(op) = op {
                self.gesture = Gesture::Transform {
                    op,
                    current: Similarity::identity(),
                    source,
                };
                return;
            }
        }
        self.selection.clear();
        self.gesture = Gesture::Lasso {
            points: vec![p],
            source,
        };
    }

    /// Symbole à texte que désigne un toucher en `p` ; avec `links`, une liaison désigne sa
    /// transition.
    fn symbol_at(&self, page: &Page, p: Point2, links: bool) -> Option<GrafcetSymbol> {
        let reach = TAP_REACH_PX / self.view.zoom;
        grafcet::tap_target(&page.items, p, reach, links).cloned()
    }

    /// Ouvre la saisie du symbole `id`.
    fn edit_symbol(&mut self, page: &Page, id: Uuid) {
        if let Some(Item::Grafcet(symbol)) = page.item(id) {
            self.symbol_edit = Some(SymbolEdit::new(symbol.clone()));
        }
    }

    fn grafcet_down(&mut self, source: Source, p: Point2, typing: bool, cx: &mut Cx<'_>) {
        let kind = cx.tools.grafcet;
        if !kind.is_point() {
            // Toucher ou glisser : on le saura au relâchement.
            self.gesture = Gesture::GrafcetLine {
                kind,
                from: p,
                to: p,
                source,
            };
            return;
        }
        if let Some(existing) = self.symbol_at(cx.page, p, false) {
            self.symbol_edit = Some(SymbolEdit::new(existing));
            return;
        }
        // Le clic qui valide une saisie ne pose pas un nouveau symbole.
        if typing {
            return;
        }
        let mut symbols = grafcet::place(kind, p, &cx.page.items, cx.tools.color);
        for symbol in &mut symbols {
            measure_symbol(cx.painter, symbol);
        }
        // Réceptivité, action et renvoi se saisissent aussitôt ; une étape est déjà numérotée.
        let typed = symbols.last().filter(|s| !s.kind.is_step()).cloned();
        cx.history
            .add_items(cx.page, symbols.into_iter().map(Item::Grafcet).collect());
        self.symbol_edit = typed.map(SymbolEdit::new);
    }

    /// Fin d'un geste avec un outil de tracé du grafcet.
    fn grafcet_up(&mut self, kind: GrafcetKind, from: Point2, to: Point2, cx: &mut Cx<'_>) {
        let bar = matches!(kind, GrafcetKind::Or | GrafcetKind::And);
        let tapped = from.distance(to) * self.view.zoom <= TAP_SLOP_PX;
        let build = if tapped {
            let build = grafcet::bar_tap(kind, from, &cx.page.items, cx.tools.color);
            if build.is_none() && !bar {
                self.symbol_edit = self.symbol_at(cx.page, from, false).map(SymbolEdit::new);
            }
            build
        } else {
            grafcet::bar_drag(kind, from, to, &cx.page.items, cx.tools.color)
        };
        let Some(mut build) = build else {
            return;
        };
        for symbol in build.add.iter_mut().chain(&mut build.replace) {
            measure_symbol(cx.painter, symbol);
        }
        // Un seul « Annuler » retire toute la construction : les ajouts suivent le dernier
        // symbole remplacé.
        let added = build.add.into_iter().map(Item::Grafcet);
        if build.replace.is_empty() {
            cx.history.add_items(cx.page, added.collect());
        } else {
            let mut replacements: HashMap<Uuid, Vec<Item>> = build
                .replace
                .into_iter()
                .map(|g| (g.id, vec![Item::Grafcet(g)]))
                .collect();
            if let Some(list) = replacements.values_mut().next() {
                list.extend(added);
            }
            cx.history.replace_items(cx.page, replacements);
        }
    }

    fn text_down(&mut self, p: Point2, cx: &mut Cx<'_>) {
        let reach = 2.0 / self.view.zoom;
        let existing = cx.page.items.iter().rev().find_map(|item| match item {
            Item::Text(t) if item.hit(p, reach) => Some(t.clone()),
            _ => None,
        });
        self.text_edit = Some(match existing {
            Some(t) => TextEdit {
                id: Some(t.id),
                pos: t.pos,
                text: t.text,
                font_size: t.font_size,
                color: t.color,
                angle: t.angle,
                fresh: true,
            },
            None => TextEdit {
                id: None,
                pos: p,
                text: String::new(),
                font_size: cx.tools.text_size,
                color: cx.tools.color,
                angle: 0.0,
                fresh: true,
            },
        });
    }

    fn on_move(&mut self, pos: Pos2, pressure: f32, origin: Pos2, cx: &mut Cx<'_>) {
        let view = self.view;
        let p = view.to_page(origin, pos);
        let radius = cx.tools.eraser_size * 0.5;
        match &mut self.gesture {
            Gesture::None => {}
            Gesture::Pan { last, .. } => {
                self.view.offset -= (pos - *last) / view.zoom;
                *last = pos;
            }
            Gesture::Draw {
                stroke,
                lock,
                anchor,
                last_move,
                snapped,
                tap,
                ..
            } => {
                if tap.is_some_and(|t| t.start.distance(pos) > TAP_SLOP_PX) {
                    *tap = None;
                }
                // Une forme déjà reconnue pendant le maintien fige le trait jusqu'au relâchement.
                // Une droite reste ajustable : son extrémité suit le stylet, calée tous les 15°.
                if let Some(shape) = snapped {
                    if shape.kind == ShapeKind::Line {
                        if let Some(first) = shape.stroke.points.first().copied() {
                            let end = snap_angle(first.pos, p);
                            shape.stroke.points = vec![
                                first,
                                StrokePoint {
                                    pos: end,
                                    ..first
                                },
                            ];
                        }
                    }
                    return;
                }
                if anchor.distance(p) > HOLD_SLOP_PX / view.zoom {
                    *anchor = p;
                    *last_move = Instant::now();
                }
                let previous = stroke.points.last().map(|last| last.pos);
                let next = match lock {
                    Some(edge) => edge.extend(previous, p),
                    None => vec![p],
                };
                for q in next {
                    // Ignore les points quasi identiques pour garder des tracés légers.
                    if stroke
                        .points
                        .last()
                        .is_some_and(|last| last.pos.distance(q) < 0.5 / view.zoom)
                    {
                        continue;
                    }
                    stroke.push(StrokePoint {
                        pos: q,
                        pressure,
                        tilt: None,
                    });
                }
            }
            Gesture::Instrument { index, op, .. } => {
                if let Some(instrument) = self.instruments.get_mut(*index) {
                    match op {
                        InstrumentOp::Move { last } => {
                            instrument.translate(p.x - last.x, p.y - last.y);
                            *last = p;
                        }
                        InstrumentOp::Handle(handle) => instrument.drag_handle(*handle, p),
                    }
                }
            }
            Gesture::EraseStroke { hits, last, .. } => {
                for q in sweep(*last, p, radius * 0.5) {
                    for item in &cx.page.items {
                        // Gommer une annotation ne doit pas emporter l'image en dessous : une image
                        // se supprime en la sélectionnant.
                        if matches!(item, Item::Image(_)) {
                            continue;
                        }
                        // Rejet rapide par le rectangle englobant, avant le test précis.
                        let near = self
                            .render_cache
                            .bounds(item)
                            .map_or(true, |b| b.expand(radius).contains(q));
                        if near && item.hit(q, radius) {
                            hits.insert(item.id());
                        }
                    }
                }
                *last = p;
            }
            Gesture::EraseArea { pieces, last, .. } => {
                for q in sweep(*last, p, radius * 0.5) {
                    erase_area_at(cx.page, &self.render_cache, pieces, q, radius);
                }
                *last = p;
            }
            Gesture::GrafcetLine { to, .. } => *to = p,
            Gesture::Lasso { points, .. } => {
                if points
                    .last()
                    .map_or(true, |l| l.distance(p) >= 2.0 / view.zoom)
                {
                    points.push(p);
                }
            }
            Gesture::Transform { op, current, .. } => {
                *current = match *op {
                    TransformOp::Move { start } => {
                        Similarity::translation(p.x - start.x, p.y - start.y)
                    }
                    TransformOp::Scale { pivot, start_dist } => Similarity::scaling(
                        pivot,
                        (p.distance(pivot) / start_dist).clamp(0.05, 50.0),
                    ),
                    TransformOp::Rotate { pivot, start_angle } => Similarity::rotation(
                        pivot,
                        (p.y - pivot.y).atan2(p.x - pivot.x) - start_angle,
                    ),
                };
            }
        }
    }

    fn on_up(&mut self, cx: &mut Cx<'_>) {
        match std::mem::replace(&mut self.gesture, Gesture::None) {
            Gesture::None | Gesture::Pan { .. } | Gesture::Instrument { .. } => {}
            Gesture::GrafcetLine { kind, from, to, .. } => self.grafcet_up(kind, from, to, cx),
            Gesture::Draw {
                stroke,
                lock,
                snapped,
                tap,
                ..
            } => {
                if let Some(tap) = tap.filter(|t| t.since.elapsed() <= TAP_TIME) {
                    if let Some(id) = tap.target {
                        self.edit_symbol(cx.page, id);
                    }
                    return;
                }
                // Avec « formes automatiques », chaque trait est reconnu au relâchement ; sinon
                // seulement celui qu'un maintien a déjà reconnu. Le trait d'origine est ajouté
                // d'abord, la correction ensuite : un seul « Annuler » le retrouve.
                let corrected = snapped.or_else(|| {
                    (cx.tools.shape_recognition && lock.is_none())
                        .then(|| recognize_stroke(&stroke, false))
                        .flatten()
                });
                let id = stroke.id;
                cx.history.add_item(cx.page, Item::Stroke(stroke));
                if let Some(shape) = corrected {
                    self.notice = Some((shape.kind, Instant::now()));
                    cx.history.replace_items(
                        cx.page,
                        HashMap::from([(id, vec![Item::Stroke(shape.stroke)])]),
                    );
                }
            }
            Gesture::EraseStroke { hits, .. } => {
                let ids: Vec<Uuid> = hits.into_iter().collect();
                cx.history.remove_items(cx.page, &ids);
            }
            Gesture::EraseArea { pieces, .. } => {
                let replacements = pieces
                    .into_iter()
                    .map(|(id, strokes)| (id, strokes.into_iter().map(Item::Stroke).collect()))
                    .collect();
                cx.history.replace_items(cx.page, replacements);
            }
            Gesture::Lasso { points, .. } => {
                self.selection = cx
                    .page
                    .items
                    .iter()
                    .filter(|i| i.inside_polygon(&points))
                    .map(Item::id)
                    .collect();
                // Un clic sur une image, une figure ou un symbole de grafcet le sélectionne : les
                // entourer serait pénible.
                if let (true, Some(start)) = (self.selection.is_empty(), points.first()) {
                    let touched = cx.page.items.iter().rev().find(|i| match i {
                        Item::Image(_) | Item::Grafcet(_) => i.hit(*start, 0.0),
                        // Une figure se prend n'importe où dans son cadre.
                        Item::Figure(f) => f.contains(*start),
                        _ => false,
                    });
                    self.selection.extend(touched.map(Item::id));
                }
            }
            Gesture::Transform { current, .. } => {
                if current == Similarity::identity() {
                    return;
                }
                let replacements = self
                    .selected_items(cx.page)
                    .into_iter()
                    .map(|item| (item.id(), vec![item.transformed(&current)]))
                    .collect();
                cx.history.replace_items(cx.page, replacements);
            }
        }
    }

    // ---- Texte --------------------------------------------------------------------------

    /// Valide la saisie en cours : texte nouveau, modifié ou supprimé s'il est vide, ou symbole de
    /// grafcet.
    fn commit_text(&mut self, cx: &mut Cx<'_>) {
        if let Some(edit) = self.symbol_edit.take() {
            commit_symbol(edit, cx);
        }
        let Some(edit) = self.text_edit.take() else {
            return;
        };
        let empty = edit.text.trim().is_empty();
        match (edit.id, empty) {
            (None, true) => {}
            (Some(id), true) => cx.history.remove_items(cx.page, &[id]),
            (id, false) => {
                let galley = cx.painter.layout(
                    edit.text.clone(),
                    FontId::proportional(edit.font_size.max(1.0)),
                    Color32::BLACK,
                    f32::INFINITY,
                );
                let size = galley.size();
                let mut text = TextBox::new(edit.pos, edit.text, edit.font_size, edit.color);
                text.angle = edit.angle;
                text.width = size.x;
                text.height = size.y;
                match id {
                    Some(id) => {
                        text.id = id;
                        let unchanged = cx.page.item(id) == Some(&Item::Text(text.clone()));
                        if !unchanged {
                            cx.history.replace_items(
                                cx.page,
                                HashMap::from([(id, vec![Item::Text(text)])]),
                            );
                        }
                    }
                    None => cx.history.add_item(cx.page, Item::Text(text)),
                }
            }
        }
    }

    fn text_editor(&mut self, ui: &egui::Ui, origin: Pos2, cx: &mut Cx<'_>) {
        let view = self.view;
        let Some(edit) = self.text_edit.as_mut() else {
            return;
        };
        let screen = view.to_screen(origin, edit.pos);
        let font = FontId::proportional((edit.font_size * view.zoom).max(6.0));
        let color = ink(edit.color, ui.visuals().dark_mode);
        let mut finished = false;
        egui::Area::new(egui::Id::unique("calame-text-edit"))
            .fixed_pos(screen)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                let field = egui::TextEdit::multiline(&mut edit.text)
                    .desired_rows(1)
                    .desired_width(120.0)
                    .lock_focus(true);
                let response = ui.add(field.font(font).text_color(color));
                if edit.fresh {
                    response.request_focus();
                    edit.fresh = false;
                } else if response.lost_focus() {
                    finished = true;
                }
            });
        if finished {
            self.commit_text(cx);
        }
    }

    fn symbol_editor(&mut self, ui: &egui::Ui, rect: Rect, cx: &mut Cx<'_>) {
        let view = self.view;
        let Some(edit) = self.symbol_edit.as_mut() else {
            return;
        };
        // Symbole disparu (annulation, changement de page) : plus rien à saisir.
        if cx.page.item(edit.symbol.id).is_none() {
            self.symbol_edit = None;
            return;
        }
        let mut shown = edit.result();
        measure_symbol(cx.painter, &mut shown);
        let Some(bounds) = shown.bounds() else {
            return;
        };
        let anchor = Rect::from_min_max(
            view.to_screen(rect.min, bounds.min),
            view.to_screen(rect.min, bounds.max),
        );
        let mut variables: Vec<String> = Vec::new();
        for item in &cx.page.items {
            let Item::Grafcet(g) = item else {
                continue;
            };
            let expression = match g.kind {
                GrafcetKind::Transition => g.text.clone(),
                GrafcetKind::Action => ActionText::parse(&g.text).condition,
                _ => continue,
            };
            for name in formula::variables(&expression) {
                if !variables.contains(&name) {
                    variables.push(name);
                }
            }
        }
        let opening = edit.fields.fresh;
        let (outcome, panel) =
            grafcet_editor::show(ui.ctx(), &mut edit.fields, anchor, rect, &variables);
        // Un appui hors du panneau (barre d'outils, sommaire) valide la saisie.
        let outside = !opening
            && ui.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| !panel.contains(p))
            });
        match outcome {
            Outcome::Delete => {
                let id = edit.symbol.id;
                self.symbol_edit = None;
                cx.history.remove_items(cx.page, &[id]);
            }
            Outcome::Done => self.commit_text(cx),
            Outcome::Open if outside => self.commit_text(cx),
            Outcome::Open => {}
        }
    }

    // ---- Rendu --------------------------------------------------------------------------

    fn selection_bounds(&self, page: &Page, transform: Option<Similarity>) -> Option<Rect2> {
        page.items
            .iter()
            .filter(|i| self.selection.contains(&i.id()))
            .filter_map(|item| match transform {
                Some(t) => item.transformed(&t).bounds(),
                None => self.render_cache.bounds(item),
            })
            .reduce(Rect2::union)
    }

    fn paint(
        &self,
        ui: &egui::Ui,
        response: &egui::Response,
        rect: Rect,
        cx: &Cx<'_>,
        backdrop: &Backdrop,
    ) {
        let painter = cx.painter;
        let (view, origin) = (self.view, rect.min);
        let dark = ui.visuals().dark_mode;
        draw_desk(painter, rect, view, dark);
        draw_paper(
            painter,
            rect,
            view,
            self.paper_area(cx.page, backdrop, cx.tools.infinite_page),
            backdrop,
            dark,
        );

        let transform = match &self.gesture {
            Gesture::Transform { current, .. } => Some(*current),
            _ => None,
        };
        let editing = self.text_edit.as_ref().and_then(|e| e.id);
        // Zone de page visible : ce qui est en dehors n'est ni lissé ni dessiné.
        let visible = Rect2 {
            min: view.to_page(origin, rect.min),
            max: view.to_page(origin, rect.max),
        };
        self.render_cache.prune(cx.page);
        for item in &cx.page.items {
            let id = item.id();
            if Some(id) == editing {
                continue;
            }
            // Le symbole saisi montre en direct ce qu'on tape.
            if let Some(edit) = self.symbol_edit.as_ref().filter(|e| e.symbol.id == id) {
                let mut live = edit.result();
                measure_symbol(painter, &mut live);
                paint_grafcet(painter, &live, view, origin, 1.0, dark);
                if let Some(b) = live.bounds() {
                    painter.rect_stroke(
                        Rect::from_min_max(
                            view.to_screen(origin, b.min),
                            view.to_screen(origin, b.max),
                        )
                        .expand(6.0),
                        4.0,
                        egui::Stroke::new(2.0, theme::SAFFRON),
                        egui::StrokeKind::Outside,
                    );
                }
                continue;
            }
            if let Gesture::EraseArea { pieces, .. } = &self.gesture {
                if let Some(list) = pieces.get(&id) {
                    for s in list {
                        paint_stroke(painter, s, &s.smoothed(SMOOTHING), view, origin, 1.0, dark);
                    }
                    continue;
                }
            }
            let ghost =
                matches!(&self.gesture, Gesture::EraseStroke { hits, .. } if hits.contains(&id));
            let opacity = if ghost { 0.25 } else { 1.0 };
            let moved = transform
                .filter(|_| self.selection.contains(&id))
                .map(|t| item.transformed(&t));
            match (&moved, item) {
                // Cas courant : un trait immobile, dont le lissage est en cache.
                (None, Item::Stroke(s)) => {
                    let cached = self.render_cache.get(s);
                    if cached.bounds.is_some_and(|b| b.intersects(visible)) {
                        paint_stroke(painter, s, &cached.smoothed, view, origin, opacity, dark);
                    }
                }
                _ => {
                    let shown = moved.as_ref().unwrap_or(item);
                    if shown.bounds().map_or(true, |b| b.intersects(visible)) {
                        paint_item(painter, shown, view, origin, opacity, dark, cx.images);
                    }
                }
            }
        }

        let to_screen = |p: Point2| view.to_screen(origin, p);
        instruments_ui::paint(
            painter,
            &self.instruments,
            self.active_instrument,
            cx.tools.tool == Tool::Instruments,
            &to_screen,
            view.zoom,
        );
        // Aide à l'accrochage : un repère sur le bord où le trait s'accrocherait.
        if matches!(cx.tools.tool, Tool::Pen | Tool::Highlighter)
            && matches!(self.gesture, Gesture::None)
        {
            if let Some(hover) = response.hover_pos() {
                let p = view.to_page(origin, hover);
                if let Some(edge) = snap(&self.instruments, p, SNAP_PX / view.zoom) {
                    painter.circle_stroke(
                        to_screen(edge.project(p)),
                        6.0,
                        egui::Stroke::new(2.0, theme::SAFFRON),
                    );
                }
            }
        }

        match &self.gesture {
            Gesture::Draw {
                stroke, snapped, ..
            } => {
                let shown = snapped.as_ref().map_or(stroke, |s| &s.stroke);
                paint_stroke(painter, shown, &shown.smoothed(6), view, origin, 1.0, dark);
            }
            Gesture::Lasso { points, .. } => {
                let line: Vec<Pos2> = points.iter().map(|p| view.to_screen(origin, *p)).collect();
                painter.add(Shape::line(line, ui.visuals().selection.stroke));
            }
            _ => {}
        }
        self.paint_grafcet_preview(response, cx, view, origin, dark);
        self.paint_notice(ui, painter, rect);
        self.paint_selection(ui, painter, cx.page, transform, view, origin);
        let erasing = matches!(
            self.gesture,
            Gesture::EraseStroke { .. } | Gesture::EraseArea { .. }
        );
        if erasing || matches!(cx.tools.tool, Tool::EraserStroke | Tool::EraserArea) {
            if let Some(hover) = response.hover_pos() {
                painter.circle_stroke(
                    hover,
                    cx.tools.eraser_size * 0.5 * view.zoom,
                    egui::Stroke::new(1.5, theme::label_secondary(dark)),
                );
            }
        }
    }

    /// Aperçu pâle de ce que le prochain clic (ou le tracé en cours) ajouterait au grafcet.
    fn paint_grafcet_preview(
        &self,
        response: &egui::Response,
        cx: &Cx<'_>,
        view: View,
        origin: Pos2,
        dark: bool,
    ) {
        if cx.tools.tool != Tool::Grafcet || self.symbol_edit.is_some() {
            return;
        }
        // Les transitions encore sans réceptivité se signalent à toucher.
        for item in &cx.page.items {
            if let Item::Grafcet(g) = item {
                if g.kind == GrafcetKind::Transition && g.text.is_empty() {
                    cx.painter.text(
                        view.to_screen(origin, Point2::new(g.pos.x + 22.0 * g.scale, g.pos.y)),
                        egui::Align2::LEFT_CENTER,
                        crate::i18n::t("grafcet-empty-condition"),
                        FontId::proportional((12.0 * g.scale * view.zoom).max(1.0)),
                        theme::label_secondary(dark).gamma_multiply(0.6),
                    );
                }
            }
        }
        let (kind, color) = (cx.tools.grafcet, cx.tools.color);
        let hover = response.hover_pos().map(|h| view.to_page(origin, h));
        let symbols: Vec<GrafcetSymbol> = match &self.gesture {
            Gesture::GrafcetLine { kind, from, to, .. } => {
                grafcet::bar_drag(*kind, *from, *to, &cx.page.items, color)
                    .map_or_else(Vec::new, |b| b.add)
            }
            Gesture::None => {
                let Some(p) = hover else {
                    return;
                };
                if !kind.is_point() {
                    grafcet::bar_tap(kind, p, &cx.page.items, color)
                        .map_or_else(Vec::new, |b| b.add)
                } else if self.symbol_at(cx.page, p, false).is_some() {
                    return;
                } else {
                    grafcet::place(kind, p, &cx.page.items, color)
                }
            }
            _ => return,
        };
        for mut symbol in symbols {
            measure_symbol(cx.painter, &mut symbol);
            paint_grafcet(cx.painter, &symbol, view, origin, 0.4, dark);
        }
    }

    /// Message passager « Cercle », avec le moyen de revenir au trait d'origine.
    fn paint_notice(&self, ui: &egui::Ui, painter: &Painter, rect: Rect) {
        let Some((kind, at)) = self.notice else {
            return;
        };
        let age = at.elapsed();
        if age >= NOTICE_DURATION {
            return;
        }
        ui.ctx().request_repaint_after(NOTICE_DURATION - age);
        let text = format!(
            "{} · {}",
            crate::i18n::t(shape_label_key(kind)),
            crate::i18n::t("shape-undo-hint")
        );
        let galley = painter.layout_no_wrap(
            text,
            theme::font(13.0, theme::Weight::Medium),
            Color32::WHITE,
        );
        let size = galley.size() + Vec2::new(24.0, 16.0);
        let area = Rect::from_min_size(
            egui::pos2(rect.center().x - size.x / 2.0, rect.min.y + 16.0),
            size,
        );
        painter.rect_filled(area, 10.0, theme::INK_BUTTON.gamma_multiply(0.94));
        painter.galley(area.min + Vec2::new(12.0, 8.0), galley, Color32::WHITE);
    }

    fn paint_selection(
        &self,
        ui: &egui::Ui,
        painter: &Painter,
        page: &Page,
        transform: Option<Similarity>,
        view: View,
        origin: Pos2,
    ) {
        let Some(bounds) = self.selection_bounds(page, transform) else {
            return;
        };
        // Cadre en pointillés d'accent, poignées carrées blanches de 9 pixels.
        let accent = theme::accent(ui.visuals().dark_mode);
        let stroke = egui::Stroke::new(1.5, accent);
        let min = view.to_screen(origin, bounds.min);
        let max = view.to_screen(origin, bounds.max);
        let frame = Rect::from_min_max(min, max);
        painter.rect_filled(
            frame,
            6.0,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 10),
        );
        let mut outline = crate::widgets::rounded_rect_points(frame, egui::CornerRadius::same(6));
        if let Some(first) = outline.first().copied() {
            outline.push(first);
        }
        painter.extend(Shape::dashed_line(&outline, stroke, 5.0, 4.0));
        let fill = Color32::WHITE;
        for corner in corners_of(bounds) {
            let c = view.to_screen(origin, corner);
            painter.rect_filled(Rect::from_center_size(c, Vec2::splat(9.0)), 2.0, fill);
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(9.0)),
                2.0,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        let top = view.to_screen(origin, Point2::new(bounds.center().x, bounds.min.y));
        let knob = top - Vec2::new(0.0, ROTATE_HANDLE_OFFSET);
        painter.line_segment([top, knob], stroke);
        painter.circle_filled(knob, 6.0, fill);
        painter.circle_stroke(knob, 6.0, stroke);
    }
}

fn shape_label_key(kind: ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Line => "shape-line",
        ShapeKind::Circle => "shape-circle",
        ShapeKind::Ellipse => "shape-ellipse",
        ShapeKind::Rectangle => "shape-rectangle",
        ShapeKind::Square => "shape-square",
        ShapeKind::Triangle => "shape-triangle",
        ShapeKind::Arrow => "shape-arrow",
        ShapeKind::Polygon => "shape-polygon",
        ShapeKind::Curve => "shape-curve",
    }
}

/// Coupe les lignes d'un texte collé entre les mots, à la largeur de la page : une zone de texte ne
/// revient pas à la ligne d'elle-même. Une lettre fait en moyenne un demi-corps de large.
fn wrap_lines(text: &str, font_size: f32) -> String {
    let max_chars = ((PASTED_TEXT_MAX_WIDTH / (font_size.max(1.0) * 0.5)) as usize).max(10);
    let mut out = String::with_capacity(text.len());
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let mut count = 0;
        for (j, word) in line.split(' ').enumerate() {
            let len = word.chars().count();
            if j > 0 {
                if count + 1 + len > max_chars {
                    out.push('\n');
                    count = 0;
                } else {
                    out.push(' ');
                    count += 1;
                }
            }
            out.push_str(word);
            count += len;
        }
    }
    out
}

/// Coins d'un rectangle, dans l'ordre haut-gauche, haut-droit, bas-droit, bas-gauche.
fn corners_of(r: Rect2) -> [Point2; 4] {
    [
        r.min,
        Point2::new(r.max.x, r.min.y),
        r.max,
        Point2::new(r.min.x, r.max.y),
    ]
}

/// Points régulièrement espacés de `step` entre `from` (exclu) et `to` (inclus).
/// Extrémité `to` d'une droite partant de `from`, calée sur le multiple de 15° voisin (à 3° près).
fn snap_angle(from: Point2, to: Point2) -> Point2 {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len = dx.hypot(dy);
    if len <= f32::EPSILON {
        return to;
    }
    let step = 15.0_f32.to_radians();
    let angle = dy.atan2(dx);
    let snapped = (angle / step).round() * step;
    if (angle - snapped).abs() > 3.0_f32.to_radians() {
        return to;
    }
    Point2::new(from.x + len * snapped.cos(), from.y + len * snapped.sin())
}

fn sweep(from: Point2, to: Point2, step: f32) -> impl Iterator<Item = Point2> {
    let n = (from.distance(to) / step.max(0.5)).ceil().max(1.0) as usize;
    (1..=n).map(move |k| from.lerp(to, k as f32 / n as f32))
}

/// Applique la gomme de zone en `center` à tous les traits de la page, en cumulant dans `pieces`.
fn erase_area_at(
    page: &Page,
    cache: &RenderCache,
    pieces: &mut HashMap<Uuid, Vec<Stroke>>,
    center: Point2,
    radius: f32,
) {
    let mut updates = Vec::new();
    for item in &page.items {
        let Item::Stroke(original) = item else {
            continue;
        };
        let next = match pieces.get(&original.id) {
            // Déjà découpé pendant ce geste : on poursuit sur les morceaux restants.
            Some(current) => erase_in(current, center, radius),
            None => {
                // Trait intact : le rectangle englobant en cache évite de le toucher s'il est loin.
                let near = cache
                    .get(original)
                    .bounds
                    .is_some_and(|b| b.expand(radius).contains(center));
                if !near {
                    continue;
                }
                erase_in(std::slice::from_ref(original), center, radius)
            }
        };
        if let Some(next) = next {
            updates.push((original.id, next));
        }
    }
    pieces.extend(updates);
}

/// Morceaux restants après la gomme, ou `None` si elle ne touche aucun de ces traits.
fn erase_in(strokes: &[Stroke], center: Point2, radius: f32) -> Option<Vec<Stroke>> {
    let mut next = Vec::with_capacity(strokes.len());
    let mut changed = false;
    for stroke in strokes {
        let near = stroke
            .bounds()
            .is_some_and(|b| b.expand(radius).contains(center));
        match near.then(|| stroke.erase_area(center, radius)).flatten() {
            Some(parts) => {
                changed = true;
                next.extend(parts);
            }
            None => next.push(stroke.clone()),
        }
    }
    changed.then_some(next)
}

/// Fond de la page affichée : motif généré, ou image (page de PDF importée, par exemple).
pub struct Backdrop {
    pub background: Background,
    /// Texture de l'image de fond et sa taille en unités de page, si le fond en est une.
    pub image: Option<(egui::TextureId, Vec2)>,
}

/// Bureau autour de la page : un gris bleuté semé de points, qui suivent le défilement.
fn draw_desk(painter: &Painter, rect: Rect, view: View, dark: bool) {
    painter.rect_filled(rect, 0.0, theme::desk(dark));
    let step = DESK_STEP * view.zoom.sqrt().clamp(0.6, 1.6);
    if step < 8.0 {
        return;
    }
    let dot = theme::desk_dots(dark);
    let shift = view.offset * view.zoom;
    let start_x = rect.left() - shift.x.rem_euclid(step);
    let start_y = rect.top() - shift.y.rem_euclid(step);
    let mut y = start_y;
    while y < rect.bottom() {
        let mut x = start_x;
        while x < rect.right() {
            painter.rect_filled(
                Rect::from_center_size(egui::pos2(x, y), Vec2::splat(2.0)),
                1.0,
                dot,
            );
            x += step;
        }
        y += step;
    }
}

/// Papier : ombre portée, fond, puis l'image ou le motif choisi, limité à la feuille.
fn draw_paper(
    painter: &Painter,
    rect: Rect,
    view: View,
    area: Rect2,
    backdrop: &Backdrop,
    dark: bool,
) {
    let to_screen = |p: Point2| view.to_screen(rect.min, p);
    let sheet = Rect::from_min_max(to_screen(area.min), to_screen(area.max));
    painter.add(
        egui::epaint::Shadow {
            offset: [0, 18],
            blur: 44,
            spread: 0,
            color: Color32::from_black_alpha(if dark { 150 } else { 40 }),
        }
        .as_shape(sheet, 4),
    );
    painter.rect_filled(sheet, 4.0, theme::paper(dark));
    if dark {
        painter.rect_stroke(
            sheet,
            4.0,
            egui::Stroke::new(1.0, Color32::from_white_alpha(12)),
            egui::StrokeKind::Outside,
        );
    }
    let painter = &painter.with_clip_rect(sheet.intersect(painter.clip_rect()));
    if let Some((texture, size)) = backdrop.image {
        let image_rect = Rect::from_min_max(
            to_screen(Point2::new(0.0, 0.0)),
            to_screen(Point2::new(size.x, size.y)),
        );
        let full = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        // En sombre, l'image (page de PDF) est légèrement atténuée pour ne pas éblouir.
        let tint = if dark {
            Color32::from_gray(205)
        } else {
            Color32::WHITE
        };
        painter.image(texture, image_rect, full, tint);
        return;
    }
    // Un motif trop serré à l'écran n'est qu'un aplat de bruit : on ne le dessine pas.
    if UNITS_PER_MM * 5.0 * view.zoom < 5.0 {
        return;
    }
    let visible = Rect2 {
        min: view.to_page(rect.min, sheet.min.max(rect.min)),
        max: view.to_page(rect.min, sheet.max.min(rect.max)),
    };
    let pattern = backdrop.background.pattern(visible);
    let color = theme::paper_grid(dark);
    let stroke = egui::Stroke::new(1.0, color);
    for (a, b) in &pattern.lines {
        painter.line_segment([to_screen(*a), to_screen(*b)], stroke);
    }
    let radius = (1.0 * view.zoom).clamp(0.8, 2.5);
    for dot in &pattern.dots {
        painter.circle_filled(to_screen(*dot), radius, color);
    }
}

/// Dessine une texture dans un quadrilatère ; coins dans l'ordre haut-gauche, haut-droit, bas-droit,
/// bas-gauche.
pub fn paint_image(painter: &Painter, texture: egui::TextureId, corners: [Pos2; 4], tint: Color32) {
    let uvs = [
        Pos2::new(0.0, 0.0),
        Pos2::new(1.0, 0.0),
        Pos2::new(1.0, 1.0),
        Pos2::new(0.0, 1.0),
    ];
    let mut mesh = Mesh::with_texture(texture);
    for (pos, uv) in corners.into_iter().zip(uvs) {
        mesh.vertices.push(Vertex {
            pos,
            uv,
            color: tint,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn paint_item(
    painter: &Painter,
    item: &Item,
    view: View,
    origin: Pos2,
    opacity: f32,
    dark: bool,
    images: &ImageTextures,
) {
    match item {
        Item::Stroke(s) => paint_stroke(painter, s, &s.smoothed(6), view, origin, opacity, dark),
        Item::Image(image) => {
            let corners = image.corners().map(|p| view.to_screen(origin, p));
            // En sombre, l'image est légèrement atténuée, comme une image de fond.
            let gray = if dark { 205 } else { 255 };
            let tint = Color32::from_gray(gray).gamma_multiply(opacity);
            match images.get(&image.asset) {
                Some((texture, _)) => paint_image(painter, texture.id(), corners, tint),
                // Contenu introuvable : on garde sa place, pour pouvoir la sélectionner.
                None => {
                    painter.add(Shape::convex_polygon(
                        corners.to_vec(),
                        Color32::from_gray(128).gamma_multiply(0.25),
                        egui::Stroke::new(1.0, Color32::from_gray(128)),
                    ));
                }
            }
        }
        Item::Grafcet(g) => paint_grafcet(painter, g, view, origin, opacity, dark),
        Item::Figure(f) => paint_figure(
            painter,
            f,
            &|p| view.to_screen(origin, p),
            view.zoom,
            opacity,
            dark,
        ),
        Item::Text(t) => {
            let color = ink(t.color, dark).gamma_multiply(opacity);
            let galley = painter.layout(
                t.text.clone(),
                FontId::proportional((t.font_size * view.zoom).max(1.0)),
                color,
                f32::INFINITY,
            );
            painter.add(
                TextShape::new(view.to_screen(origin, t.pos), galley, color).with_angle(t.angle),
            );
        }
    }
}

/// Valide un symbole saisi. Une action qui change de largeur emmène celles qui la suivent.
fn commit_symbol(edit: SymbolEdit, cx: &mut Cx<'_>) {
    let mut symbol = edit.result();
    measure_symbol(cx.painter, &mut symbol);
    let id = symbol.id;
    let Some(Item::Grafcet(old)) = cx.page.item(id).cloned() else {
        return;
    };
    // Un symbole garde sa place même sans texte.
    if old == symbol {
        return;
    }
    let mut replacements: HashMap<Uuid, Vec<Item>> =
        grafcet::followers(&old, &symbol, &cx.page.items)
            .into_iter()
            .map(|g| (g.id, vec![Item::Grafcet(g)]))
            .collect();
    replacements.insert(id, vec![Item::Grafcet(symbol)]);
    cx.history.replace_items(cx.page, replacements);
}

/// Largeur d'un texte à l'écran, en unités de page (mesurée en grand, pour la précision).
fn text_width(painter: &Painter, text: &str, size: f32) -> f32 {
    const REFERENCE: f32 = 64.0;
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(REFERENCE),
        Color32::BLACK,
    );
    galley.size().x * size / REFERENCE
}

/// Mesure le texte d'un symbole avec la police de l'écran.
fn measure_symbol(painter: &Painter, symbol: &mut GrafcetSymbol) {
    symbol.fit_text(&|text, size| text_width(painter, text, size));
}

/// Dessine une figure. `to_screen` passe des points de la page à l'écran, `zoom` est le rapport des
/// longueurs : la fenêtre d'aperçu de la figure s'en sert comme le canevas.
pub fn paint_figure(
    painter: &Painter,
    figure: &Figure,
    to_screen: &dyn Fn(Point2) -> Pos2,
    zoom: f32,
    opacity: f32,
    dark: bool,
) {
    let tint = |c: Color| ink(c, dark).gamma_multiply(opacity);
    for prim in figure.prims() {
        match prim {
            FigPrim::Polyline {
                points,
                width,
                color,
            } => {
                let points: Vec<Pos2> = points.into_iter().map(to_screen).collect();
                painter.add(Shape::line(
                    points,
                    egui::Stroke::new((width * zoom).max(0.5), tint(color)),
                ));
            }
            FigPrim::Dot { at, radius, color } => {
                painter.circle_filled(to_screen(at), (radius * zoom).max(0.5), tint(color));
            }
            FigPrim::Text {
                at,
                align,
                text,
                size,
                color,
            } => {
                let color = tint(color);
                let galley = painter.layout_no_wrap(
                    text,
                    FontId::proportional((size * zoom).max(1.0)),
                    color,
                );
                let half = galley.size() / 2.0;
                let x = match align {
                    Align::Left => 0.0,
                    Align::Center => half.x,
                    Align::Right => galley.size().x,
                };
                painter.galley(to_screen(at) - Vec2::new(x, half.y), galley, color);
            }
        }
    }
}

fn paint_grafcet(
    painter: &Painter,
    symbol: &GrafcetSymbol,
    view: View,
    origin: Pos2,
    opacity: f32,
    dark: bool,
) {
    let color = ink(symbol.color, dark).gamma_multiply(opacity);
    let screen = |p: Point2| view.to_screen(origin, p);
    let stroke = |width: f32| egui::Stroke::new(width * view.zoom, color);
    for prim in symbol.prims_with(&|text, size| text_width(painter, text, size)) {
        match prim {
            Prim::Line { a, b, width } => {
                painter.line_segment([screen(a), screen(b)], stroke(width));
            }
            Prim::Rect { min, max, width } => {
                painter.rect_stroke(
                    Rect::from_min_max(screen(min), screen(max)),
                    0.0,
                    stroke(width),
                    egui::StrokeKind::Middle,
                );
            }
            Prim::Filled { min, max } => {
                painter.rect_filled(Rect::from_min_max(screen(min), screen(max)), 0.0, color);
            }
            Prim::Text {
                at,
                anchor,
                text,
                size,
                ..
            } => {
                let font = FontId::proportional((size * view.zoom).max(1.0));
                let galley = painter.layout_no_wrap(text, font, color);
                let half = galley.size() / 2.0;
                let offset = match anchor {
                    Anchor::Center => half,
                    Anchor::LeftMiddle => Vec2::new(0.0, half.y),
                };
                painter.galley(screen(at) - offset, galley, color);
            }
        }
    }
}

/// Dessine un trait comme une bande de triangles d'épaisseur variable, avec des extrémités rondes.
fn paint_stroke(
    painter: &Painter,
    stroke: &Stroke,
    points: &[StrokePoint],
    view: View,
    origin: Pos2,
    opacity: f32,
    dark: bool,
) {
    let color = ink(stroke.brush.color, dark).gamma_multiply(opacity);
    let screen: Vec<(Pos2, f32)> = points
        .iter()
        .map(|p| {
            (
                view.to_screen(origin, p.pos),
                (stroke.width_at(p) * view.zoom).max(0.5) * 0.5,
            )
        })
        .collect();
    let Some(&(first, first_r)) = screen.first() else {
        return;
    };
    if screen.len() == 1 {
        painter.circle_filled(first, first_r, color);
        return;
    }
    // Un surligneur translucide ne doit pas s'assombrir là où les cercles se recouvrent :
    // on ne met donc des extrémités rondes que pour le stylo.
    let round_caps = stroke.brush.kind == BrushKind::Pen;
    let feather = 1.0 / painter.ctx().pixels_per_point();
    painter.add(Shape::mesh(ribbon(&screen, color, feather)));
    if round_caps {
        painter.circle_filled(first, first_r, color);
        if let Some(&(last, last_r)) = screen.last() {
            painter.circle_filled(last, last_r, color);
        }
        // Les virages serrés sont arrondis, sinon le ruban s'y pince.
        if opacity >= 1.0 && stroke.brush.color.a == u8::MAX {
            for w in screen.windows(3) {
                let (before, after) = (w[1].0 - w[0].0, w[2].0 - w[1].0);
                if before.normalized().dot(after.normalized()) < 0.5 {
                    painter.circle_filled(w[1].0, w[1].1, color);
                }
            }
        }
    }
}

/// Ruban d'épaisseur variable (`(centre, demi-épaisseur)`), aux bords adoucis sur `feather`
/// (un pixel de l'écran) : egui n'anticrénèle pas les maillages, qui paraîtraient en escalier.
fn ribbon(line: &[(Pos2, f32)], color: Color32, feather: f32) -> Mesh {
    let mut mesh = Mesh::default();
    let uv = egui::epaint::WHITE_UV;
    for (i, &(p, r)) in line.iter().enumerate() {
        let prev = line[i.saturating_sub(1)].0;
        let next = line[(i + 1).min(line.len() - 1)].0;
        let dir = (next - prev).normalized();
        let normal = Vec2::new(-dir.y, dir.x);
        let solid = normal * (r - feather * 0.5).max(0.0);
        let edge = normal * (r + feather * 0.5);
        // Un trait plus fin qu'un pixel pâlit au lieu de s'élargir.
        let core = color.gamma_multiply((2.0 * r / feather).min(1.0));
        for (pos, color) in [
            (p + edge, Color32::TRANSPARENT),
            (p + solid, core),
            (p - solid, core),
            (p - edge, Color32::TRANSPARENT),
        ] {
            mesh.vertices.push(Vertex { pos, uv, color });
        }
        if i > 0 {
            let b = (i * 4) as u32;
            for side in 0..3 {
                let (a, c) = (b - 4 + side, b + side);
                mesh.indices
                    .extend_from_slice(&[a, a + 1, c, a + 1, c + 1, c]);
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use calame_core::Brush;

    fn horizontal_stroke(len: i32) -> Stroke {
        let mut s = Stroke::new(Brush::default());
        for x in 0..=len {
            s.push(StrokePoint {
                pos: Point2::new(x as f32, 0.0),
                pressure: 0.5,
                tilt: None,
            });
        }
        s
    }

    #[test]
    fn sweep_covers_the_whole_segment() {
        let pts: Vec<Point2> =
            sweep(Point2::new(0.0, 0.0), Point2::new(100.0, 0.0), 10.0).collect();
        assert_eq!(pts.len(), 10);
        assert_eq!(pts.last().copied(), Some(Point2::new(100.0, 0.0)));
        // Même sans déplacement, on traite au moins le point d'arrivée.
        assert_eq!(
            sweep(Point2::new(1.0, 1.0), Point2::new(1.0, 1.0), 5.0).count(),
            1
        );
    }

    #[test]
    fn stroke_edges_fade_out_over_one_pixel() {
        let line = [(Pos2::new(0.0, 0.0), 3.0), (Pos2::new(10.0, 0.0), 3.0)];
        let mesh = ribbon(&line, Color32::BLACK, 1.0);
        let heights: Vec<f32> = mesh.vertices.iter().take(4).map(|v| v.pos.y).collect();
        assert_eq!(heights, [3.5, 2.5, -2.5, -3.5]);
        assert_eq!(mesh.vertices[0].color, Color32::TRANSPARENT);
        assert_eq!(mesh.vertices[1].color, Color32::BLACK);
        assert_eq!(mesh.indices.len(), 18);
    }

    #[test]
    fn long_pasted_lines_are_cut_between_words() {
        let text = "mot ".repeat(50);
        let wrapped = wrap_lines(text.trim(), 20.0);
        assert!(wrapped.lines().count() > 1);
        assert!(wrapped.lines().all(|line| line.chars().count() <= 67));
        assert_eq!(wrapped.replace('\n', " "), text.trim());
        // Les retours à la ligne et l'indentation d'origine sont gardés.
        assert_eq!(wrap_lines("a\n  b", 20.0), "a\n  b");
    }

    #[test]
    fn pasted_images_are_centered_inside_the_page_and_selected() {
        let (mut canvas, mut page, mut history) =
            (Canvas::default(), Page::default(), History::default());
        canvas.viewport_center = Point2::new(400.0, 100.0);
        canvas.add_image(&mut page, &mut history, AssetId::new(), 2000.0, 1000.0);
        let Item::Image(image) = &page.items[0] else {
            unreachable!("une image a été ajoutée");
        };
        assert!((image.width - PLACED_IMAGE_MAX_WIDTH).abs() < 1e-3);
        assert!((image.height - PLACED_IMAGE_MAX_WIDTH / 2.0).abs() < 1e-3);
        assert!(image.pos.x > 0.0, "centrée en largeur");
        assert_eq!(image.pos.y, 0.0, "pas de débordement au-dessus de la page");
        assert!(canvas.has_selection());
    }

    #[test]
    fn area_eraser_accumulates_pieces_across_samples() {
        let stroke = horizontal_stroke(40);
        let id = stroke.id;
        let page = Page {
            items: vec![Item::Stroke(stroke)],
        };
        let mut pieces = HashMap::new();
        let cache = RenderCache::default();
        erase_area_at(&page, &cache, &mut pieces, Point2::new(10.0, 0.0), 2.0);
        assert_eq!(pieces[&id].len(), 2);
        // Un second passage sur le morceau de droite le découpe encore.
        erase_area_at(&page, &cache, &mut pieces, Point2::new(30.0, 0.0), 2.0);
        assert_eq!(pieces[&id].len(), 3);
        // Loin du trait : rien ne change.
        erase_area_at(&page, &cache, &mut pieces, Point2::new(20.0, 80.0), 2.0);
        assert_eq!(pieces[&id].len(), 3);
    }
}

/// Mesures de la gomme sur une grande page : `cargo test --release -p calame-app -- --ignored --nocapture`.
#[cfg(test)]
mod perf {
    use std::time::Instant;

    use super::*;
    use crate::render_cache::perf::big_page;

    #[test]
    #[ignore = "mesure de performance"]
    fn eraser_on_a_large_page() {
        let page = big_page(5000, 200);
        let cache = RenderCache::default();
        for item in &page.items {
            cache.bounds(item);
        }
        // Passage de la gomme au milieu de la page, échantillon par échantillon.
        let mut pieces = HashMap::new();
        let start = Instant::now();
        let samples = 200;
        for k in 0..samples {
            let center = Point2::new(3000.0 + k as f32 * 2.0, 1200.0);
            erase_area_at(&page, &cache, &mut pieces, center, 8.0);
        }
        let per_sample = start.elapsed() / samples;
        eprintln!(
            "PERF gomme de zone sur 5000 traits : {per_sample:?} par échantillon ({} traits découpés)",
            pieces.len()
        );
        // Trait entier : même balayage avec test précis après rejet par rectangle englobant.
        let mut hits = HashSet::new();
        let start = Instant::now();
        for k in 0..samples {
            let q = Point2::new(3000.0 + k as f32 * 2.0, 1200.0);
            for item in &page.items {
                let near = cache
                    .bounds(item)
                    .map_or(true, |b| b.expand(8.0).contains(q));
                if near && item.hit(q, 8.0) {
                    hits.insert(item.id());
                }
            }
        }
        eprintln!(
            "PERF gomme de trait sur 5000 traits : {:?} par échantillon ({} touchés)",
            start.elapsed() / samples,
            hits.len()
        );
    }
}
