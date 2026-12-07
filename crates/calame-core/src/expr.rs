//! Expressions mathématiques à une variable : `2x^2 - 3`, `sin(x)/x`, `√x`, `e^-x`…
//!
//! Sert à tracer les courbes d'un graphique. Le texte est celui qu'on tape au clavier (ou avec le
//! clavier à l'écran) : multiplication implicite (`2x`, `3sin x`, `x(x+1)`), puissances (`x^2`, `x²`),
//! virgule décimale, `y =` ou `f(x) =` en tête facultatif.
//!
//! ```text
//! somme   := produit (('+' | '-') produit)*
//! produit := unaire (('*' | '/') unaire | unaire)*      -- le second cas : multiplication implicite
//! unaire  := ('-' | '+') unaire | puissance
//! puissance := atome ('^' unaire)?                       -- associative à droite
//! atome   := nombre | x | pi | e | fonction atome | '(' somme ')' | '|' somme '|'
//! ```

use std::fmt;

/// Profondeur maximale de parenthèses : évite de saturer la pile sur un texte absurde.
const MAX_DEPTH: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Func {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Exp,
    Ln,
    Log10,
    Log2,
    Sqrt,
    Cbrt,
    Abs,
    Floor,
    Ceil,
    Round,
    Sign,
}

impl Func {
    fn apply(self, v: f64) -> f64 {
        match self {
            Self::Sin => v.sin(),
            Self::Cos => v.cos(),
            Self::Tan => v.tan(),
            Self::Asin => v.asin(),
            Self::Acos => v.acos(),
            Self::Atan => v.atan(),
            Self::Sinh => v.sinh(),
            Self::Cosh => v.cosh(),
            Self::Tanh => v.tanh(),
            Self::Exp => v.exp(),
            Self::Ln => v.ln(),
            Self::Log10 => v.log10(),
            Self::Log2 => v.log2(),
            Self::Sqrt => v.sqrt(),
            Self::Cbrt => v.cbrt(),
            Self::Abs => v.abs(),
            Self::Floor => v.floor(),
            Self::Ceil => v.ceil(),
            Self::Round => v.round(),
            Self::Sign => {
                if v == 0.0 {
                    0.0
                } else {
                    v.signum()
                }
            }
        }
    }
}

/// Noms reconnus, du plus long au plus court : « sinh » doit passer avant « sin ».
const NAMES: &[(&str, Word)] = &[
    ("arcsin", Word::Func(Func::Asin)),
    ("arccos", Word::Func(Func::Acos)),
    ("arctan", Word::Func(Func::Atan)),
    ("floor", Word::Func(Func::Floor)),
    ("round", Word::Func(Func::Round)),
    ("sinh", Word::Func(Func::Sinh)),
    ("cosh", Word::Func(Func::Cosh)),
    ("tanh", Word::Func(Func::Tanh)),
    ("asin", Word::Func(Func::Asin)),
    ("acos", Word::Func(Func::Acos)),
    ("atan", Word::Func(Func::Atan)),
    ("sqrt", Word::Func(Func::Sqrt)),
    ("cbrt", Word::Func(Func::Cbrt)),
    ("ceil", Word::Func(Func::Ceil)),
    ("sign", Word::Func(Func::Sign)),
    ("log10", Word::Func(Func::Log10)),
    ("log2", Word::Func(Func::Log2)),
    ("sin", Word::Func(Func::Sin)),
    ("cos", Word::Func(Func::Cos)),
    ("tan", Word::Func(Func::Tan)),
    ("exp", Word::Func(Func::Exp)),
    ("abs", Word::Func(Func::Abs)),
    ("log", Word::Func(Func::Log10)),
    ("ln", Word::Func(Func::Ln)),
    ("pi", Word::Pi),
    ("x", Word::X),
    ("e", Word::E),
    ("π", Word::Pi),
    ("√", Word::Func(Func::Sqrt)),
    ("∛", Word::Func(Func::Cbrt)),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Word {
    Func(Func),
    X,
    Pi,
    E,
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Word(Word),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Open,
    Close,
    Bar,
}

/// Erreur de lecture, avec un message à montrer tel quel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError(pub String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn fail<T>(message: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError(message.into()))
}

