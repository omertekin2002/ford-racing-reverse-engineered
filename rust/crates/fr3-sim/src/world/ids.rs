//! What the original links by pointers and the port by index.

pub use super::records::*;
use fr3_base::mem::{Id, Kind};

macro_rules! kinds {
    ($($(#[$m:meta])* $name:ident $label:literal, $id:ident;)*) => {$(
        #[doc = concat!("Kind of [`", stringify!($id), "`].")]
        #[derive(Debug)]
        pub enum $name {}
        impl Kind for $name {
            const NAME: &'static str = $label;
        }
        $(#[$m])*
        pub type $id = Id<$name>;
    )*};
}
kinds! {
    /// A car: its grid index, which is also its slot. The same index is used for its model, driver and body.
    CarKindId "car", CarId;
    /// A body: its slot, 0..=5 cars, 6..=25 props.
    BodyKind "body", BodyId;
    /// A camera and its mounting: position in the director's camera list ([`super::World::cameras`]).
    CameraKind "camera", CameraId;
    /// A director: the human player it belongs to.
    DirectorKind "director", DirectorId;
    /// A movable prop.
    PropKind "prop", PropId;
    /// A token of SECONDS_OUT.
    BonusKind "bonus", BonusId;
    /// A trigger, in ascending lap fraction.
    TriggerKind "trigger", TriggerId;
}
