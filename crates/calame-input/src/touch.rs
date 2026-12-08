//! Gestes des doigts : un doigt déplace, deux doigts (ou plus) déplacent et zooment.
//!
//! Ne dépend d'aucune plateforme ni de l'interface : on lui donne les positions des contacts, il
//! rend le mouvement à appliquer à la vue.

/// Écart moyen en dessous duquel des doigts sont trop serrés pour mesurer un zoom, en pixels.
const MIN_SPREAD: f32 = 8.0;

/// Mouvement des doigts : le point de page sous `from` doit se retrouver sous `to`, la vue étant
/// multipliée par `zoom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub zoom: f32,
}

/// Les doigts qui manipulent la vue.
#[derive(Debug, Default)]
pub struct Fingers {
    points: Vec<(u64, (f32, f32))>,
}

impl Fingers {
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn contains(&self, id: u64) -> bool {
        self.points.iter().any(|(other, _)| *other == id)
    }

    pub fn down(&mut self, id: u64, pos: (f32, f32)) {
        self.up(id);
        self.points.push((id, pos));
    }

    /// Vrai si le contact manipulait la vue.
    pub fn up(&mut self, id: u64) -> bool {
        let before = self.points.len();
        self.points.retain(|(other, _)| *other != id);
        self.points.len() != before
    }

    pub fn clear(&mut self) {
        self.points.clear();
    }

    /// Déplace un doigt et rend le mouvement qui en résulte ; `None` pour un contact inconnu.
    pub fn moved(&mut self, id: u64, pos: (f32, f32)) -> Option<Motion> {
        let index = self.points.iter().position(|(other, _)| *other == id)?;
        let (from, spread_before) = self.shape();
        self.points[index].1 = pos;
        let (to, spread_after) = self.shape();
        let zoom = if spread_before >= MIN_SPREAD && spread_after >= MIN_SPREAD {
            spread_after / spread_before
        } else {
            1.0
        };
        Some(Motion { from, to, zoom })
    }

    /// Centre des doigts et leur distance moyenne à ce centre.
    fn shape(&self) -> ((f32, f32), f32) {
        let n = self.points.len().max(1) as f32;
        let (sx, sy) = self
            .points
            .iter()
            .fold((0.0, 0.0), |(x, y), (_, p)| (x + p.0, y + p.1));
        let center = (sx / n, sy / n);
        let spread = self
            .points
            .iter()
            .map(|(_, p)| (p.0 - center.0).hypot(p.1 - center.1))
            .sum::<f32>()
            / n;
        (center, spread)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_finger_only_moves() {
        let mut f = Fingers::default();
        f.down(1, (10.0, 10.0));
        let m = f.moved(1, (30.0, 15.0));
        assert_eq!(
            m,
            Some(Motion {
                from: (10.0, 10.0),
                to: (30.0, 15.0),
                zoom: 1.0
            })
        );
    }

    #[test]
    fn spreading_two_fingers_zooms_around_their_middle() {
        let mut f = Fingers::default();
        f.down(1, (100.0, 100.0));
        f.down(2, (200.0, 100.0));
        let m = f.moved(2, (300.0, 100.0)).filter(|m| m.zoom > 0.0);
        assert_eq!(
            m,
            Some(Motion {
                from: (150.0, 100.0),
                to: (200.0, 100.0),
                zoom: 2.0
            })
        );
    }

    #[test]
    fn unknown_and_lifted_fingers_are_ignored() {
        let mut f = Fingers::default();
        assert_eq!(f.moved(9, (1.0, 1.0)), None);
        f.down(1, (0.0, 0.0));
        assert!(f.up(1));
        assert!(!f.up(1));
        assert!(f.is_empty());
    }
}
