//! Écriture des réceptivités et des conditions d'un grafcet (CEI 60848) : fronts montants et
//! descendants, compléments surlignés, ET (`·`) et OU (`+`).
//!
//! Saisie au clavier : `^a` ou `↑a` (front montant), `_a` ou `↓a` (front descendant), `/a` ou `!a`
//! (complément), `.` ou `*` (ET), `+` (OU). Les flèches et les barres sont tracées en traits : elles
//! ne dépendent d'aucune police.

use crate::geometry::Point2;

/// Largeur d'un texte en unités de page, pour un corps donné.
pub type Measure<'a> = dyn Fn(&str, f32) -> f32 + 'a;

/// Expression mise en page. L'origine est à gauche, au milieu de la ligne.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Formula {
    /// Morceaux de texte et abscisse de leur bord gauche.
    pub runs: Vec<(f32, String, f32)>,
    /// Traits des flèches et des barres de complément.
    pub lines: Vec<(Point2, Point2)>,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Space,
    And,
    Or,
    Open,
    Close,
    Rise,
    Fall,
    Not,
}

fn tokenize(expr: &str) -> Vec<Token> {
    let chars: Vec<char> = expr.chars().collect();
    let mut out: Vec<Token> = Vec::new();
    let mut word = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let previous = i.checked_sub(1).and_then(|j| chars.get(j)).copied();
        let next = chars.get(i + 1).copied();
        // Début d'un terme : rien devant, ou un opérateur, ou une espace.
        let starts_term = word.is_empty()
            && !matches!(out.last(), Some(Token::Word(_) | Token::Close))
            || previous.is_some_and(char::is_whitespace)
                && next.is_some_and(|n| !n.is_whitespace());
        let token = match c {
            '^' | '↑' => Some(Token::Rise),
            '↓' => Some(Token::Fall),
            '_' if starts_term => Some(Token::Fall),
            '!' | '¬' => Some(Token::Not),
            // Ailleurs, « / » reste un caractère : temporisation « 5s/X1 ».
            '/' if starts_term => Some(Token::Not),
            '(' => Some(Token::Open),
            ')' => Some(Token::Close),
            '*' | '&' | '·' => Some(Token::And),
            // Entre deux chiffres, le point est une virgule décimale.
            '.' if !(previous.is_some_and(|p| p.is_ascii_digit())
                && next.is_some_and(|n| n.is_ascii_digit())) =>
            {
                Some(Token::And)
            }
            '+' => Some(Token::Or),
            c if c.is_whitespace() => Some(Token::Space),
            _ => None,
        };
        match token {
            Some(token) => {
                if !word.is_empty() {
                    out.push(Token::Word(std::mem::take(&mut word)));
                }
                out.push(token);
            }
            None => word.push(c),
        }
    }
    if !word.is_empty() {
        out.push(Token::Word(word));
    }
    // Les espaces ne comptent qu'entre deux termes : les opérateurs règlent les leurs.
    let mut clean: Vec<Token> = Vec::with_capacity(out.len());
    for (i, token) in out.iter().enumerate() {
        if *token == Token::Space {
            let before = matches!(clean.last(), Some(Token::Word(_) | Token::Close));
            let after = out[i + 1..].iter().find(|t| **t != Token::Space);
            let after = matches!(
                after,
                Some(Token::Word(_) | Token::Open | Token::Rise | Token::Fall | Token::Not)
            );
            if !(before && after) {
                continue;
            }
        }
        clean.push(token.clone());
    }
    clean
}

struct Layout<'a, 'm> {
    tokens: Vec<Token>,
    next: usize,
    size: f32,
    measure: &'a Measure<'m>,
    pending: String,
    x: f32,
    out: Formula,
}

impl Layout<'_, '_> {
    fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.pending);
        let width = (self.measure)(&text, self.size);
        self.out.runs.push((self.x, text, width));
        self.x += width;
    }

    /// Place le jeton suivant. Renvoie le nombre de barres de complément empilées qu'il contient.
    fn token(&mut self) -> u32 {
        let Some(token) = self.tokens.get(self.next).cloned() else {
            return 0;
        };
        self.next += 1;
        match token {
            Token::Word(word) => self.pending.push_str(&word),
            Token::Space => self.pending.push(' '),
            Token::And => self.pending.push('·'),
            Token::Or => {
                let left = self.next >= 2;
                let right = self.next < self.tokens.len();
                self.pending
                    .push_str(if left && right { " + " } else { "+" });
            }
            Token::Open => {
                self.pending.push('(');
                let mut depth = 0;
                while let Some(t) = self.tokens.get(self.next) {
                    let closing = *t == Token::Close;
                    depth = depth.max(self.token());
                    if closing {
                        break;
                    }
                }
                return depth;
            }
            Token::Close => self.pending.push(')'),
            Token::Rise => self.arrow(true),
            Token::Fall => self.arrow(false),
            Token::Not => {
                self.flush();
                let start = self.x;
                // Le complément porte sur le terme entier : fronts compris.
                let mut depth = 0;
                while matches!(self.tokens.get(self.next), Some(Token::Rise | Token::Fall)) {
                    depth = depth.max(self.token());
                }
                if !matches!(
                    self.tokens.get(self.next),
                    Some(Token::And | Token::Or | Token::Close | Token::Space)
                ) {
                    depth = depth.max(self.token());
                }
                self.flush();
                // Sans terme à couvrir (saisie en cours), une courte barre reste visible.
                if self.x <= start {
                    self.x = start + self.size * 0.5;
                }
                let y = -self.size * (0.6 + 0.17 * depth as f32);
                self.out
                    .lines
                    .push((Point2::new(start, y), Point2::new(self.x, y)));
                return depth + 1;
            }
        }
        0
    }

    fn arrow(&mut self, up: bool) {
        self.flush();
        let s = self.size;
        let center = self.x + s * 0.27;
        let (tail, tip) = if up {
            (s * 0.38, -s * 0.40)
        } else {
            (-s * 0.40, s * 0.38)
        };
        let back = if up { s * 0.22 } else { -s * 0.22 };
        let tip_point = Point2::new(center, tip);
        self.out.lines.push((Point2::new(center, tail), tip_point));
        for side in [-1.0, 1.0] {
            self.out
                .lines
                .push((tip_point, Point2::new(center + side * s * 0.17, tip + back)));
        }
        self.x += s * 0.56;
    }
}

