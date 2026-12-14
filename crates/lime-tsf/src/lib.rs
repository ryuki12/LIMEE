//! LIME TSF text service: a thin COM shell around `lime_core::Session`.
//!
//! The crate is a `cdylib` (the DLL registered with `regsvr32`) and an `rlib`
//! so that the pure logic can be unit-tested.

pub mod candidate_layout;
pub mod candidate_render;
pub mod candidate_window;
pub mod composition_ui;
pub mod dictionary;
pub mod display_attr;
pub mod dll;
pub mod edit_session;
pub mod factory;
pub mod guard;
pub mod guids;
pub mod input_field;
pub mod keys;
pub mod lang_bar;
pub mod layout_char;
pub mod mode_icon;
pub mod preedit;
pub mod refine_mail;
pub mod refine_window;
pub mod refinement;
pub mod registry;
pub mod service;
pub mod state;
pub mod theme;
pub mod ui_element;
