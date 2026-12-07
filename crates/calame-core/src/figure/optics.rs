//! Construction géométrique d'une image par des lentilles minces et des miroirs sphériques.
//!
//! Tout se calcule en coordonnées du repère (x vers la droite, y vers le haut), l'axe optique étant
//! l'axe des abscisses. La lumière vient de la gauche. Les conventions sont celles des cours de
//! lycée et de classes préparatoires : grandeurs algébriques, `OA < 0` pour un objet réel,
//! `1/OA' − 1/OA = 1/f'` pour une lentille.
//!
//! Un **miroir** se ramène à une lentille de même distance focale en « dépliant » l'espace : tout
//! ce qui sort de la lentille est ensuite replié de l'autre côté du plan du miroir. Un miroir plan
//! est le cas limite d'une distance focale infinie.

/// Distance focale à partir de laquelle on traite un système comme afocal (miroir plan).
pub const PLANE_FOCAL: f64 = 1.0e9;

/// Lentille ou miroir. `f` est algébrique : positive pour une lentille convergente ou un miroir
/// concave, négative pour une lentille divergente ou un miroir convexe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Optic {
    pub x: f64,
    pub f: f64,
    pub mirror: bool,
}

/// Un segment de rayon, avec la façon de le tracer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: (f64, f64),
    pub b: (f64, f64),
    /// Prolongement fictif (pointillés) : rayon qui ne passe pas réellement par là.
    pub dashed: bool,
    /// Une flèche au milieu indique le sens de la lumière, de `a` vers `b`.
    pub arrow: bool,
}

/// Image d'un objet à travers un élément : flèche de l'axe à `(x, y)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Image {
    pub x: f64,
    pub y: f64,
    /// Réelle (traits pleins) ou virtuelle (pointillés).
    pub real: bool,
    /// Combien d'éléments ont déjà été traversés : sert à noter A', A''…
    pub stage: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Construction {
    pub segs: Vec<Seg>,
    pub images: Vec<Image>,
}

fn seg(a: (f64, f64), b: (f64, f64), dashed: bool, arrow: bool) -> Seg {
    Seg {
        a,
        b,
        dashed,
        arrow,
    }
}