fn tokenize(text: &str) -> Result<Vec<Token>, ParseError> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '0'..='9' | '.' | ',' => {
                let start = i;
                let mut dots = 0;
                while i < chars.len()
                    && (chars[i].is_ascii_digit() || matches!(chars[i], '.' | ','))
                {
                    dots += usize::from(matches!(chars[i], '.' | ','));
                    i += 1;
                }
                let raw: String = chars[start..i]
                    .iter()
                    .map(|&c| if c == ',' { '.' } else { c })
                    .collect();
                if dots > 1 {
                    return fail(format!("Nombre illisible : {raw}"));
                }
                match raw.parse::<f64>() {
                    Ok(n) => out.push(Token::Number(n)),
                    Err(_) => return fail(format!("Nombre illisible : {raw}")),
                }
            }
            '+' => {
                out.push(Token::Plus);
                i += 1;
            }
            '-' | '−' | '–' => {
                out.push(Token::Minus);
                i += 1;
            }
            '*' | '×' | '·' | '⋅' => {
                out.push(Token::Star);
                i += 1;
            }
            '/' | '÷' => {
                out.push(Token::Slash);
                i += 1;
            }
            '^' => {
                out.push(Token::Caret);
                i += 1;
            }
            '(' | '[' => {
                out.push(Token::Open);
                i += 1;
            }
            ')' | ']' => {
                out.push(Token::Close);
                i += 1;
            }
            '|' => {
                out.push(Token::Bar);
                i += 1;
            }
            '²' | '³' => {
                out.push(Token::Caret);
                out.push(Token::Number(if c == '²' { 2.0 } else { 3.0 }));
                i += 1;
            }
            _ => {
                // Un mot : on le découpe en noms connus (« sinx » donne sin, x ; « xe » donne x, e).
                let rest: String = chars[i..].iter().collect::<String>().to_lowercase();
                let found = NAMES.iter().find(|(name, _)| rest.starts_with(name));
                match found {
                    Some((name, word)) => {
                        out.push(Token::Word(*word));
                        i += name.chars().count();
                    }
                    None => {
                        let shown: String = chars[i..]
                            .iter()
                            .take_while(|c| c.is_alphabetic())
                            .collect();
                        return if shown.is_empty() {
                            fail(format!("Caractère inattendu : {c}"))
                        } else {
                            fail(format!("Mot inconnu : {shown}"))
                        };
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Arbre d'une expression.
#[derive(Clone, Debug, PartialEq)]
enum Node {
    Num(f64),
    X,
    Neg(Box<Node>),
    Add(Box<Node>, Box<Node>),
    Sub(Box<Node>, Box<Node>),
    Mul(Box<Node>, Box<Node>),
    Div(Box<Node>, Box<Node>),
    Pow(Box<Node>, Box<Node>),
    Call(Func, Box<Node>),
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn take(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return fail("Expression trop imbriquée");
        }
        Ok(())
    }

    fn sum(&mut self) -> Result<Node, ParseError> {
        let mut left = self.product()?;
        loop {
            match self.peek() {
                Some(Token::Plus) => {
                    self.at += 1;
                    left = Node::Add(left.into(), self.product()?.into());
                }
                Some(Token::Minus) => {
                    self.at += 1;
                    left = Node::Sub(left.into(), self.product()?.into());
                }
                _ => return Ok(left),
            }
        }
    }

    /// Faut-il lire une multiplication implicite : le mot suivant commence-t-il un facteur ?
    fn starts_factor(&self) -> bool {
        match self.peek() {
            Some(Token::Number(_) | Token::Word(_) | Token::Open) => true,
            // Une barre ouvre une valeur absolue seulement s'il y a de quoi la fermer plus loin.
            Some(Token::Bar) => false,
            _ => false,
        }
    }

    fn product(&mut self) -> Result<Node, ParseError> {
        let mut left = self.unary()?;
        loop {
            match self.peek() {
                Some(Token::Star) => {
                    self.at += 1;
                    left = Node::Mul(left.into(), self.unary()?.into());
                }
                Some(Token::Slash) => {
                    self.at += 1;
                    left = Node::Div(left.into(), self.unary()?.into());
                }
                _ if self.starts_factor() => {
                    left = Node::Mul(left.into(), self.unary()?.into());
                }
                _ => return Ok(left),
            }
        }
    }

    fn unary(&mut self) -> Result<Node, ParseError> {
        match self.peek() {
            Some(Token::Minus) => {
                self.at += 1;
                self.enter()?;
                let inner = self.unary();
                self.depth -= 1;
                Ok(Node::Neg(inner?.into()))
            }
            Some(Token::Plus) => {
                self.at += 1;
                self.enter()?;
                let inner = self.unary();
                self.depth -= 1;
                inner
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> Result<Node, ParseError> {
        let base = self.atom()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.at += 1;
            self.enter()?;
            let exponent = self.unary();
            self.depth -= 1;
            return Ok(Node::Pow(base.into(), exponent?.into()));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<Node, ParseError> {
        match self.take() {
            Some(Token::Number(n)) => Ok(Node::Num(n)),
            Some(Token::Word(Word::X)) => Ok(Node::X),
            Some(Token::Word(Word::Pi)) => Ok(Node::Num(std::f64::consts::PI)),
            Some(Token::Word(Word::E)) => Ok(Node::Num(std::f64::consts::E)),
            Some(Token::Word(Word::Func(func))) => {
                // `sin(x)`, `sin x` ou `sin 2x` : l'argument est la puissance qui suit.
                self.enter()?;
                let arg = if matches!(self.peek(), Some(Token::Open)) {
                    self.atom()
                } else {
                    self.func_operand()
                };
                self.depth -= 1;
                Ok(Node::Call(func, arg?.into()))
            }
            Some(Token::Open) => {
                self.enter()?;
                let inner = self.sum();
                self.depth -= 1;
                let inner = inner?;
                match self.take() {
                    Some(Token::Close) => Ok(inner),
                    _ => fail("Parenthèse fermante manquante"),
                }
            }
            Some(Token::Bar) => {
                self.enter()?;
                let inner = self.sum();
                self.depth -= 1;
                let inner = inner?;
                match self.take() {
                    Some(Token::Bar) => Ok(Node::Call(Func::Abs, inner.into())),
                    _ => fail("Barre de valeur absolue non refermée"),
                }
            }
            Some(Token::Close) => fail("Parenthèse fermante en trop"),
            Some(_) => fail("Un nombre ou x est attendu ici"),
            None => fail("L'expression est incomplète"),
        }
    }

    /// Argument d'une fonction écrite sans parenthèses : un nombre, x, ou une autre fonction, avec
    /// sa puissance (`sin x^2` vaut `sin(x²)`).
    fn func_operand(&mut self) -> Result<Node, ParseError> {
        match self.peek() {
            Some(Token::Minus) => {
                self.at += 1;
                Ok(Node::Neg(self.func_operand()?.into()))
            }
            _ => self.power(),
        }
    }
}

/// Une expression lue, prête à être évaluée en autant de points qu'on veut.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    root: Node,
}

impl Expr {
    /// Lit `text`. Un `y =` ou `f(x) =` en tête est ignoré. Un texte vide est une erreur.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let body = match text.split_once('=') {
            Some((head, tail)) if is_head(head) => tail,
            Some(_) => return fail("Écrivez seulement le second membre : y = …"),
            None => text,
        };
        if body.trim().is_empty() {
            return fail("Tapez une expression, par exemple x^2");
        }
        let tokens = tokenize(body)?;
        let mut parser = Parser {
            tokens,
            at: 0,
            depth: 0,
        };
        let root = parser.sum()?;
        match parser.peek() {
            None => Ok(Self { root }),
            Some(Token::Close) => fail("Parenthèse fermante en trop"),
            Some(_) => fail("Un opérateur est attendu ici"),
        }
    }

    /// Valeur en `x` ; `NaN` ou infinie hors du domaine de définition.
    pub fn eval(&self, x: f64) -> f64 {
        eval(&self.root, x)
    }

    /// Vrai si l'expression ne dépend pas de `x` (une droite horizontale).
    pub fn is_constant(&self) -> bool {
        !uses_x(&self.root)
    }
}

/// Le début d'une équation : `y`, `f(x)`, `g(x)`…
fn is_head(head: &str) -> bool {
    let head: String = head.chars().filter(|c| !c.is_whitespace()).collect();
    let head = head.to_lowercase();
    head == "y"
        || (head.len() >= 4
            && head.ends_with("(x)")
            && head[..head.len() - 3].chars().all(char::is_alphabetic))
}

fn uses_x(node: &Node) -> bool {
    match node {
        Node::Num(_) => false,
        Node::X => true,
        Node::Neg(a) | Node::Call(_, a) => uses_x(a),
        Node::Add(a, b) | Node::Sub(a, b) | Node::Mul(a, b) | Node::Div(a, b) | Node::Pow(a, b) => {
            uses_x(a) || uses_x(b)
        }
    }
}

fn eval(node: &Node, x: f64) -> f64 {
    match node {
        Node::Num(n) => *n,
        Node::X => x,
        Node::Neg(a) => -eval(a, x),
        Node::Add(a, b) => eval(a, x) + eval(b, x),
        Node::Sub(a, b) => eval(a, x) - eval(b, x),
        Node::Mul(a, b) => eval(a, x) * eval(b, x),
        Node::Div(a, b) => eval(a, x) / eval(b, x),
        Node::Pow(a, b) => power(eval(a, x), eval(b, x)),
        Node::Call(func, a) => func.apply(eval(a, x)),
    }
}

/// Puissance « de lycée » : `(-8)^(1/3)` vaut -2 ; un exposant entier accepte une base négative.
fn power(base: f64, exponent: f64) -> f64 {
    if base < 0.0 && exponent.fract() != 0.0 {
        // Racine impaire d'un négatif : exposant 1/3, 1/5…
        let inverse = 1.0 / exponent;
        if (inverse.round() - inverse).abs() < 1e-9 && inverse.round() % 2.0 != 0.0 {
            return -(-base).powf(exponent);
        }
    }
    base.powf(exponent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, x: f64) -> f64 {
        Expr::parse(text)
            .unwrap_or_else(|e| panic!("« {text} » devrait se lire : {e}"))
            .eval(x)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert!(close(at("1+2*3", 0.0), 7.0));
        assert!(close(at("(1+2)*3", 0.0), 9.0));
        assert!(close(at("10-4-3", 0.0), 3.0), "gauche à droite");
        assert!(close(at("2^3^2", 0.0), 512.0), "puissance à droite");
        assert!(
            close(at("-x^2", 3.0), -9.0),
            "le moins passe après la puissance"
        );
        assert!(close(at("2^-1", 0.0), 0.5));
        assert!(close(at("8/4/2", 0.0), 1.0));
    }

    #[test]
    fn implicit_multiplication() {
        assert!(close(at("2x", 4.0), 8.0));
        assert!(close(at("2x^2-3x+1", 2.0), 3.0));
        assert!(close(at("x(x+1)", 3.0), 12.0));
        assert!(close(at("(x+1)(x-1)", 3.0), 8.0));
        assert!(close(at("3sin(x)", std::f64::consts::FRAC_PI_2), 3.0));
        assert!(close(at("xe^x", 1.0), std::f64::consts::E));
        assert!(close(at("2pi", 0.0), 2.0 * std::f64::consts::PI));
    }

    #[test]
    fn functions_with_and_without_parentheses() {
        assert!(close(at("sin(pi/2)", 0.0), 1.0));
        assert!(close(at("sin x", std::f64::consts::FRAC_PI_2), 1.0));
        assert!(close(at("sinx", std::f64::consts::FRAC_PI_2), 1.0));
        assert!(close(at("cos 0", 0.0), 1.0));
        assert!(
            close(at("sin x^2", 2.0), 4.0_f64.sin()),
            "l'argument garde sa puissance"
        );
        assert!(close(at("sqrt(16)", 0.0), 4.0));
        assert!(close(at("√x", 9.0), 3.0));
        assert!(close(at("ln(e)", 0.0), 1.0));
        assert!(close(at("log(1000)", 0.0), 3.0));
        assert!(close(at("exp(0)", 0.0), 1.0));
        assert!(close(at("|x|", -4.0), 4.0));
        assert!(close(at("abs(x-5)", 1.0), 4.0));
        assert!(close(at("sinh(0)+cosh(0)", 0.0), 1.0));
        assert!(close(at("arctan(1)", 0.0), std::f64::consts::FRAC_PI_4));
    }

    #[test]
    fn typed_symbols_and_decimals() {
        assert!(close(at("x²", 3.0), 9.0));
        assert!(close(at("x³", 2.0), 8.0));
        assert!(close(at("2×3÷4", 0.0), 1.5));
        assert!(close(at("1,5x", 2.0), 3.0), "virgule décimale");
        assert!(close(at("−x", 2.0), -2.0), "vrai signe moins");
        assert!(close(at("2·x", 5.0), 10.0));
        assert!(close(at("π", 0.0), std::f64::consts::PI));
    }

    #[test]
    fn equation_head_is_ignored() {
        assert!(close(at("y = x+1", 2.0), 3.0));
        assert!(close(at("f(x)=x+1", 2.0), 3.0));
        assert!(close(at("g(x) = 2x", 2.0), 4.0));
        assert!(
            Expr::parse("x = 3").is_err(),
            "x = 3 n'est pas une fonction de x"
        );
        assert!(Expr::parse("1 = 1").is_err());
    }

    #[test]
    fn out_of_domain_gives_nan_or_infinity() {
        assert!(at("sqrt(x)", -1.0).is_nan());
        assert!(at("ln(x)", -1.0).is_nan());
        assert!(at("1/x", 0.0).is_infinite());
        assert!(
            close(at("x^(1/3)", -8.0), -2.0),
            "racine cubique d'un négatif"
        );
        assert!(at("x^0.5", -4.0).is_nan());
        assert!(close(at("x^2", -3.0), 9.0));
    }

    #[test]
    fn constants_do_not_depend_on_x() {
        assert!(Expr::parse("3").is_ok_and(|e| e.is_constant()));
        assert!(Expr::parse("2pi").is_ok_and(|e| e.is_constant()));
        assert!(Expr::parse("x").is_ok_and(|e| !e.is_constant()));
    }

    #[test]
    fn errors_say_what_is_wrong() {
        for bad in [
            "",
            "   ",
            "2+",
            "(1+2",
            "1+2)",
            "2 $ 3",
            "foo(x)",
            "1..2",
            "*3",
            "x y z q w r +",
        ] {
            let error = Expr::parse(bad);
            assert!(error.is_err(), "« {bad} » ne devrait pas se lire");
            assert!(!error.err().map_or(true, |e| e.0.is_empty()));
        }
        assert_eq!(
            Expr::parse("(1+2"),
            Err(ParseError("Parenthèse fermante manquante".into()))
        );
    }

    #[test]
    fn absurd_nesting_is_refused_not_overflowed() {
        let deep = format!("{}1{}", "(".repeat(5000), ")".repeat(5000));
        assert!(Expr::parse(&deep).is_err());
        let minus = format!("{}1", "-".repeat(5000));
        assert!(Expr::parse(&minus).is_err());
    }
}
