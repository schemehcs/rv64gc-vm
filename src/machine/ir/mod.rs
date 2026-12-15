pub mod compressed;
pub mod imm;
pub mod regular;

pub use compressed::CompressedIr;
pub use imm::Imm;
pub use regular::RegularIr;

use std::fmt::Display;
use thiserror::Error;

#[derive(Debug, Eq, PartialEq, Clone, Copy)]
pub enum Sign {
    Signed,
    Unsigned,
}

#[derive(Debug, Error)]
pub enum IrError {
    #[error("invalid ir code {0}")]
    InvalidIrCode(IrCode),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy)]
pub enum IrWidth {
    Word,
    Double,
}

impl IrWidth {
    pub fn len(&self) -> u64 {
        match self {
            IrWidth::Word => 4,
            IrWidth::Double => 8,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrCode {
    Compressed(u16),
    Regular(u32),
}

impl Display for IrCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            &IrCode::Compressed(c) => write!(f, "compressed 0x{:x}", c),
            &IrCode::Regular(r) => write!(f, "regular 0x{:x}", r),
        }
    }
}

impl From<&IrCode> for u64 {
    fn from(value: &IrCode) -> Self {
        match value {
            &IrCode::Compressed(c_code) => c_code as u64,
            &IrCode::Regular(r_code) => r_code as u64,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum Var {
    Reg(u8),
    Imm(Imm),
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Ir {
    Compressed(CompressedIr),
    Regular(RegularIr),
}

impl Ir {
    pub const fn len(&self) -> u64 {
        match self {
            Ir::Compressed(c) => c.len(),
            Ir::Regular(r) => r.len(),
        }
    }
}

impl TryFrom<&IrCode> for Ir {
    type Error = IrError;
    fn try_from(val: &IrCode) -> Result<Self, Self::Error> {
        use IrCode::*;
        match val {
            &Compressed(u16_code) => Ok(Ir::Compressed(CompressedIr::try_from(u16_code)?)),
            &Regular(u32_code) => Ok(Ir::Regular(RegularIr::try_from(u32_code)?)),
        }
    }
}
