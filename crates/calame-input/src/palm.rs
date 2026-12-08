//! Rejet de la paume : tant qu'un stylet est près de l'écran, les contacts des doigts et de la
//! paume sont ignorés ; seul le stylet écrit.
//!
//! La règle (`PalmFilter`) ne dépend d'aucune plateforme. Sous Windows, `windows::handle_message`
//! l'alimente avec les messages `WM_POINTER*` : c'est le seul endroit où le système dit si un
//! contact vient d'un stylet ou d'un doigt, une information que `winit` ne transmet pas.

use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Après la sortie du stylet de la zone de détection, la main peut encore reposer sur l'écran :
/// on continue d'ignorer les doigts pendant ce délai.
pub const PEN_GRACE: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contact {
    Pen,
    /// Doigt ou paume.
    Finger,
    /// Souris, pavé tactile, inconnu : jamais filtré.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Down,
    Update,
    Up,
    /// Le contact quitte la fenêtre ou est perdu.
    Gone,
}

#[derive(Debug)]
pub struct PalmFilter {
    pub enabled: bool,
    pen_in_range: bool,
    pen_last_seen: Option<Instant>,
    /// Contacts de doigt commencés alors que le stylet était là : tous leurs messages sont jetés.
    ignored: HashSet<u32>,
}

impl PalmFilter {
    pub fn new() -> Self {
        Self {
            enabled: true,
            pen_in_range: false,
            pen_last_seen: None,
            ignored: HashSet::new(),
        }
    }

    fn pen_is_near(&self, now: Instant) -> bool {
        self.pen_in_range
            || self
                .pen_last_seen
                .is_some_and(|seen| now.duration_since(seen) < PEN_GRACE)
    }

    /// Un message de pointeur est-il à jeter avant que l'application ne le voie ?
    /// `in_range` : le stylet est dans la zone de détection (contact ou survol).
    pub fn swallow(
        &mut self,
        now: Instant,
        id: u32,
        contact: Contact,
        phase: Phase,
        in_range: bool,
    ) -> bool {
        match contact {
            Contact::Pen => {
                self.pen_in_range = in_range && phase != Phase::Gone;
                self.pen_last_seen = Some(now);
                false
            }
            Contact::Finger => match phase {
                Phase::Down => {
                    let ignore = self.enabled && self.pen_is_near(now);
                    if ignore {
                        self.ignored.insert(id);
                    }
                    ignore
                }
                Phase::Update => self.ignored.contains(&id),
                Phase::Up | Phase::Gone => self.ignored.remove(&id),
            },
            Contact::Other => false,
        }
    }
}

impl Default for PalmFilter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
pub mod windows {
    //! Branchement sur la boucle de messages de la fenêtre (`winit` : `with_msg_hook`).

    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{LazyLock, Mutex};
    use std::time::Instant;

    use windows_sys::Win32::UI::Input::Pointer::{
        GetPointerPenInfo, GetPointerType, POINTER_PEN_INFO,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MSG, PT_PEN, PT_TOUCH, WM_POINTERDOWN, WM_POINTERENTER, WM_POINTERLEAVE, WM_POINTERUP,
        WM_POINTERUPDATE,
    };

    use super::{Contact, PalmFilter, Phase};
    use crate::pen;

    /// `POINTER_FLAG_INRANGE` : le stylet est assez près de l'écran pour être détecté.
    const FLAG_IN_RANGE: u32 = 0x0000_0002;
    /// `POINTER_FLAG_SECONDBUTTON` et `POINTER_FLAG_THIRDBUTTON`.
    const FLAG_SECOND_BUTTON: u32 = 0x0000_0020;
    const FLAG_THIRD_BUTTON: u32 = 0x0000_0040;
    /// `PEN_FLAG_BARREL`, `PEN_FLAG_INVERTED` et `PEN_FLAG_ERASER`.
    const PEN_BARREL: u32 = 0x0000_0001;
    const PEN_ERASER_END: u32 = 0x0000_0002 | 0x0000_0004;

    static FILTER: LazyLock<Mutex<PalmFilter>> = LazyLock::new(|| Mutex::new(PalmFilter::new()));
    static ENABLED: AtomicBool = AtomicBool::new(true);

    /// Active ou coupe le rejet de la paume (réglage de l'utilisateur).
    pub fn set_enabled(enabled: bool) {
        ENABLED.store(enabled, Ordering::Relaxed);
    }

    /// Relève les boutons et l'extrémité gomme du stylet, que `winit` ne transmet pas.
    fn note_pen(id: u32, flags: u32, down: bool) {
        // SAFETY : une structure C de nombres et de poignées ; tout à zéro y est valide.
        let mut info: POINTER_PEN_INFO = unsafe { std::mem::zeroed() };
        // SAFETY : `info` est une variable locale valide pour l'écriture.
        let known = unsafe { GetPointerPenInfo(id, &mut info) } != 0;
        let pen_flags = if known { info.penFlags } else { 0 };
        let buttons = pen::Buttons {
            first: pen_flags & PEN_BARREL != 0 || flags & FLAG_SECOND_BUTTON != 0,
            second: flags & FLAG_THIRD_BUTTON != 0,
            eraser: pen_flags & PEN_ERASER_END != 0,
        };
        pen::tracker().pen(Instant::now(), id, buttons, down);
    }

