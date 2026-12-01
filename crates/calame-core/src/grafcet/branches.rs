//! Divergences et convergences construites d'un geste, en OU et en ET.
//!
//! - toucher une étape (ou une transition) : divergence à deux branches ;
//! - toucher la barre d'une divergence : une branche de plus ;
//! - glisser sous des branches ouvertes : convergence.

use super::{
    grafcet_symbols, line_symbol, next_step_number, snap_grid, tap_target, GrafcetKind,
    GrafcetSymbol, AND_GAP, GRID,
};
use crate::geometry::{dist_to_segment, Color, Point2};
use crate::item::Item;

/// Écart entre deux branches : la place d'une étape et d'une action courte.
const BRANCH_SPACING: f32 = 220.0;
/// Dépassement de la barre de part et d'autre des branches extrêmes.
const OVERHANG: f32 = 20.0;
/// Distance d'un symbole à la barre ou à la transition qu'on ajoute dessous.
const DROP: f32 = 30.0;
/// Distance entre le centre d'une transition ou d'une barre et celui de l'étape qui suit.
const STEP_DROP: f32 = 50.0;
/// Écart horizontal toléré pour considérer deux symboles dans la même colonne.
const COLUMN: f32 = 20.0;
/// Hauteur maximale entre la fin d'une branche et sa convergence.
const JOIN_REACH: f32 = 420.0;
/// Rayon de toucher d'une barre ou d'un symbole.
const TOUCH: f32 = 14.0;

/// Ce qu'un geste ajoute à la page, et les symboles existants qu'il modifie.
#[derive(Clone, Debug, Default)]
pub struct Build {
    pub add: Vec<GrafcetSymbol>,
    /// Symboles existants (même identifiant) dans leur nouvel état.
    pub replace: Vec<GrafcetSymbol>,
}

struct Builder<'a> {
    items: &'a [Item],
    color: Color,
    build: Build,
}

impl Builder<'_> {
    fn symbol(&mut self, kind: GrafcetKind, x: f32, y: f32) -> GrafcetSymbol {
        let label = if kind.is_step() {
            // Les étapes déjà prévues par ce geste comptent dans la numérotation.
            let mut all = self.items.to_vec();
            all.extend(self.build.add.iter().cloned().map(Item::Grafcet));
            next_step_number(&all, false)
        } else {
            String::new()
        };
        let symbol = GrafcetSymbol::new(kind, Point2::new(x, y), label, self.color);
        self.build.add.push(symbol.clone());
        symbol
    }

    fn link(&mut self, from: Point2, to: Point2) {
        self.build
            .add
            .push(GrafcetSymbol::line(GrafcetKind::Link, from, to, self.color));
    }

    /// Ajoute un symbole `drop` unités sous `from` et l'y relie. Renvoie son point inférieur.
    fn below(&mut self, kind: GrafcetKind, from: Point2, drop: f32) -> Point2 {
        let symbol = self.symbol(kind, from.x, snap_grid(from.y + drop));
        self.link(from, symbol.top_port().unwrap_or(symbol.pos));
        symbol.bottom_port().unwrap_or(symbol.pos)
    }

    /// Barre horizontale à la hauteur `y`, de la branche `left` à la branche `right`.
    fn bar(&mut self, kind: GrafcetKind, left: f32, right: f32, y: f32) {
        self.build.add.push(GrafcetSymbol::line(
            kind,
            Point2::new(left - OVERHANG, y),
            Point2::new(right + OVERHANG, y),
            self.color,
        ));
    }

    /// Une branche sous la barre d'une divergence : en OU, transition puis étape ; en ET, étape.
    fn branch(&mut self, kind: GrafcetKind, x: f32, bar_y: f32) {
        let start = Point2::new(x, bar_y + half_gap(kind));
        if kind == GrafcetKind::Or {
            let bottom = self.below(GrafcetKind::Transition, start, DROP);
            self.below(GrafcetKind::Step, bottom, STEP_DROP);
        } else {
            self.below(GrafcetKind::Step, start, 2.0 * DROP + GRID);
        }
    }
}

