//! Præludium: a daily practice diary for a cellist who prepares for
//! orchestra auditions.

pub mod api;
pub mod auth;
pub mod db;
pub mod handlers;
pub mod language;
pub mod mocks;
pub mod prepmap;
pub mod readiness;
pub mod recordings;
pub mod score;
pub mod seed;
pub mod seed_data;
pub mod segments;
pub mod stats;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