    /// À donner à `EventLoopBuilder::with_msg_hook` : renvoie `true` pour les messages à jeter.
    pub fn handle_message(msg: *const c_void) -> bool {
        if msg.is_null() {
            return false;
        }
        // SAFETY : `winit` passe un pointeur vers le `MSG` qu'il vient de lire ; il reste valide
        // pendant tout l'appel et nous ne le conservons pas.
        let msg = unsafe { &*msg.cast::<MSG>() };
        let phase = match msg.message {
            WM_POINTERDOWN => Phase::Down,
            WM_POINTERUPDATE | WM_POINTERENTER => Phase::Update,
            WM_POINTERUP => Phase::Up,
            WM_POINTERLEAVE => Phase::Gone,
            _ => return false,
        };
        // Mots de `wParam` : identifiant du pointeur (poids faible), drapeaux (poids fort).
        let id = (msg.wParam & 0xFFFF) as u32;
        let flags = ((msg.wParam >> 16) & 0xFFFF) as u32;
        let mut kind = 0;
        // SAFETY : `kind` est une variable locale valide pour l'écriture.
        if unsafe { GetPointerType(id, &mut kind) } == 0 {
            return false;
        }
        let contact = match kind {
            PT_PEN => Contact::Pen,
            PT_TOUCH => Contact::Finger,
            _ => Contact::Other,
        };
        match contact {
            Contact::Pen => note_pen(id, flags, phase == Phase::Down),
            Contact::Finger => pen::tracker().not_a_pen(id),
            Contact::Other => {}
        }
        let Ok(mut filter) = FILTER.lock() else {
            return false;
        };
        filter.enabled = ENABLED.load(Ordering::Relaxed);
        filter.swallow(
            Instant::now(),
            id,
            contact,
            phase,
            flags & FLAG_IN_RANGE != 0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64, start: Instant) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn fingers_write_when_no_pen_is_around() {
        let t0 = Instant::now();
        let mut f = PalmFilter::new();
        assert!(!f.swallow(t0, 1, Contact::Finger, Phase::Down, false));
        assert!(!f.swallow(at(10, t0), 1, Contact::Finger, Phase::Update, false));
        assert!(!f.swallow(at(20, t0), 1, Contact::Finger, Phase::Up, false));
    }

    #[test]
    fn a_palm_landing_near_the_pen_is_dropped_from_start_to_end() {
        let t0 = Instant::now();
        let mut f = PalmFilter::new();
        assert!(!f.swallow(t0, 7, Contact::Pen, Phase::Update, true));
        assert!(f.swallow(at(5, t0), 2, Contact::Finger, Phase::Down, false));
        assert!(f.swallow(at(15, t0), 2, Contact::Finger, Phase::Update, false));
        // Le stylet écrit pendant ce temps : rien n'est jeté.
        assert!(!f.swallow(at(16, t0), 7, Contact::Pen, Phase::Down, true));
        assert!(!f.swallow(at(17, t0), 7, Contact::Pen, Phase::Update, true));
        assert!(f.swallow(at(25, t0), 2, Contact::Finger, Phase::Up, false));
        // Le stylet s'éloigne, le contact est oublié : un doigt est de nouveau accepté.
        f.swallow(at(30, t0), 7, Contact::Pen, Phase::Gone, false);
        assert!(!f.swallow(at(5_000, t0), 2, Contact::Finger, Phase::Down, false));
    }

    #[test]
    fn the_hand_is_still_ignored_just_after_the_pen_leaves() {
        let t0 = Instant::now();
        let mut f = PalmFilter::new();
        f.swallow(t0, 7, Contact::Pen, Phase::Update, true);
        f.swallow(at(100, t0), 7, Contact::Pen, Phase::Gone, false);
        assert!(f.swallow(at(600, t0), 3, Contact::Finger, Phase::Down, false));
        assert!(!f.swallow(at(100 + 1_600, t0), 4, Contact::Finger, Phase::Down, false));
    }

    #[test]
    fn a_finger_down_before_the_pen_keeps_working() {
        let t0 = Instant::now();
        let mut f = PalmFilter::new();
        assert!(!f.swallow(t0, 1, Contact::Finger, Phase::Down, false));
        f.swallow(at(5, t0), 7, Contact::Pen, Phase::Update, true);
        assert!(!f.swallow(at(10, t0), 1, Contact::Finger, Phase::Update, false));
        assert!(!f.swallow(at(20, t0), 1, Contact::Finger, Phase::Up, false));
    }

    #[test]
    fn disabled_filter_and_other_devices_pass() {
        let t0 = Instant::now();
        let mut f = PalmFilter::new();
        f.swallow(t0, 7, Contact::Pen, Phase::Update, true);
        assert!(!f.swallow(t0, 9, Contact::Other, Phase::Down, false));
        f.enabled = false;
        assert!(!f.swallow(t0, 2, Contact::Finger, Phase::Down, false));
    }
}
