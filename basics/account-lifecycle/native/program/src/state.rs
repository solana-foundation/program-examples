use borsh::{BorshDeserialize, BorshSerialize};

#[derive(BorshDeserialize, BorshSerialize)]
pub struct Address {
    pub name: String,
    pub house_number: u8,
    pub street: String,
    pub city: String,
}

#[derive(BorshDeserialize, BorshSerialize)]
pub struct Region {
    pub state: String,
    pub zip: u32,
}

#[derive(BorshDeserialize, BorshSerialize)]
pub struct Work {
    pub name: String,
    pub position: String,
    pub company: String,
    pub years_employed: u8,
}

// Variable-length strings mean two different layouts can have the same size.
// Borsh stores the variant index in the first byte.
#[derive(BorshDeserialize, BorshSerialize)]
pub enum Profile {
    Address(Address),
    Extended(Address, Region),
    Work(Work),
}