/// Demi-écart des deux traits d'une barre en ET.
fn half_gap(kind: GrafcetKind) -> f32 {
    if kind == GrafcetKind::And {
        AND_GAP / 2.0
    } else {
        0.0
    }
}

/// Une liaison ou une barre touche-t-elle le point inférieur `port` ?
fn is_taken(items: &[Item], port: Point2) -> bool {
    grafcet_symbols(items).any(|g| match g.kind {
        GrafcetKind::Link | GrafcetKind::Arrow => {
            g.pos.distance(port) < 3.0 || g.end.distance(port) < 3.0
        }
        GrafcetKind::Or | GrafcetKind::And => dist_to_segment(port, g.pos, g.end) < 4.0,
        _ => false,
    })
}

/// Nombre de liaisons qui arrivent sur la barre par le dessus : une seule pour une divergence.
fn incoming(items: &[Item], bar: &GrafcetSymbol) -> usize {
    grafcet_symbols(items)
        .filter(|g| matches!(g.kind, GrafcetKind::Link | GrafcetKind::Arrow))
        .filter(|g| {
            let (top, low) = if g.pos.y <= g.end.y {
                (g.pos, g.end)
            } else {
                (g.end, g.pos)
            };
            top.y < bar.pos.y - 4.0 && dist_to_segment(low, bar.pos, bar.end) < 4.0
        })
        .count()
}

/// Geste « toucher » avec l'outil Branche OU ou ET : nouvelle divergence sous le symbole touché, ou
/// branche de plus sur la barre touchée.
pub fn bar_tap(kind: GrafcetKind, at: Point2, items: &[Item], color: Color) -> Option<Build> {
    if !matches!(kind, GrafcetKind::Or | GrafcetKind::And) {
        return None;
    }
    let mut builder = Builder {
        items,
        color,
        build: Build::default(),
    };
    let bar = grafcet_symbols(items)
        .filter(|g| g.kind == kind)
        .find(|g| dist_to_segment(at, g.pos, g.end) <= TOUCH);
    if let Some(bar) = bar {
        if incoming(items, bar) > 1 {
            return None;
        }
        let right = bar.pos.x.max(bar.end.x);
        let x = right - OVERHANG + BRANCH_SPACING;
        let mut wider = bar.clone();
        wider.pos = Point2::new(bar.pos.x.min(bar.end.x), bar.pos.y);
        wider.end = Point2::new(x + OVERHANG, bar.pos.y);
        builder.build.replace.push(wider);
        builder.branch(kind, x, bar.pos.y);
        return Some(builder.build);
    }

    let source = tap_target(items, at, TOUCH, false)
        .filter(|g| g.kind.is_step() || g.kind == GrafcetKind::Transition)?;
    let mut bottom = source.bottom_port()?;
    if is_taken(items, bottom) {
        return None;
    }
    // En OU, la barre suit une étape et précède les transitions ; en ET, c'est l'inverse.
    if kind == GrafcetKind::Or && source.kind == GrafcetKind::Transition {
        bottom = builder.below(GrafcetKind::Step, bottom, STEP_DROP);
    } else if kind == GrafcetKind::And && source.kind.is_step() {
        bottom = builder.below(GrafcetKind::Transition, bottom, DROP);
    }
    let x = bottom.x;
    let bar_y = snap_grid(bottom.y + DROP);
    builder.link(bottom, Point2::new(x, bar_y - half_gap(kind)));
    builder.bar(kind, x, x + BRANCH_SPACING, bar_y);
    for column in [x, x + BRANCH_SPACING] {
        builder.branch(kind, column, bar_y);
    }
    Some(builder.build)
}

