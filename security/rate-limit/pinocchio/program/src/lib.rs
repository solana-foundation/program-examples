#![no_std]

mod error;
mod instructions;
mod processor;
mod state;
mod util;

use pinocchio::{no_allocator, nostd_panic_handler, program_entrypoint};

program_entrypoint!(processor::process_instruction, 8);
no_allocator!();
nostd_panic_handler!();
