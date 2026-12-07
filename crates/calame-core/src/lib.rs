//! Modèle de données de Calame, indépendant de l'interface.

pub mod background;
pub mod expr;
pub mod figure;
pub mod formula;
pub mod geometry;
pub mod grafcet;
pub mod history;
pub mod instruments;
pub mod item;
pub mod library;
pub mod page;
pub mod stroke;

pub use background::{AssetId, Background};
pub use figure::{Curve, Element, Figure};
pub use geometry::{Color, Point2, Rect2, Similarity};
pub use grafcet::{ActionText, Activation, GrafcetKind, GrafcetSymbol};
pub use history::History;
pub use instruments::{
    snap, Edge, Handle, Instrument, InstrumentKind, Pose, UNITS_PER_CM, UNITS_PER_MM,
};
pub use item::{ImageBox, Item, TextBox};
pub use library::{LibraryError, LibraryTree, Node, NodeId, NodeKind};
pub use page::Page;
pub use stroke::{Brush, BrushKind, Stroke, StrokePoint};
