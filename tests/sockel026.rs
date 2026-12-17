//! sockel 0.26's components, translated through a phrasebook.

#![cfg(feature = "sockel026")]

extern crate yew023 as yew;

use phrasebook::sockel026 as glue;
use sockel026_ui as ui;

#[path = "sockel/translated.rs"]
mod translated;
