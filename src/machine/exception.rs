use std::{error::Error, fmt::Display};

#[derive(PartialEq, Eq, Copy, Clone, Debug)]
#[repr(u64)]
pub enum Exception {
    IrFetch(u64),
    IllegalIr(u32),
    Load(u64),
    Store(u64),
    Ebreak,
    Ecall,
}

impl Display for Exception {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use Exception::*;
        match self {
            &IrFetch(addr) => write!(f, "IrFetchFault:0x{:x}", addr),
            &IllegalIr(ir) => write!(f, "IllegalIr:0x{:x}", ir),
            &Load(addr) => write!(f, "LoadFault:0x{:x}", addr),
            &Store(addr) => write!(f, "StoreFault:0x{:x}", addr),
            &Ebreak => write!(f, "Ebreak"),
            &Ecall => write!(f, "Ecall"),
        }
    }
}

impl Error for Exception {}