/// Fins de branches ouvertes sous lesquelles passe un tracé de `from` à `to`, de gauche à droite.
fn open_ends(items: &[Item], from: Point2, to: Point2) -> Vec<&GrafcetSymbol> {
    let (left, right) = (from.x.min(to.x), from.x.max(to.x));
    let mut ends: Vec<(&GrafcetSymbol, Point2)> = grafcet_symbols(items)
        .filter_map(|g| g.bottom_port().map(|port| (g, port)))
        .filter(|(g, port)| {
            (left - COLUMN..=right + COLUMN).contains(&g.pos.x)
                && port.y <= from.y + GRID
                && from.y - port.y <= JOIN_REACH
                && !is_taken(items, *port)
        })
        .collect();
    // Dans une colonne, seul le symbole le plus bas termine la branche.
    ends.sort_by(|(_, a), (_, b)| b.y.total_cmp(&a.y));
    let mut kept: Vec<(&GrafcetSymbol, Point2)> = Vec::new();
    for end in ends {
        if kept
            .iter()
            .all(|(g, _)| (g.pos.x - end.0.pos.x).abs() > COLUMN)
        {
            kept.push(end);
        }
    }
    kept.sort_by(|(a, _), (b, _)| a.pos.x.total_cmp(&b.pos.x));
    kept.into_iter().map(|(g, _)| g).collect()
}