/// Met en page `expr` au corps `size`.
pub fn layout(expr: &str, size: f32, measure: &Measure<'_>) -> Formula {
    let mut state = Layout {
        tokens: tokenize(expr),
        next: 0,
        size,
        measure,
        pending: String::new(),
        x: 0.0,
        out: Formula::default(),
    };
    while state.next < state.tokens.len() {
        state.token();
    }
    state.flush();
    state.out.width = state.x;
    state.out
}

/// Noms de variables qu'emploie une expression, dans l'ordre d'apparition.
pub fn variables(expr: &str) -> Vec<String> {
    expr.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map(|w| w.trim_start_matches('_'))
        .filter(|w| w.chars().next().is_some_and(char::is_alphabetic))
        .map(str::to_owned)
        .collect()
}

/// Largeur approchée d'un texte, d'après les chasses d'Arial (la police de l'export).
pub fn arial_width(text: &str, size: f32) -> f32 {
    // Caractères ASCII de l'espace au tilde, en millièmes de cadratin.
    const ASCII: [u16; 95] = [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722,
        722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722,
        667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556,
        556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500,
        500, 334, 260, 334, 584,
    ];
    let units: u32 = text
        .chars()
        .map(|c| {
            let base = match c {
                'à' | 'â' | 'ä' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'î' | 'ï' => 'i',
                'ô' | 'ö' => 'o',
                'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                'É' | 'È' | 'Ê' => 'E',
                '·' => '.',
                other => other,
            };
            (base as u32)
                .checked_sub(32)
                .and_then(|i| ASCII.get(i as usize))
                .map_or(556, |w| u32::from(*w))
        })
        .sum();
    units as f32 * size / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(expr: &str) -> String {
        layout(expr, 10.0, &arial_width)
            .runs
            .iter()
            .map(|(_, t, _)| t.as_str())
            .collect()
    }

    fn lines(expr: &str) -> usize {
        layout(expr, 10.0, &arial_width).lines.len()
    }

    #[test]
    fn operators_are_written_the_standard_way() {
        assert_eq!(text("a.b"), "a·b");
        assert_eq!(text("a * b + c"), "a·b + c");
        assert_eq!(text("t > 2.5"), "t > 2.5");
        assert_eq!(text("(a+b).c"), "(a + b)·c");
        assert_eq!(text("pièce présente"), "pièce présente");
    }

    #[test]
    fn edges_are_drawn_as_arrows() {
        // Une flèche : la hampe et deux traits de pointe.
        for expr in ["^a", "↑a", "↓a", "_a"] {
            assert_eq!((text(expr).as_str(), lines(expr)), ("a", 3), "{expr}");
        }
        assert_eq!(lines("^a . _b"), 6);
        // Un souligné au milieu d'un nom en fait partie.
        assert_eq!((text("s_1").as_str(), lines("s_1")), ("s_1", 0));
    }

    #[test]
    fn a_complement_covers_its_term_or_group() {
        let one = layout("/a.b", 10.0, &arial_width);
        assert_eq!(one.lines.len(), 1);
        let (from, to) = one.lines[0];
        assert!(from.y < 0.0 && from.y == to.y);
        assert!((to.x - from.x - arial_width("a", 10.0)).abs() < 0.01);

        let group = layout("/(a+b)", 10.0, &arial_width);
        let (from, to) = group.lines[0];
        assert!((to.x - from.x - group.width).abs() < 0.01);

        // Complément d'un complément : la barre extérieure passe au-dessus.
        let nested = layout("/(/a.b)", 10.0, &arial_width);
        assert!(nested.lines[1].0.y < nested.lines[0].0.y);
        assert_eq!(lines("b./c"), 1);
    }

    #[test]
    fn a_timer_keeps_its_slash() {
        assert_eq!((text("5s/X1").as_str(), lines("5s/X1")), ("5s/X1", 0));
        assert_eq!(text("t1/X2/5s"), "t1/X2/5s");
    }

    #[test]
    fn unfinished_input_never_loops_or_panics() {
        for expr in ["", "/", "^", "(", ")", "/(", "a+", "+", "//", "((a)"] {
            let _ = layout(expr, 10.0, &arial_width);
        }
    }

    #[test]
    fn variables_are_listed() {
        assert_eq!(
            variables("↑dcy·/a0 + _b1 + 5s/X1"),
            ["dcy", "a0", "b1", "X1"]
        );
    }
}
