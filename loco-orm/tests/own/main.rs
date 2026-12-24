//! Behaviour that no ported Rails test covers, one module per area. The conformance crate mounts each module in
//! its binary of the same name too, so the commands that run an area's ports run these with them.
#![recursion_limit = "512"]

mod migrations;
mod querying;
mod transactions;
