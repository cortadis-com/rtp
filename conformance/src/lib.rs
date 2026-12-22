//! The RTP conformance suite: golden fixtures for every wire shape, and a harness that
//! checks a live server against the MUSTs in `spec.md`.
//!
//! - [`fixtures`] generates the golden JSON in `conformance/fixtures/` from the crate's
//!   types and checks each one against `schemas/`.
//! - [`wire`] has serializable mirrors of the socket frames and the REST error body, which
//!   the crate `rtp` only reads or leaves to the server.
//! - [`harness`] runs the scenarios against a server.

pub mod fixtures;
pub mod harness;
pub mod schema;
pub mod wire;