/// Geste « glisser » avec l'outil Branche OU ou ET : sous au moins deux branches ouvertes, la
/// convergence complète (avec ce qui manque à chaque branche et l'étape qui suit) ; ailleurs, une
/// simple barre. Les autres outils de tracé donnent leur liaison.
pub fn bar_drag(
    kind: GrafcetKind,
    from: Point2,
    to: Point2,
    items: &[Item],
    color: Color,
) -> Option<Build> {
    let ends = if matches!(kind, GrafcetKind::Or | GrafcetKind::And) {
        open_ends(items, from, to)
    } else {
        Vec::new()
    };
    if ends.len() < 2 {
        return line_symbol(kind, from, to, items, color).map(|line| Build {
            add: vec![line],
            replace: Vec::new(),
        });
    }
    let mut builder = Builder {
        items,
        color,
        build: Build::default(),
    };
    // En OU, chaque branche finit par une transition ; en ET, par une étape.
    let tails: Vec<Point2> = ends
        .iter()
        .filter_map(|end| {
            let bottom = end.bottom_port()?;
            Some(match (kind, end.kind) {
                (GrafcetKind::Or, k) if k.is_step() => {
                    builder.below(GrafcetKind::Transition, bottom, DROP)
                }
                (GrafcetKind::And, GrafcetKind::Transition) => {
                    builder.below(GrafcetKind::Step, bottom, STEP_DROP)
                }
                _ => bottom,
            })
        })
        .collect();
    let lowest = tails.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    let bar_y = snap_grid(from.y).max(((lowest + 2.0 * GRID) / GRID).ceil() * GRID);
    for tail in &tails {
        builder.link(*tail, Point2::new(tail.x, bar_y - half_gap(kind)));
    }
    let first = tails.first()?.x;
    let last = tails.last()?.x;
    builder.bar(kind, first, last, bar_y);
    let mut bottom = Point2::new(first, bar_y + half_gap(kind));
    if kind == GrafcetKind::And {
        bottom = builder.below(GrafcetKind::Transition, bottom, DROP);
    }
    builder.below(GrafcetKind::Step, bottom, STEP_DROP);
    Some(builder.build)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::super::place;
    use super::*;

    fn start() -> Vec<Item> {
        place(
            GrafcetKind::InitialStep,
            Point2::new(100.0, 100.0),
            &[],
            Color::BLACK,
        )
        .into_iter()
        .map(Item::Grafcet)
        .collect()
    }

    fn apply(items: &mut Vec<Item>, build: Build) {
        for symbol in build.replace {
            let slot = items
                .iter_mut()
                .find(|i| i.id() == symbol.id)
                .expect("symbole remplacé");
            *slot = Item::Grafcet(symbol);
        }
        items.extend(build.add.into_iter().map(Item::Grafcet));
    }

    fn count(items: &[Item], kind: GrafcetKind) -> usize {
        grafcet_symbols(items).filter(|g| g.kind == kind).count()
    }

    fn step_numbers(items: &[Item]) -> Vec<String> {
        grafcet_symbols(items)
            .filter(|g| g.kind.is_step())
            .map(|g| g.text.clone())
            .collect()
    }

    #[test]
    fn an_or_divergence_gives_a_transition_and_a_step_per_branch() {
        let mut items = start();
        let build = bar_tap(
            GrafcetKind::Or,
            Point2::new(100.0, 100.0),
            &items,
            Color::BLACK,
        )
        .expect("divergence");
        apply(&mut items, build);
        assert_eq!(count(&items, GrafcetKind::Or), 1);
        assert_eq!(count(&items, GrafcetKind::Transition), 2);
        assert_eq!(step_numbers(&items), ["0", "1", "2"]);
        // L'étape est reliée : un second toucher ne refait pas de divergence.
        assert!(bar_tap(
            GrafcetKind::Or,
            Point2::new(100.0, 100.0),
            &items,
            Color::BLACK
        )
        .is_none());
    }

    #[test]
    fn touching_the_bar_adds_a_branch() {
        let mut items = start();
        for at in [Point2::new(100.0, 100.0), Point2::new(100.0, 0.0)] {
            let bar_y = grafcet_symbols(&items)
                .find(|g| g.kind == GrafcetKind::Or)
                .map(|g| g.pos.y);
            let at = bar_y.map_or(at, |y| Point2::new(200.0, y));
            let build =
                bar_tap(GrafcetKind::Or, at, &items, Color::BLACK).expect("branche ajoutée");
            apply(&mut items, build);
        }
        assert_eq!(count(&items, GrafcetKind::Or), 1);
        assert_eq!(count(&items, GrafcetKind::Transition), 3);
        let bar = grafcet_symbols(&items)
            .find(|g| g.kind == GrafcetKind::Or)
            .expect("barre");
        assert_eq!(bar.end.x, 100.0 + 2.0 * BRANCH_SPACING + OVERHANG);
    }

    #[test]
    fn an_and_divergence_shares_one_transition() {
        let mut items = start();
        let build = bar_tap(
            GrafcetKind::And,
            Point2::new(100.0, 100.0),
            &items,
            Color::BLACK,
        )
        .expect("divergence");
        apply(&mut items, build);
        assert_eq!(count(&items, GrafcetKind::Transition), 1);
        assert_eq!(step_numbers(&items), ["0", "1", "2"]);
    }

    /// Divergence puis convergence : plus aucune branche ouverte, une seule étape après.
    fn closes(kind: GrafcetKind, transitions: usize) {
        let mut items = start();
        let build =
            bar_tap(kind, Point2::new(100.0, 100.0), &items, Color::BLACK).expect("divergence");
        apply(&mut items, build);
        let lowest = grafcet_symbols(&items)
            .filter_map(GrafcetSymbol::bottom_port)
            .map(|p| p.y)
            .fold(0.0, f32::max);
        let build = bar_drag(
            kind,
            Point2::new(80.0, lowest + 50.0),
            Point2::new(340.0, lowest + 50.0),
            &items,
            Color::BLACK,
        )
        .expect("convergence");
        apply(&mut items, build);
        assert_eq!(count(&items, kind), 2);
        assert_eq!(count(&items, GrafcetKind::Transition), transitions);
        assert_eq!(step_numbers(&items), ["0", "1", "2", "3"]);
        let open = grafcet_symbols(&items)
            .filter_map(GrafcetSymbol::bottom_port)
            .filter(|p| !is_taken(&items, *p))
            .count();
        assert_eq!(open, 1, "seule la dernière étape reste ouverte");
    }

    #[test]
    fn an_or_convergence_closes_every_branch_with_a_transition() {
        closes(GrafcetKind::Or, 4);
    }

    #[test]
    fn an_and_convergence_is_followed_by_one_transition() {
        closes(GrafcetKind::And, 2);
    }

    #[test]
    fn a_step_placed_under_a_manual_bar_is_linked_to_it() {
        let bar = bar_drag(
            GrafcetKind::And,
            Point2::new(50.0, 300.0),
            Point2::new(250.0, 300.0),
            &[],
            Color::BLACK,
        )
        .expect("barre seule");
        assert_eq!(bar.add.len(), 1);
        let items: Vec<Item> = bar.add.into_iter().map(Item::Grafcet).collect();
        let step = place(
            GrafcetKind::Step,
            Point2::new(150.0, 350.0),
            &items,
            Color::BLACK,
        );
        assert_eq!(step.len(), 2);
        assert_eq!(step[0].pos, Point2::new(150.0, 300.0 + AND_GAP / 2.0));
    }
}
