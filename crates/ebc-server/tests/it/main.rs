//! Integration tests of `ebc-server`: the service mounted in-process, offline (loopback
//! sockets only). One test binary on purpose: every extra binary links the whole
//! dependency tree again.

#![allow(clippy::unwrap_used, missing_docs, dead_code, unreachable_pub)]

mod common;
mod control;
mod delivery;
mod durability;
mod legal;
mod limits;
mod partner_api;
mod print_and_store;
mod redemption;
mod security;
