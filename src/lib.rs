//! RustyCoil: rating of finned-tube air coils fed with water, MEG
//! (ethylene glycol) or MPG (propylene glycol).
//!
//! The coil is solved tube by tube, each tube being cut into segments along
//! its length. Every segment has its own fluid temperature, fluid
//! properties, inside coefficient and air state, dry or wet.
//!
//! * [`fluid`], [`air`]: properties;
//! * [`geom`]: coil, areas, circuits;
//! * [`fins`]: air-side correlations and fin efficiency;
//! * [`tube`]: tube-side correlations;
//! * [`segment`]: heat and mass balance of one segment;
//! * [`solver`]: whole coil at a given fluid flow;
//! * [`rating`]: operating point (flow imposed or searched) and outputs;
//! * [`sizing`]: coils reaching a capacity within given limits;
//! * [`api`]: JSON interface used by the command line and the web page.

// `!(x > 0.0)` is used on purpose in input validation: it also rejects NaN.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

pub mod air;
pub mod api;
pub mod fins;
pub mod fluid;
pub mod geom;
pub mod rating;
pub mod segment;
pub mod sizing;
pub mod solver;
pub mod tube;

/// 0 °C in kelvin.
pub const T0: f64 = 273.15;
