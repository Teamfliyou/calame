# Stylet et tablettes : état par plateforme

Ce document dit ce que Calame obtient réellement des stylets, plateforme par plateforme, et ce qui
manque. Il distingue ce qui a été **vérifié** de ce qui est seulement **attendu**.

## Ce qui est utilisé aujourd'hui

Calame reçoit les entrées via `winit` et `egui`. Pour un stylet, les événements arrivent comme des
événements tactiles qui portent une **force** (`Touch::force`), normalisée entre 0 et 1 : c'est la
pression. La souris n'en fournit pas ; on prend alors 0,5.

La pression règle l'épaisseur du stylo (de 25 % à 100 % de l'épaisseur choisie). Le surligneur a une
épaisseur constante.

| Information | Windows | Linux | macOS |
|---|---|---|---|
| Position | Vérifié | Attendu | Attendu |
| Pression | Vérifié sur la machine de développement | Non vérifié | Non vérifié |
| Inclinaison | Non utilisée (toujours absente) | Non utilisée | Non utilisée |
| Boutons du stylet | Gérés (non vérifiés sur matériel) | Non gérés | Non gérés |
| Extrémité gomme | Gérée (non vérifiée sur matériel) | Non gérée | Non gérée |
| Rejet de la paume | Géré (non vérifié sur matériel) | Non géré | Non géré |

« Vérifié » signifie qu'un utilisateur a testé la pression avec un stylet sous Windows 11 et que
l'épaisseur suit bien la pression. Les modèles de stylet et de tablette testés ne sont pas recensés :
si vous essayez Calame avec une Wacom, une Surface Pen ou autre, dites-nous ce qui marche.

## Boutons, gomme et doigts (Windows)

`winit` ne transmet que la position et la pression. Calame lit donc les messages `WM_POINTER*`
(`calame-input::pen`) pour savoir si un contact est un stylet et quels boutons il porte. Le premier
bouton et le côté gomme sont signalés par Windows ; le second bouton ne l'est que par certains
pilotes. Les tablettes qui envoient un clic droit ou un clic molette sont prises en charge aussi.

## Ce qui manque

L'inclinaison n'est pas utilisée. Sous Linux (XInput2, `tablet-v2`) et macOS (`NSEvent`), rien ne
distingue encore un stylet d'un doigt : un contact écrit, deux zooment.

## Rejet de la paume (Windows)

Calame se branche sur la boucle de messages de la fenêtre (`calame-input::palm`) pour lire les
messages `WM_POINTER*`, qui disent si un contact vient d'un stylet ou d'un doigt. Tant qu'un stylet
est dans la zone de détection de l'écran (survol compris), et 1,5 s après qu'il en est sorti, tout
nouveau contact de doigt est jeté avant que l'application ne le voie : il n'écrit pas, ne déplace
pas la page et ne fausse pas le zoom à deux doigts. Un doigt posé avant l'arrivée du stylet
continue de fonctionner. Sans stylet, le doigt reste un outil d'écriture. La règle est testée
(`palm.rs`), mais le branchement sur de vrais stylets et écrans tactiles n'a pas encore été vérifié.
Le réglage se coupe dans Réglages.

## Latence

Le trait en cours est redessiné à chaque image. La latence perçue dépend donc de la fréquence
d'affichage et de la synchronisation verticale. `CALAME_VSYNC=0` désactive la synchronisation
verticale pour réduire la latence, au prix possible d'un déchirement de l'image.
