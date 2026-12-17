//! sockel 0.24's components, translated through a phrasebook.

#![cfg(feature = "sockel024")]

extern crate yew023 as yew;

use phrasebook::sockel024 as glue;
use sockel as ui;

#[path = "sockel/translated.rs"]
mod translated;
