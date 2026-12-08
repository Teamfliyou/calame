//! Boutons et extrémité gomme du stylet.
//!
//! `winit` ne transmet du stylet que sa position et sa pression : sous Windows, la boucle de
//! messages (voir `palm::windows`) note ici quels contacts sont des stylets et quels boutons ils
//! portent. Ailleurs, rien n'est noté.

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Au-delà, un appui sur un bouton resté sans lecteur est oublié.
const PRESS_LIFETIME: Duration = Duration::from_millis(500);
/// Windows donne un nouvel identifiant à chaque approche du stylet : on ne garde que les derniers.
const KEPT_PENS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    /// Bouton latéral principal.
    pub first: bool,
    /// Second bouton latéral, quand le pilote le distingue.
    pub second: bool,
    /// Stylet retourné, côté gomme.
    pub eraser: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct PenState {
    current: Buttons,
    at_down: Buttons,
}

#[derive(Debug, Default)]
pub struct Tracker {
    pens: BTreeMap<u32, PenState>,
    seen: bool,
    first_press: Option<Instant>,
    second_press: Option<Instant>,
}

impl Tracker {
    /// Un message d'un stylet. `down` : la pointe vient de toucher la surface.
    pub fn pen(&mut self, now: Instant, id: u32, buttons: Buttons, down: bool) {
        self.seen = true;
        let state = self.pens.entry(id).or_default();
        if buttons.first && !state.current.first {
            self.first_press = Some(now);
        }
        if buttons.second && !state.current.second {
            self.second_press = Some(now);
        }
        state.current = buttons;
        if down {
            state.at_down = buttons;
        }
        while self.pens.len() > KEPT_PENS {
            self.pens.pop_first();
        }
    }

    /// L'identifiant sert maintenant à un doigt.
    pub fn not_a_pen(&mut self, id: u32) {
        self.pens.remove(&id);
    }

    /// `Some` si le contact `id` est un stylet : ses boutons au moment où il s'est posé.
    pub fn contact(&self, id: u32) -> Option<Buttons> {
        self.pens.get(&id).map(|state| state.at_down)
    }

    /// Les boutons enfoncés depuis la dernière lecture : (premier, second).
    pub fn take_presses(&mut self, now: Instant) -> (bool, bool) {
        let recent = |at: Instant| now.duration_since(at) < PRESS_LIFETIME;
        (
            self.first_press.take().is_some_and(recent),
            self.second_press.take().is_some_and(recent),
        )
    }
}

static TRACKER: LazyLock<Mutex<Tracker>> = LazyLock::new(Mutex::default);

pub(crate) fn tracker() -> MutexGuard<'static, Tracker> {
    TRACKER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `Some` si le contact `id` est un stylet : ses boutons au moment où il s'est posé.
pub fn contact(id: u64) -> Option<Buttons> {
    u32::try_from(id).ok().and_then(|id| tracker().contact(id))
}

pub fn take_presses() -> (bool, bool) {
    tracker().take_presses(Instant::now())
}

/// Un stylet a-t-il été vu depuis le lancement ?
pub fn seen() -> bool {
    tracker().seen
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: Buttons = Buttons {
        first: true,
        second: false,
        eraser: false,
    };

    #[test]
    fn buttons_are_those_held_when_the_tip_landed() {
        let t0 = Instant::now();
        let mut tracker = Tracker::default();
        tracker.pen(t0, 4, FIRST, true);
        tracker.pen(t0, 4, Buttons::default(), false);
        assert_eq!(tracker.contact(4), Some(FIRST));
        assert_eq!(tracker.contact(5), None);
        tracker.not_a_pen(4);
        assert_eq!(tracker.contact(4), None);
    }

    #[test]
    fn a_press_is_reported_once_and_expires() {
        let t0 = Instant::now();
        let mut tracker = Tracker::default();
        tracker.pen(t0, 4, FIRST, false);
        tracker.pen(t0, 4, FIRST, false);
        assert_eq!(tracker.take_presses(t0), (true, false));
        assert_eq!(tracker.take_presses(t0), (false, false));
        tracker.pen(t0, 4, Buttons::default(), false);
        tracker.pen(t0, 4, FIRST, false);
        assert_eq!(
            tracker.take_presses(t0 + Duration::from_secs(2)),
            (false, false)
        );
    }
}
