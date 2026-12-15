#![no_std]

mod instructions;
mod processor;
mod utils;

use pinocchio::{entrypoint, nostd_panic_handler};

entrypoint!(processor::process_instruction);
nostd_panic_handler!();
