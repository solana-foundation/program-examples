#![no_std]

pub mod error;
pub mod instructions;
pub mod processor;
pub mod state;

use pinocchio::{no_allocator, nostd_panic_handler, program_entrypoint};

program_entrypoint!(processor::process_instruction, 6);
no_allocator!();
nostd_panic_handler!();