/// Images successives de l'objet `(x, h)` (flèche de hauteur algébrique `h` posée sur l'axe) à
/// travers `optics`, triés par abscisse croissante. Avec `rays`, les rayons principaux de chaque
/// étape sont construits ; `reach` est la longueur dont on prolonge les rayons qui ne finissent pas
/// sur une image réelle.
pub fn construct(object: (f64, f64), optics: &[Optic], rays: bool, reach: f64) -> Construction {
    let mut out = Construction::default();
    let (mut sx, mut sy) = object;
    let mut after = sx;
    let mut traversed = 0;
    for optic in optics {
        // Seuls comptent les éléments que la lumière rencontre ensuite.
        if optic.x <= after + 1e-9 {
            continue;
        }
        let xo = optic.x;
        // Un miroir de distance focale nulle ou infinie est un miroir plan ; une lentille sans
        // distance focale n'a pas de sens : on l'ignore.
        let plane = optic.mirror
            && (optic.f == 0.0 || !optic.f.is_finite() || optic.f.abs() >= PLANE_FOCAL);
        if !plane && (optic.f == 0.0 || !optic.f.is_finite()) {
            continue;
        }
        let f = if plane { PLANE_FOCAL } else { optic.f };
        let s = sx - xo;
        if s.abs() < 1e-9 {
            // Objet posé sur l'élément : pas d'image que l'on sache construire.
            break;
        }
        let inverse = 1.0 / f + 1.0 / s;
        let at_infinity = inverse.abs() < 1e-9;
        let sp = if at_infinity {
            f64::INFINITY
        } else {
            1.0 / inverse
        };
        let yi = if at_infinity { 0.0 } else { sy * sp / s };
        // Sortie d'un miroir : on replie le demi-espace de sortie de l'autre côté du plan.
        let fold = |x: f64| if optic.mirror { 2.0 * xo - x } else { x };
        let source = (sx, sy);
        let virtual_object = s > 0.0;

        if rays {
            // Rayons incidents (côté objet) puis émergents (côté image), tracés pour les trois
            // rayons principaux : parallèle à l'axe, par le centre, par le foyer objet.
            let sign = if f > 0.0 { 1.0 } else { -1.0 };
            let y3 = sy * f / (f + s);
            let third = !plane && (f + s).abs() > 1e-6 * f.abs().max(1.0);
            let mut hits: Vec<((f64, f64), (f64, f64))> = vec![
                // (point d'impact, direction après l'élément, dans l'espace déplié)
                ((xo, sy), (sign * f, -sign * sy)),
                ((xo, 0.0), if virtual_object { (s, sy) } else { (-s, -sy) }),
            ];
            if third {
                hits.push(((xo, y3), (1.0, 0.0)));
            }
            for (hit, direction) in hits {
                // Incident : de la source au point d'impact (en pointillés si l'objet est virtuel).
                if virtual_object {
                    out.segs.push(seg(hit, source, true, false));
                } else {
                    out.segs.push(seg(source, hit, false, true));
                }
                // Émergent : jusqu'à l'image si elle est réelle, sinon sur `reach`.
                let length = direction.0.hypot(direction.1).max(1e-12);
                let unit = (direction.0 / length, direction.1 / length);
                let real_image = !at_infinity && sp > 0.0;
                let end = if real_image {
                    (xo + sp, yi)
                } else if unit.0.abs() > 1e-9 {
                    let t = reach / unit.0.abs();
                    (hit.0 + unit.0 * t, hit.1 + unit.1 * t)
                } else {
                    (hit.0, hit.1)
                };
                out.segs
                    .push(seg((fold(hit.0), hit.1), (fold(end.0), end.1), false, true));
                // Prolongement fictif des rayons divergents jusqu'à l'image virtuelle.
                if !at_infinity && sp < 0.0 {
                    out.segs
                        .push(seg((fold(hit.0), hit.1), (fold(xo + sp), yi), true, false));
                }
            }
        }

        if at_infinity {
            break;
        }
        out.images.push(Image {
            x: fold(xo + sp),
            y: yi,
            real: sp > 0.0,
            stage: traversed,
        });
        // La lumière d'un miroir repart vers la gauche : on s'arrête là.
        if optic.mirror {
            break;
        }
        sx = xo + sp;
        sy = yi;
        after = xo;
        traversed += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens(x: f64, f: f64) -> Optic {
        Optic {
            x,
            f,
            mirror: false,
        }
    }

    fn mirror(x: f64, f: f64) -> Optic {
        Optic { x, f, mirror: true }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn converging_lens_real_inverted_image() {
        // Objet à 2f : image réelle, renversée, de même taille, à 2f derrière la lentille.
        let c = construct((-6.0, 2.0), &[lens(0.0, 3.0)], false, 20.0);
        assert_eq!(c.images.len(), 1);
        let image = c.images[0];
        assert!(near(image.x, 6.0) && near(image.y, -2.0));
        assert!(image.real);
    }

    #[test]
    fn converging_lens_virtual_magnified_image_inside_focal_length() {
        let c = construct((-2.0, 2.0), &[lens(0.0, 3.0)], false, 20.0);
        let image = c.images[0];
        assert!(near(image.x, -6.0) && near(image.y, 6.0), "{image:?}");
        assert!(!image.real);
    }

    #[test]
    fn diverging_lens_always_gives_a_smaller_upright_virtual_image() {
        let c = construct((-6.0, 2.0), &[lens(0.0, -3.0)], false, 20.0);
        let image = c.images[0];
        assert!(near(image.x, -2.0), "{image:?}");
        assert!(near(image.y, 2.0 / 3.0));
        assert!(!image.real);
    }

    #[test]
    fn object_at_the_focus_gives_no_image() {
        let c = construct((-3.0, 1.0), &[lens(0.0, 3.0)], true, 20.0);
        assert!(c.images.is_empty());
        // Les rayons sortent quand même (parallèles) : l'incident et l'émergent.
        assert!(!c.segs.is_empty());
    }

    #[test]
    fn concave_mirror_images_fold_back_in_front() {
        // Objet au centre de courbure (x = -6, C = -2f) : image sur le centre, renversée.
        let c = construct((-6.0, 1.0), &[mirror(0.0, 3.0)], false, 20.0);
        let image = c.images[0];
        assert!(near(image.x, -6.0) && near(image.y, -1.0), "{image:?}");
        assert!(image.real);
        // Dans le foyer : image virtuelle derrière le miroir, droite.
        let c = construct((-1.0, 1.0), &[mirror(0.0, 3.0)], false, 20.0);
        let image = c.images[0];
        assert!(image.x > 0.0 && image.y > 0.0 && !image.real, "{image:?}");
    }

    #[test]
    fn convex_mirror_image_is_virtual_behind_and_smaller() {
        let c = construct((-6.0, 2.0), &[mirror(0.0, -3.0)], false, 20.0);
        let image = c.images[0];
        assert!(image.x > 0.0 && !image.real);
        assert!(image.y > 0.0 && image.y < 2.0);
    }

    #[test]
    fn plane_mirror_is_symmetric() {
        let c = construct((-2.0, 1.0), &[mirror(0.0, 0.0)], true, 20.0);
        let image = c.images[0];
        assert!(near(image.x, 2.0) && near(image.y, 1.0), "{image:?}");
        assert!(!image.real);
        assert!(c
            .segs
            .iter()
            .all(|s| s.a.0.is_finite() && s.b.0.is_finite()));
        assert!(c
            .segs
            .iter()
            .all(|s| s.a.1.is_finite() && s.b.1.is_finite()));
    }

    #[test]
    fn two_lenses_chain_the_images() {
        // Premier image à 6 ; deuxième lentille en 10 (f = 2) : l'image du premier devient l'objet.
        let c = construct((-6.0, 2.0), &[lens(0.0, 3.0), lens(10.0, 2.0)], false, 30.0);
        assert_eq!(c.images.len(), 2);
        let second = c.images[1];
        // s = 6 − 10 = −4 ; 1/s' = 1/2 − 1/4 → s' = 4 ; y' = −2·4/(−4) = 2.
        assert!(near(second.x, 14.0) && near(second.y, 2.0), "{second:?}");
        assert_eq!(second.stage, 1);
    }

    #[test]
    fn elements_behind_the_object_are_ignored() {
        let c = construct((5.0, 1.0), &[lens(0.0, 3.0)], true, 20.0);
        assert!(c.images.is_empty() && c.segs.is_empty());
    }

    #[test]
    fn principal_rays_meet_at_a_real_image() {
        let c = construct((-6.0, 2.0), &[lens(0.0, 4.0)], true, 40.0);
        let image = c.images[0];
        // Chaque rayon émergent d'une image réelle finit sur son sommet.
        let emergent: Vec<&Seg> = c
            .segs
            .iter()
            .filter(|s| !s.dashed && s.a.0 >= 0.0)
            .collect();
        assert_eq!(emergent.len(), 3);
        for s in emergent {
            assert!(near(s.b.0, image.x) && near(s.b.1, image.y), "{s:?}");
        }
    }
}
