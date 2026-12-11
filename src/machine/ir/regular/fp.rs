use crate::machine::ir::{Imm, IrWidth, Sign};

use super::fmt;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FpError {
    #[error("illegal instruction {0:x}")]
    IllegalInstruction(u32),
    #[error("illegal rounding mode {0:x}")]
    IllegalRoundingMode(u8),
    #[error("illegal precision {0:x}")]
    IllegalPrecision(u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum FpWidth {
    Single,
    Double,
}

impl TryFrom<u8> for FpWidth {
    type Error = FpError;
    fn try_from(val: u8) -> Result<Self, Self::Error> {
        let width = match val {
            0 => FpWidth::Single,
            1 => FpWidth::Double,
            _ => return Err(FpError::IllegalPrecision(val)),
        };
        Ok(width)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum FpArithOp {
    Add,
    Sub,
    Mul,
    Div,
    Sqrt,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum FpRoundingMode {
    /// Nearest, ties to Even
    Rne,
    /// Round towards Zero
    Rtz,
    /// Round Down
    Rdn,
    /// Round Up
    Rup,
    /// Round to Nearest, ties to Max Magnitude
    Rmm,
    /// Dynamic
    Dyn,
}

impl TryFrom<u8> for FpRoundingMode {
    type Error = FpError;
    fn try_from(val: u8) -> Result<Self, Self::Error> {
        use FpRoundingMode::*;
        let mode = match val {
            0 => Rne,
            1 => Rtz,
            2 => Rdn,
            3 => Rup,
            4 => Rmm,
            7 => Dyn,
            _ => return Err(FpError::IllegalRoundingMode(val)),
        };
        Ok(mode)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum FpCmpOp {
    Eq,
    Lt,
    Le,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum FpCvtType {
    FpToFp {
        fp_width: FpWidth,
    }, // dest fp width
    IntToFp {
        fp_width: FpWidth,
        ir_width: IrWidth,
        sign: Sign,
    },
    FpToInt {
        ir_width: IrWidth,
        sign: Sign,
        fp_width: FpWidth,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum FpMovType {
    IntToFp,
    FpToInt,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum FpSgnjOp {
    Copy,
    Neg,
    Xor,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum FpFusedOp {
    MulAdd,
    NegMulAdd,
    MulSub,
    NegMulSub,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FpIr {
    Load {
        width: FpWidth,
        rd: u8,
        imm: Imm,
        rs1: u8,
    },
    Store {
        width: FpWidth,
        rs2: u8,
        imm: Imm,
        rs1: u8,
    },
    Arith {
        op: FpArithOp,
        width: FpWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
        rm: FpRoundingMode,
    },
    SgnJ {
        op: FpSgnjOp,
        width: FpWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    Min {
        width: FpWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    Max {
        width: FpWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    Fused {
        op: FpFusedOp,
        width: FpWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
        rs3: u8,
        rm: FpRoundingMode,
    },
    Cvt {
        typ: FpCvtType,
        rd: u8,
        rs1: u8,
        rm: FpRoundingMode,
    },
    Mov {
        typ: FpMovType,
        width: FpWidth,
        rd: u8,
        rs1: u8,
    },
    Cmp {
        op: FpCmpOp,
        rd: u8,
        width: FpWidth,
        rs1: u8,
        rs2: u8,
    },
    Class {
        rd: u8,
        width: FpWidth,
        rs1: u8,
    },
}

impl FpIr {
    pub const SINGLE_BIT_MASK: u64 = 0xffff_ffff_0000_0000;
    pub const QUIET_NAN: u32 = 0x7fc0_0000;
}

impl TryFrom<u32> for FpIr {
    type Error = FpError;
    fn try_from(val: u32) -> Result<Self, Self::Error> {
        use FpIr::*;
        let op_code = fmt::op_code(val);
        let ir = match op_code {
            0x07 => {
                let fmt::Ifmt {
                    funct3,
                    rd,
                    rs1,
                    imm,
                } = val.into();
                match funct3 {
                    0x2 => Load {
                        width: FpWidth::Single,
                        rd: rd,
                        imm: imm,
                        rs1,
                    },
                    0x3 => Load {
                        width: FpWidth::Double,
                        rd: rd,
                        imm: imm,
                        rs1,
                    },
                    _ => return Err(FpError::IllegalInstruction(val)),
                }
            }
            0x27 => {
                let fmt::Sfmt {
                    funct3,
                    rs2,
                    imm,
                    rs1,
                } = val.into();
                match funct3 {
                    0x2 => Store {
                        width: FpWidth::Single,
                        rs2,
                        imm,
                        rs1,
                    },
                    0x3 => Store {
                        width: FpWidth::Double,
                        rs2,
                        imm,
                        rs1,
                    },
                    _ => return Err(FpError::IllegalInstruction(val)),
                }
            }
            0x43 => {
                let fmt::FpR4fmt {
                    fmt,
                    rm,
                    rd,
                    rs1,
                    rs2,
                    rs3,
                } = val.into();
                let width = FpWidth::try_from(fmt)?;
                let rm = FpRoundingMode::try_from(rm)?;
                Fused {
                    op: FpFusedOp::MulAdd,
                    width,
                    rd,
                    rs1,
                    rs2,
                    rs3,
                    rm,
                }
            }
            0x47 => {
                let fmt::FpR4fmt {
                    fmt,
                    rm,
                    rd,
                    rs1,
                    rs2,
                    rs3,
                } = val.into();
                let width = FpWidth::try_from(fmt)?;
                let rm = FpRoundingMode::try_from(rm)?;
                Fused {
                    op: FpFusedOp::MulSub,
                    width,
                    rd,
                    rs1,
                    rs2,
                    rs3,
                    rm,
                }
            }
            0x4b => {
                let fmt::FpR4fmt {
                    fmt,
                    rm,
                    rd,
                    rs1,
                    rs2,
                    rs3,
                } = val.into();
                let width = FpWidth::try_from(fmt)?;
                let rm = FpRoundingMode::try_from(rm)?;
                Fused {
                    op: FpFusedOp::NegMulSub,
                    width,
                    rd,
                    rs1,
                    rs2,
                    rs3,
                    rm,
                }
            }
            0x4f => {
                let fmt::FpR4fmt {
                    fmt,
                    rm,
                    rd,
                    rs1,
                    rs2,
                    rs3,
                } = val.into();
                let width = FpWidth::try_from(fmt)?;
                let rm = FpRoundingMode::try_from(rm)?;
                Fused {
                    op: FpFusedOp::NegMulAdd,
                    width,
                    rd,
                    rs1,
                    rs2,
                    rs3,
                    rm,
                }
            }
            0x53 => {
                let fmt::FpRfmt {
                    funct3,
                    funct5,
                    fmt,
                    rd,
                    rs1,
                    rs2,
                } = val.into();
                let width = FpWidth::try_from(fmt)?;
                match funct5 {
                    0x00 => {
                        let rm = FpRoundingMode::try_from(funct3)?;
                        Arith {
                            op: FpArithOp::Add,
                            width,
                            rd,
                            rs1,
                            rs2,
                            rm,
                        }
                    }
                    0x01 => {
                        let rm = FpRoundingMode::try_from(funct3)?;
                        Arith {
                            op: FpArithOp::Sub,
                            width,
                            rd,
                            rs1,
                            rs2,
                            rm,
                        }
                    }
                    0x02 => {
                        let rm = FpRoundingMode::try_from(funct3)?;
                        Arith {
                            op: FpArithOp::Mul,
                            width,
                            rd,
                            rs1,
                            rs2,
                            rm,
                        }
                    }
                    0x03 => {
                        let rm = FpRoundingMode::try_from(funct3)?;
                        Arith {
                            op: FpArithOp::Div,
                            width,
                            rd,
                            rs1,
                            rs2,
                            rm,
                        }
                    }
                    0x0b => {
                        if rs2 != 0 {
                            return Err(FpError::IllegalInstruction(val));
                        }
                        let rm = FpRoundingMode::try_from(funct3)?;
                        Arith {
                            op: FpArithOp::Sqrt,
                            width,
                            rd,
                            rs1,
                            rs2,
                            rm,
                        }
                    }
                    0x04 => match funct3 {
                        0x0 => SgnJ {
                            op: FpSgnjOp::Copy,
                            width,
                            rd,
                            rs1,
                            rs2,
                        },
                        0x1 => SgnJ {
                            op: FpSgnjOp::Neg,
                            width,
                            rd,
                            rs1,
                            rs2,
                        },
                        0x2 => SgnJ {
                            op: FpSgnjOp::Xor,
                            width,
                            rd,
                            rs1,
                            rs2,
                        },
                        _ => return Err(FpError::IllegalInstruction(val)),
                    },
                    0x05 => match funct3 {
                        0x0 => Min {
                            width,
                            rd,
                            rs1,
                            rs2,
                        },
                        0x1 => Max {
                            width,
                            rd,
                            rs1,
                            rs2,
                        },
                        _ => return Err(FpError::IllegalInstruction(val)),
                    },
                    0x08 => match fmt {
                        0x00 => {
                            if rs2 != 0x1 {
                                return Err(FpError::IllegalInstruction(val));
                            }
                            let rm = FpRoundingMode::try_from(funct3)?;
                            Cvt {
                                typ: FpCvtType::FpToFp {
                                    fp_width: FpWidth::Single,
                                },
                                rd,
                                rs1,
                                rm,
                            }
                        }
                        0x01 => {
                            if rs2 != 0 {
                                return Err(FpError::IllegalInstruction(val));
                            }
                            let rm = FpRoundingMode::try_from(funct3)?;
                            Cvt {
                                typ: FpCvtType::FpToFp {
                                    fp_width: FpWidth::Double,
                                },
                                rd,
                                rs1,
                                rm,
                            }
                        }
                        _ => return Err(FpError::IllegalInstruction(val)),
                    },
                    0x14 => {
                        let op = match funct3 {
                            0x0 => FpCmpOp::Le,
                            0x1 => FpCmpOp::Lt,
                            0x2 => FpCmpOp::Eq,
                            _ => return Err(FpError::IllegalInstruction(val)),
                        };
                        Cmp {
                            op,
                            rd,
                            width,
                            rs1,
                            rs2,
                        }
                    }
                    0x18 => {
                        let typ = match rs2 {
                            0x0 => FpCvtType::FpToInt {
                                ir_width: IrWidth::Word,
                                sign: Sign::Signed,
                                fp_width: width,
                            },
                            0x1 => FpCvtType::FpToInt {
                                ir_width: IrWidth::Word,
                                sign: Sign::Unsigned,
                                fp_width: width,
                            },
                            0x2 => FpCvtType::FpToInt {
                                ir_width: IrWidth::Double,
                                sign: Sign::Signed,
                                fp_width: width,
                            },
                            0x3 => FpCvtType::FpToInt {
                                ir_width: IrWidth::Double,
                                sign: Sign::Unsigned,
                                fp_width: width,
                            },
                            _ => return Err(FpError::IllegalInstruction(val)),
                        };
                        let rm = FpRoundingMode::try_from(funct3)?;
                        Cvt { typ, rd, rs1, rm }
                    }
                    0x1a => {
                        let typ = match rs2 {
                            0x0 => FpCvtType::IntToFp {
                                fp_width: width,
                                ir_width: IrWidth::Word,
                                sign: Sign::Signed,
                            },
                            0x1 => FpCvtType::IntToFp {
                                fp_width: width,
                                ir_width: IrWidth::Word,
                                sign: Sign::Unsigned,
                            },
                            0x2 => FpCvtType::IntToFp {
                                fp_width: width,
                                ir_width: IrWidth::Double,
                                sign: Sign::Signed,
                            },
                            0x3 => FpCvtType::IntToFp {
                                fp_width: width,
                                ir_width: IrWidth::Double,
                                sign: Sign::Unsigned,
                            },
                            _ => return Err(FpError::IllegalInstruction(val)),
                        };
                        let rm = FpRoundingMode::try_from(funct3)?;
                        Cvt { typ, rd, rs1, rm }
                    }
                    0x1c => {
                        if rs2 != 0 {
                            return Err(FpError::IllegalInstruction(val));
                        }
                        match funct3 {
                            0x0 => Mov {
                                typ: FpMovType::FpToInt,
                                width,
                                rd,
                                rs1,
                            },
                            0x1 => Class { rd, width, rs1 },
                            _ => return Err(FpError::IllegalInstruction(val)),
                        }
                    }
                    0x1e => {
                        if rs2 != 0 || funct3 != 0 {
                            return Err(FpError::IllegalInstruction(val));
                        }
                        Mov {
                            typ: FpMovType::IntToFp,
                            width,
                            rd,
                            rs1,
                        }
                    }
                    _ => return Err(FpError::IllegalInstruction(val)),
                }
            }
            _ => return Err(FpError::IllegalInstruction(val)),
        };
        Ok(ir)
    }
}
