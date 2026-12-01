//! Small, consistent building blocks. Every component takes the [`Theme`] explicitly and
//! returns a plain element; state lives in the views. Sizes follow the 8px grid.

pub mod button;
pub mod card;
pub mod checkbox;
pub mod notice;
pub mod pill;
pub mod rail;
pub mod row;
pub mod scrollbar;
pub mod slider;
pub mod spark;
pub mod text_input;
pub mod toggle;
pub mod tooltip;

pub use button::{icon_button, segmented, Btn, Kind};
pub use card::{card, list_card, page_header, section_label};
pub use checkbox::checkbox;
pub use notice::{notice, toast, Tone};
pub use pill::{dot, pill, safety_tag};
pub use rail::rail_item;
pub use row::Row;
pub use scrollbar::scrollbar;
pub use slider::{Slider, SliderPhase};
pub use text_input::{search_field, TextInput};
pub use toggle::toggle;
