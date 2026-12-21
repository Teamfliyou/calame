# Journal des modifications

Le format suit [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/), et le projet suit le
[versionnage sémantique](https://semver.org/lang/fr/).

## [1.10.1]

### Modifié
- Une droite reconnue pendant un maintien reste ajustable : son extrémité suit le stylet jusqu'au
  relâchement, et se cale tous les 15°.

## [1.10.0]

### Ajouté
- **Défilement au bord de l'écran** : en écrivant près d'un bord, la page défile toute seule dans
  cette direction, sans toucher au pavé tactile. La vitesse croît avec la proximité du bord, un
  simple frôlement ne déclenche rien, et le trait se prolonge sous le stylet pendant le défilement.
  Le menu « Défilement au bord de l'écran » (Réglages ou menu **…**) règle la vitesse : désactivé,
  lent, normal (par défaut) ou rapide.

## [1.9.0]

### Ajouté
- **Écran tactile** : deux doigts zooment, dézooment et déplacent la page. Dès qu'un stylet a
  servi, un doigt seul fait défiler et le stylet écrit ; la case « Le doigt déplace la page »
  (Réglages ou menu **…**) change ce choix.
- **Boutons du stylet** (Windows) : le premier bouton gomme et le second déplace la page, le temps
  qu'il est tenu. Le menu « Boutons du stylet » permet de choisir : gomme, lasso, déplacer la page,
  annuler ou rien.
- **Stylet retourné** : le côté gomme efface.
- Le **clic droit** et le **clic molette**, que beaucoup de tablettes graphiques envoient pour
  leurs boutons, suivent les mêmes réglages.

### Corrigé
- Un second doigt posé pendant un trait ne fait plus sauter le trait d'un doigt à l'autre.

### Modifié
- Un clic droit maintenu sur la page gomme (réglable dans « Boutons du stylet »).

## [1.8.0]

### Modifié
- **Le format « ∞ | A4 » est propre à chaque page** : le curseur ne change plus que la page ouverte,
  et chaque page retrouve son format quand on y revient. Une nouvelle page prend le format de la
  page où l'on était.
- Les pages déjà écrites reçoivent leur format à leur première ouverture : infinie si le contenu
  dépasse la feuille A4, sinon l'ancien réglage commun.

## [1.7.0]

### Ajouté
- **Graphiques** : un bouton du dock ouvre une fenêtre avec aperçu. On y tape des fonctions
  `y = f(x)` (au clavier ou avec les touches à l'écran) et on règle le repère : axes x et y,
  quadrillage, cadre, repère orthonormé, bornes, noms des axes, taille.
- **Optique** : lentilles convergentes et divergentes, miroirs concave, convexe et plan, objet,
  écran ; l'image et les trois rayons principaux se construisent seuls.
- Aussi : points, textes et vecteurs dans le repère.
- Une figure posée se déplace et s'agrandit au lasso, se rouvre avec **Modifier**, et s'exporte
  en PDF, PNG et SVG.

### Corrigé
- La touche « effacer » du panneau de saisie Grafcet s'affichait comme un carré vide.

### À savoir
- Les versions antérieures ne peuvent pas ouvrir une page qui contient un graphique.

## [1.6.1]

### Corrigé
- **Écriture lissée** : le bord des traits n'est plus en escalier à l'écran, et le tremblement dû
  aux pixels est gommé, à l'écran comme à l'export. Les notes déjà écrites en profitent aussi.

## [1.6.0]

### Ajouté
- **Rejet de la paume** (Windows) : tant que le stylet est près de l'écran, les doigts et la paume
  n'écrivent plus, ne déplacent plus la page et ne la zooment plus par erreur. Sans stylet, le
  doigt écrit comme avant. Une case « Rejet de la paume » dans Réglages et dans le menu **…** de
  l'éditeur le coupe au besoin.
- **Importer depuis OneNote** (Réglages) : importe les carnets ouverts dans OneNote de bureau.
  Chaque carnet devient un cahier de la matière « OneNote », les groupes de sections et les
  sections deviennent des dossiers, chaque page OneNote devient une page (l'écriture manuscrite
  y est visible, en fond de page, et on peut écrire par-dessus). Une fenêtre montre l'avancement ;
  l'import se fait en fond, on peut continuer à écrire. Une page déjà importée n'est pas
  réimportée.

## [1.5.0]

### Ajouté
- **Changer de page depuis la barre du haut** : un sélecteur « ‹ 3 / 6 › » passe à la page
  précédente ou suivante ; sur la dernière page, la flèche de droite devient « + » et ajoute une
  page à la suite. Un clic sur le numéro ouvre la liste des pages du cahier.
- **Bandeau des matières**, sous la barre du haut : un clic sur une matière ouvre une fenêtre
  flottante avec ses cahiers, pour passer de l'un à l'autre sans revenir à la bibliothèque.

## [1.4.0]

### Ajouté
- **Grafcet au stylet, même en mode dessin** : un toucher bref sur une transition (sa barre, sa
  condition ou la liaison qui y mène), une étape, une action ou un renvoi ouvre sa saisie, avec le
  stylo comme avec le surligneur. Un trait qui bouge reste un trait.
- **Panneau de saisie** avec un clavier utilisable sans clavier physique : fronts, complément, ET,
  OU, parenthèses, temporisation, variables de la page et chiffres ; le grafcet suit la saisie en
  direct.
- **Fronts montants et descendants** (`↑a`, `↓a`) et **compléments surlignés** dans les
  réceptivités.
- **Actions conditionnelles**, actions à l'activation ou à la désactivation, et plusieurs actions à
  la suite sur une même étape.
- **Divergences et convergences en OU et en ET** construites d'un geste : toucher une étape crée les
  branches, toucher la barre en ajoute une, glisser sous les branches les réunit.
- Les transitions sans condition sont signalées quand l'outil Grafcet est choisi.

### Modifié
- Une étape posée sous une barre de divergence ou de convergence y est reliée.
- Dans une réceptivité, « . » et « * » s'écrivent « · ».

## [1.3.0]

### Ajouté
- **Outil Grafcet** (touche G) : étapes initiales et normales numérotées automatiquement,
  transitions avec leur réceptivité, actions, renvois, liaisons, liaisons orientées et
  divergences en OU et en ET. Un symbole posé sous un autre s'y relie, la transition manquante
  s'insère entre deux étapes, et un aperçu montre où le clic posera le symbole.
- **Mise à jour automatique** (Windows, version installée) : Calame signale une nouvelle version au
  démarrage, la télécharge, vérifie sa signature, l'installe et redémarre. Aussi dans les menus :
  « Rechercher une mise à jour ».

### Format
- Les pages qui contiennent un grafcet ne s'ouvrent pas avec les versions précédentes.

## [1.2.0]

### Ajouté
- **Curseur « ∞ | A4 » dans la barre du haut** : page infinie (la feuille grandit avec le contenu) ou feuille
  A4 fixe, dans laquelle on n'écrit pas hors de la feuille. Le choix est enregistré.

### Modifié
- Les publications GitHub se font automatiquement (Windows) à chaque envoi d'une nouvelle version sur `main`.

## [1.1.0]

### Ajouté
- **Images sur la page** : Ctrl+V colle une image du presse-papiers (capture d'écran, image copiée
  depuis une autre application), et une image PNG ou JPEG peut être déposée sur la fenêtre. Elle se
  déplace, se redimensionne et pivote au lasso (un clic suffit à la sélectionner), et suit la page à
  l'export et dans les miniatures.
- **Imprimer** (Ctrl+P, bouton Exporter, palette) : ouvre le PDF, découpé en feuilles A4, dans le
  lecteur de PDF du système.
- **Barre d'outils** : six positions au choix (haut ou bas, à gauche, au centre ou à droite), dans
  les réglages et le menu « … » de l'éditeur.
- **Raccourcis des outils personnalisables** (Réglages → « Raccourcis des outils… ») : on clique sur
  un outil ou un stylo de la trousse, puis on tape la touche ou la combinaison voulue. Les
  info-bulles du bandeau affichent le raccourci choisi.
- Coller un texte copié ailleurs crée une zone de texte. Copier une sélection la met aussi en image
  dans le presse-papiers du système, pour la coller dans une autre application.

### Corrigé
- Copier-coller : Ctrl+V ne faisait rien quand le presse-papiers de Windows ne contenait pas de texte.
- PDF : une page qui dépasse le format A4 est découpée en feuilles A4, au lieu de donner une seule
  feuille géante. Un peu trop large, elle est réduite à la largeur de la feuille ; plus large que
  haute, elle passe en A4 paysage.
- Un trait proche du bord de la feuille ne l'agrandit plus : la page reste au format A4.
- Windows : plus de fenêtre de console à côté de l'application.

### Format
- Schéma 4 (table `page_assets`). La mise à jour est automatique, mais une bibliothèque ouverte par
  cette version ne s'ouvre plus avec les versions précédentes.

## [1.0.1]

### Corrigé
- Dans la barre latérale d'un cahier, cliquer sur une page l'ouvre de nouveau (on pouvait seulement
  la déplacer, sans pouvoir revenir à une page précédente).

## [1.0.0] — « l'encre d'abord »

Nouvelle interface, d'après les maquettes de `docs/refonte-ux`. Aucune fonction n'a été retirée : seule
leur présentation change.

### Apparence
- Palette « l'encre d'abord » : encre bleue `#2340C4`, safran pour la mise en avant, gris bleutés ;
  thème sombre repensé. Huit couleurs de couverture (Encre, Nuit, Brique, Safran, Sauge, Prune, Lagon,
  Kraft), texte choisi d'après le contraste (au moins 4,5:1) ; les anciennes couleurs restent affichées
  telles quelles.
- Polices **Instrument Sans** (interface) et **Bricolage Grotesque** (titres), sous licence OFL,
  intégrées au programme (`assets/fonts`).
- Icônes reprises des tracés des maquettes (lecteur de tracés SVG intégré), trait de 1,8 px à bouts
  ronds ; cibles cliquables d'au moins 40 px (44 px dans le dock).

### Bibliothèque
- Barre latérale : recherche, Accueil, Récents, Favoris, Corbeille, matières avec leur nombre de
  cahiers, Réglages et thème.
- Accueil : date et salutation, **Reprendre là où vous étiez** (miniature réelle de la dernière page
  modifiée), **Note rapide** (Ctrl N), zone de dépôt de PDF (glisser-déposer sur la fenêtre), pages
  récentes, couvertures des cahiers filtrables par matière (nombre de pages, date de modification).
- Cahiers favoris ; corbeille affichée dans la bibliothèque.
- Feuille **Nouveau cahier** avec aperçu en direct : titre, matière, couverture et **papier**, qui
  devient le fond des nouvelles pages du cahier.

### Éditeur
- Barre du haut : retour, sommaire, chemin Matière / Cahier / Page, « ✓ Enregistré », annuler,
  rétablir, recherche, mode concentration, menu « … » (anciens menus Fichier et Affichage), Exporter
  (page ou cahier).
- Sommaire avec miniatures des pages, dossiers repliables, vue **Aperçu** en grille, boutons « + Page »
  et « + Dossier » ; glisser-déposer et menus contextuels conservés.
- Page centrée sur un bureau à points, avec ombre portée ; pastille de zoom « − 100 % + ».
- **Dock d'outils flottant** (stylo, surligneur, gomme, lasso, texte, pipette, instruments), **trousse**
  de stylos préréglés enregistrée, interrupteur « Formes auto », **bulle de réglages** au second clic
  (palette, HSV, hexadécimal, épaisseur, gomme, instruments).
- Sélection au lasso : cadre en pointillés, barre flottante (couleur, dupliquer, couper, **Redresser
  les formes**, supprimer).
- **Mode concentration** (F11) : plein écran sombre, mini-dock ; les encres foncées sont éclaircies à
  l'affichage sans modifier la page.
- **Palette Ctrl K** : recherche sur les noms (sans tenir compte des accents), filtres, résultats
  groupés avec miniatures, commandes des menus, navigation au clavier.
- Raccourcis d'outils : P, H, E, L, T, I, R ; Ctrl E exporte la page en PDF.

### Technique
- `calame-storage` : `Store::page_timestamps` (date de modification des pages) ; nouvelles couleurs
  par défaut des matières.
- Réglages enregistrés : trousse (`pens`), cahiers favoris, papier de chaque cahier, cahier des notes
  rapides.
- Dépendance `chrono` pour l'heure locale.

## [0.2.0] — nouvelle interface

### Interface repensée dans l'esprit des interfaces Apple
- **Écran d'accueil : la bibliothèque.** Chaque matière est une étagère de cahiers affichés comme des
  couvertures colorées ; on choisit un cahier pour l'ouvrir, ou l'on en crée un (le premier lancement
  n'ajoute plus de contenu d'exemple).
- Création et modification d'une matière ou d'un cahier dans une feuille : nom, couleur parmi douze
  couleurs système, pictogramme. Un nouveau cahier s'ouvre avec sa première page.
- **Barre d'outils en icônes** dessinées en vectoriel (stylo, surligneur, gommes, lasso, texte,
  pipette, instruments, formes automatiques, annuler, rétablir, recentrer), avec infobulles ; les
  réglages de l'outil actif (couleurs, épaisseur en pastilles, actions sur la sélection, instruments)
  s'affichent sur une seconde ligne discrète.
- **Sous-matières bien visibles** : boutons « Page » et « Sous-matière » en bas du sommaire du
  cahier, avec l'indication de l'endroit où l'élément sera ajouté ; elles s'imbriquent sans limite.
- Thème clair et sombre aux couleurs système (bleu d'action, fonds groupés, séparateurs fins), menu
  Affichage (thème, sommaire, recentrer), recherche dans la bibliothèque et dans un cahier.
- Les pictogrammes de matière sont des icônes vectorielles ; les anciens émojis sont conservés ou
  traduits.

### Technique
- `calame-core` : `LibraryTree::first_page_in`, `notebook_of` et `page_count`.

## [0.1.0] — première version publique

### Bibliothèque
- Matières, cahiers, sous-dossiers imbriqués sans limite et pages ; nom, couleur et icône des matières.
- Créer, renommer, dupliquer, réordonner, déplacer par glisser-déposer, corbeille avec restauration.
- Recherche par nom ; enregistrement automatique ; stockage SQLite local documenté.

### Dessin
- Canevas vectoriel à zoom et défilement illimités, page infinie en hauteur.
- Stylo sensible à la pression (lissage Catmull-Rom, coins vifs conservés), surligneur.
- Gomme de trait entier et gomme de zone ; lasso (déplacer, redimensionner, pivoter, copier, couper,
  coller, supprimer, recolorer) ; zones de texte ; pipette.
- Couleurs : palette, favoris, sélecteur HSV, saisie hexadécimale. Annuler/rétablir illimités.
- Règle graduée, équerres 45° et 30°/60°, rapporteur, compas : le trait se cale sur leur bord.
- Reconnaissance de formes locale (droite, cercle, ellipse, rectangle, carré, triangle, flèche,
  polygone, courbe lissée) par maintien du stylet ou bouton ; un Ctrl+Z rend le trait d'origine.

### Pages, PDF et export
- Fonds de page : uni, petits et grands carreaux, lignes, pointillés, isométrique, image.
- Import d'un PDF pour l'annoter (rendu en Rust pur) ; import d'images en fond.
- Export d'une page, d'un cahier, d'un dossier ou d'une matière en PDF vectoriel, PNG ou SVG.
- Sauvegarde et restauration complète de la bibliothèque (fichier zip).

### Performances
- Cache de rendu des traits et masquage de ce qui est hors écran : sur une page de 5 000 traits, le
  calcul de ce qu'il faut dessiner prend moins d'une milliseconde par image, et la gomme moins d'une
  milliseconde par échantillon (mesures et limites dans [docs/architecture.md](docs/architecture.md)).
  Le temps de dessin sur le processeur graphique n'est pas mesuré.
- Les SVG exportés ne gardent plus les points invisibles d'un trait.

### Limites connues
- Pas d'accès natif au stylet : le bouton du stylet, l'extrémité gomme, l'inclinaison et le rejet de
  la paume ne sont pas pris en charge (voir [docs/stylet.md](docs/stylet.md)).
- Reconnaissance d'écriture manuscrite non commencée.
- Installeurs non signés ; paquets macOS sous forme d'archive seulement.
