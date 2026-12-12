use crate::machine::ir::{IrWidth, Sign};
use thiserror::Error;

use super::fmt;

#[derive(Debug, Error)]
pub enum AtomError {
    #[error("illegal instruction {0:x}")]
    IllegalInstruction(u32),
    #[error("illegal width {0:x}")]
    IllegalWidth(u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum AmoOp {
    Swap,
    Add,
    Xor,
    And,
    Or,
    Min,
    Max,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum AtomIr {
    Lr {
        width: IrWidth,
        rd: u8,
        rs1: u8,
        aqrl: u8,
    },
    Sc {
        width: IrWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
        aqrl: u8,
    },
    Amo {
        op: AmoOp,
        width: IrWidth,
        sign: Sign,
        rd: u8,
        rs1: u8,
        rs2: u8,
        aqrl: u8,
    },
}

impl TryFrom<u32> for AtomIr {
    type Error = AtomError;
    fn try_from(val: u32) -> Result<Self, Self::Error> {
        use AtomIr::*;
        let op_code = fmt::op_code(val);
        let ir = match op_code {
            0x2f => {
                let fmt::Afmt {
                    funct3,
                    funct5,
                    rd,
                    rs1,
                    rs2,
                    aqrl,
                } = val.into();
                let width = fmt::Afmt::funct3_to_width(funct3)
                    .map_err(|_| AtomError::IllegalInstruction(val))?;
                match funct5 {
                    0x0 => Amo {
                        op: AmoOp::Add,
                        width,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                        aqrl,
                    },
                    0x1 => Amo {
                        op: AmoOp::Swap,
                        width,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                        aqrl,
                    },
                    0x2 => {
                        if rs2 != 0 {
                            return Err(AtomError::IllegalInstruction(val));
                        }
                        Lr {
                            width,
                            rd,
                            rs1,
                            aqrl,
                        }
                    }
                    0x3 => Sc {
                        width,
                        rd,
                        rs1,
                        rs2,
                        aqrl,
                    },
                    0x4 => Amo {
                        op: AmoOp::Xor,
                        width,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                        aqrl,
                    },
                    0x8 => Amo {
                        op: AmoOp::Or,
                        width,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                        aqrl,
                    },
                    0xc => Amo {
                        op: AmoOp::And,
                        width,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                        aqrl,
                    },
                    0x10 => Amo {
                        op: AmoOp::Min,
                        width,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                        aqrl,
                    },
                    0x14 => Amo {
                        op: AmoOp::Max,
                        width,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                        aqrl,
                    },
                    0x18 => Amo {
                        op: AmoOp::Min,
                        width,
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        rs2,
                        aqrl,
                    },
                    0x1c => Amo {
                        op: AmoOp::Max,
                        width,
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        rs2,
                        aqrl,
                    },
                    _ => return Err(AtomError::IllegalInstruction(val)),
                }
            }
            _ => return Err(AtomError::IllegalInstruction(val)),
        };
        Ok(ir)
    }
}
