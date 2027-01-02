//! The library inside the `unmei` package, an implementation detail of the
//! `unmei` binary.
//!
//! Nothing here is a supported API. The crate makes no stability promise: a
//! patch release can rename, change or remove any item.

#[doc(hidden)]
pub mod args;
#[doc(hidden)]
pub mod command;
#[doc(hidden)]
pub mod draft;
#[doc(hidden)]
pub mod gen;
mod loads;
#[doc(hidden)]
pub mod provider;
mod retry;
#[doc(hidden)]
pub mod runner;
#[doc(hidden)]
pub mod splice;
#[doc(hidden)]
pub mod staging;
#[doc(hidden)]
pub mod target;
mod terminal;
#[doc(hidden)]
pub mod translate;

#[doc(hidden)]
pub use terminal::printable;
