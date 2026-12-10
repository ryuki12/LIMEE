//! LIME TSF text service: a thin COM shell around `lime_core::LiveEngine`.
//!
//! The crate is a `cdylib` (the DLL registered with `regsvr32`) and an `rlib`
//! so that the pure logic can be unit-tested.

pub mod dictionary;
pub mod dll;
pub mod edit_session;
pub mod factory;
pub mod guard;
pub mod guids;
pub mod keys;
pub mod registry;
pub mod service;
pub mod state;
