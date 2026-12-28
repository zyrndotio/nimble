//! Names the language provides without a declaration.
use super::types::Ty;

/// Type names and the number of type arguments each takes.
pub const TYPES: &[(&str, usize)] = &[
    ("Integer", 0),
    ("Float", 0),
    ("Boolean", 0),
    ("Text", 0),
    ("Character", 0),
    ("Unit", 0),
    ("List", 1),
    ("Array", 2),
    ("Map", 2),
];

pub fn arity(name: &str) -> Option<usize> {
    TYPES.iter().find(|(n, _)| *n == name).map(|(_, a)| *a)
}

pub fn primitive(name: &str) -> Option<Ty> {
    Some(match name {
        "Integer" => Ty::Integer,
        "Float" => Ty::Float,
        "Boolean" => Ty::Boolean,
        "Text" => Ty::Text,
        "Character" => Ty::Character,
        "Unit" => Ty::Unit,
        _ => return None,
    })
}

pub const CONSOLE: &str = "standard.console";

/// Whether a value can be printed or interpolated into a string.
pub fn displayable(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Integer | Ty::Float | Ty::Boolean | Ty::Text | Ty::Character | Ty::Error
    )
}
