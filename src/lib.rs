#[macro_use]
extern crate ctor;
#[macro_use]
extern crate log;

/// Number of cpus. bochscpu-build configures bochs without SMP support, so
/// there is a single cpu, and every BX_CPU(id) refers to it
pub const NUM_CPUS: usize = 1;

pub type Address = u64;
pub type PhyAddress = u64;

mod logfunctions;
mod params;
mod sim;
mod syncunsafecell;

pub mod cpu;
pub mod hook;
pub mod mem;
pub mod opcode;
