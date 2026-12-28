//! Alder's shell kernel: the decisions, as total functions over plain data.
//!
//! No IO, no clock, no floats, no maps, no dependencies, `no_std` plus `alloc`. Strings stay
//! outside: `alder-shell-model` interns applications and handles into the keys used here.
//!
//! The claims about this crate are listed in `docs/verification.md`. None is machine proved:
//! the proof toolchain is not set up yet (#78), so what holds is property-tested.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod windows;
