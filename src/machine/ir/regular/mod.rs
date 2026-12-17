mod atom;
mod fmt;
mod fp;

use super::{Imm, IrCode, IrError, IrWidth, Sign, Var};
use crate::machine::arith::Cmp;
use crate::machine::arith::ShrType;
use crate::machine::bus::BusWidth;
use crate::machine::csr::CsrOp;

pub use fp::{
    FpArithOp, FpCmpOp, FpCvtType, FpFusedOp, FpIr, FpMovType, FpRoundingMode, FpSgnjOp, FpWidth,
};

pub use atom::{AmoOp, AtomIr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegularIr {
    /// ADD rd = rs1 + rs2
    Add {
        width: IrWidth,
        rd: u8,
        rs1: u8,
        var: Var,
    },
    /// Sub rd = rs1 - rs2
    Sub {
        width: IrWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    /// XOR rd = rs1 ^ rs2
    Xor {
        rd: u8,
        rs1: u8,
        var: Var,
    },
    /// OR rd = rs1 | rs2
    Or {
        rd: u8,
        rs1: u8,
        var: Var,
    },
    /// AND rd = rs1 & rs2
    And {
        rd: u8,
        rs1: u8,
        var: Var,
    },
    /// Shift Left Logical rd = rs1 << rs2
    Shl {
        width: IrWidth,
        rd: u8,
        rs1: u8,
        var: Var,
    },
    Shr {
        typ: ShrType,
        width: IrWidth,
        rd: u8,
        rs1: u8,
        var: Var,
    },
    Slt {
        sign: Sign,
        rd: u8,
        rs1: u8,
        var: Var,
    },
    /// Set Less Than(U) rd = (rs1 < rs2)?1:0
    Mul {
        width: IrWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    Mulh {
        sign: Sign,
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    Mulhsu {
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    Div {
        width: IrWidth,
        sign: Sign,
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    Rem {
        width: IrWidth,
        sign: Sign,
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    Load {
        width: BusWidth,
        sign: Sign,
        rd: u8,
        imm: Imm,
        rs1: u8,
    },
    Store {
        width: BusWidth,
        rs2: u8,
        imm: Imm,
        rs1: u8,
    },
    /// Branch == if(rs1==rs2) PC+=imm
    Branch {
        sign: Sign,
        cmp: Cmp,
        rs1: u8,
        rs2: u8,
        imm: Imm,
    },
    /// Jump and Link rd = PC+4; PC+=imm
    Jal {
        rd: u8,
        imm: Imm,
    },
    /// Jump and Link Reg rd=PC+4; PC=rs1+imm
    Jalr {
        rd: u8,
        imm: Imm,
        rs1: u8,
    },
    /// Load Upper Imm rd = imm << 12
    Lui {
        rd: u8,
        imm: Imm,
    },
    /// Add Upper Imm to PC rd=PC+(imm<<12)
    Auipc {
        rd: u8,
        imm: Imm,
    },
    /// Env Call Transfer control to OS
    Ecall,
    /// Env Break Transfer control to debugger
    Ebreak,
    Sret,
    Mret,
    Wfi,
    /// Fence memory and I/O operations
    Fence,
    FenceI,
    SfenceVma {
        rs1: u8,
        rs2: u8,
    },
    Csr {
        op: CsrOp,
        rd: u8,
        var: Var,
        csr: u16,
    },
    Atom(AtomIr),
    Fp(FpIr),
}

impl RegularIr {
    pub const fn len(&self) -> u64 {
        4
    }
}

impl TryFrom<u32> for RegularIr {
    type Error = IrError;

    fn try_from(val: u32) -> Result<Self, Self::Error> {
        use RegularIr::*;
        let opcode = fmt::op_code(val);
        let ir = match opcode {
            // Fence - I FMT
            0x0f => {
                let funct3 = fmt::funct3_field(val);
                match funct3 {
                    0x0 => {
                        let fm = val >> 28;
                        let pred = (val >> 24) & 0xf;
                        let succ = (val >> 20) & 0xf;
                        let rs1 = fmt::rs1_field(val);
                        let rd = fmt::rd_field(val);
                        let valid_fm =
                            fm == 0 || (fm == 0b1000 && pred == 0b0011 && succ == 0b0011);
                        if rd != 0 || rs1 != 0 || !valid_fm {
                            return Err(IrError::InvalidIrCode(IrCode::Regular(val)));
                        }
                        Fence
                    }
                    0x1 => {
                        let imm = val >> 20;
                        let rs1 = fmt::rs1_field(val);
                        let rd = fmt::rd_field(val);
                        if imm != 0 || rs1 != 0 || rd != 0 {
                            return Err(IrError::InvalidIrCode(IrCode::Regular(val)));
                        }
                        FenceI
                    }
                    _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                }
            }

            // Arith - R FMT
            0x33 => {
                let fmt::Rfmt {
                    funct3,
                    funct7,
                    rd,
                    rs1,
                    rs2,
                } = val.into();
                match (funct3, funct7) {
                    (0x0, 0x00) => Add {
                        width: IrWidth::Double,
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x0, 0x20) => Sub {
                        width: IrWidth::Double,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x4, 0x00) => Xor {
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x6, 0x00) => Or {
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x7, 0x00) => And {
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x1, 0x00) => Shl {
                        width: IrWidth::Double,
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x5, 0x00) => Shr {
                        typ: ShrType::Logical,
                        width: IrWidth::Double,
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x5, 0x20) => Shr {
                        typ: ShrType::Arith,
                        width: IrWidth::Double,
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x2, 0x00) => Slt {
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x3, 0x00) => Slt {
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x0, 0x01) => Mul {
                        width: IrWidth::Double,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x1, 0x01) => Mulh {
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x2, 0x01) => Mulhsu { rd, rs1, rs2 },
                    (0x3, 0x01) => Mulh {
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x4, 0x01) => Div {
                        width: IrWidth::Double,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x5, 0x01) => Div {
                        width: IrWidth::Double,
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x6, 0x01) => Rem {
                        width: IrWidth::Double,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x7, 0x01) => Rem {
                        width: IrWidth::Double,
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        rs2,
                    },
                    _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                }
            }
            // Airth word - R FMT
            0x3b => {
                let fmt::Rfmt {
                    funct3,
                    funct7,
                    rd,
                    rs1,
                    rs2,
                } = val.into();
                match (funct3, funct7) {
                    (0x0, 0x00) => Add {
                        width: IrWidth::Word,
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x0, 0x20) => Sub {
                        width: IrWidth::Word,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x1, 0x00) => Shl {
                        width: IrWidth::Word,
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x5, 0x00) => Shr {
                        typ: ShrType::Logical,
                        width: IrWidth::Word,
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x5, 0x20) => Shr {
                        typ: ShrType::Arith,
                        width: IrWidth::Word,
                        rd,
                        rs1,
                        var: Var::Reg(rs2),
                    },
                    (0x0, 0x01) => Mul {
                        width: IrWidth::Word,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x4, 0x01) => Div {
                        width: IrWidth::Word,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x5, 0x01) => Div {
                        width: IrWidth::Word,
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x6, 0x01) => Rem {
                        width: IrWidth::Word,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        rs2,
                    },
                    (0x7, 0x01) => Rem {
                        width: IrWidth::Word,
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        rs2,
                    },
                    _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                }
            }
            // Airth Imm - I FMT
            0x13 => {
                let fmt::Ifmt {
                    funct3,
                    rd,
                    rs1,
                    imm,
                } = val.into();
                match funct3 {
                    0x0 => Add {
                        width: IrWidth::Double,
                        rd,
                        rs1,
                        var: Var::Imm(imm),
                    },
                    0x4 => Xor {
                        rd,
                        rs1,
                        var: Var::Imm(imm),
                    },
                    0x6 => Or {
                        rd,
                        rs1,
                        var: Var::Imm(imm),
                    },
                    0x7 => And {
                        rd,
                        rs1,
                        var: Var::Imm(imm),
                    },
                    0x1 => {
                        if u32::from(&imm) >= 64 {
                            return Err(IrError::InvalidIrCode(IrCode::Regular(val)));
                        }
                        let shamt = imm.resize(6);
                        Shl {
                            width: IrWidth::Double,
                            rd,
                            rs1,
                            var: Var::Imm(shamt),
                        }
                    }
                    0x5 => match val >> 26 {
                        0x00 => {
                            let shamt = imm.resize(6);
                            Shr {
                                typ: ShrType::Logical,
                                width: IrWidth::Double,
                                rd,
                                rs1,
                                var: Var::Imm(shamt),
                            }
                        }
                        0x10 => {
                            let shamt = imm.resize(6);
                            Shr {
                                typ: ShrType::Arith,
                                width: IrWidth::Double,
                                rd,
                                rs1,
                                var: Var::Imm(shamt),
                            }
                        }
                        _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                    },
                    0x2 => Slt {
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        var: Var::Imm(imm),
                    },
                    0x3 => Slt {
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        var: Var::Imm(imm),
                    },
                    _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                }
            }
            0x1b => {
                let fmt::Ifmt {
                    funct3,
                    rd,
                    rs1,
                    imm,
                } = val.into();
                match funct3 {
                    0x0 => Add {
                        width: IrWidth::Word,
                        rd,
                        rs1,
                        var: Var::Imm(imm),
                    },
                    0x1 => {
                        if u32::from(&imm) >= 32 {
                            return Err(IrError::InvalidIrCode(IrCode::Regular(val)));
                        }
                        let shamt = imm.resize(5);
                        Shl {
                            width: IrWidth::Word,
                            rd,
                            rs1,
                            var: Var::Imm(shamt),
                        }
                    }
                    0x5 => match val >> 25 {
                        0x00 => {
                            let shamt = imm.resize(5);
                            Shr {
                                typ: ShrType::Logical,
                                width: IrWidth::Word,
                                rd,
                                rs1,
                                var: Var::Imm(shamt),
                            }
                        }
                        0x20 => {
                            let shamt = imm.resize(5);
                            Shr {
                                typ: ShrType::Arith,
                                width: IrWidth::Word,
                                rd,
                                rs1,
                                var: Var::Imm(shamt),
                            }
                        }
                        _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                    },
                    _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                }
            }
            // Load - I FMT
            0x03 => {
                let fmt::Ifmt {
                    funct3,
                    rd,
                    rs1,
                    imm,
                } = val.into();
                match funct3 {
                    0x0 => Load {
                        width: BusWidth::Byte,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        imm,
                    },
                    0x1 => Load {
                        width: BusWidth::Half,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        imm,
                    },
                    0x2 => Load {
                        width: BusWidth::Word,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        imm,
                    },
                    0x3 => Load {
                        width: BusWidth::Double,
                        sign: Sign::Signed,
                        rd,
                        rs1,
                        imm,
                    },
                    0x4 => Load {
                        width: BusWidth::Byte,
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        imm,
                    },
                    0x5 => Load {
                        width: BusWidth::Half,
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        imm,
                    },
                    0x6 => Load {
                        width: BusWidth::Word,
                        sign: Sign::Unsigned,
                        rd,
                        rs1,
                        imm,
                    },
                    _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                }
            }
            // Store - S FMT
            0x23 => {
                let fmt::Sfmt {
                    funct3,
                    rs1,
                    rs2,
                    imm,
                } = val.into();
                match funct3 {
                    0x0 => Store {
                        width: BusWidth::Byte,
                        rs2,
                        imm,
                        rs1,
                    },
                    0x1 => Store {
                        width: BusWidth::Half,
                        rs2,
                        imm,
                        rs1,
                    },
                    0x2 => Store {
                        width: BusWidth::Word,
                        rs2,
                        imm,
                        rs1,
                    },
                    0x3 => Store {
                        width: BusWidth::Double,
                        rs2,
                        imm,
                        rs1,
                    },
                    _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                }
            }
            // Branch - B FMT
            0x63 => {
                let fmt::Bfmt {
                    funct3,
                    rs1,
                    rs2,
                    imm,
                } = val.into();
                match funct3 {
                    0x0 => Branch {
                        sign: Sign::Signed,
                        cmp: Cmp::Eq,
                        rs1,
                        rs2,
                        imm,
                    },
                    0x1 => Branch {
                        sign: Sign::Signed,
                        cmp: Cmp::Ne,
                        rs1,
                        rs2,
                        imm,
                    },
                    0x4 => Branch {
                        sign: Sign::Signed,
                        cmp: Cmp::Lt,
                        rs1,
                        rs2,
                        imm,
                    },
                    0x5 => Branch {
                        sign: Sign::Signed,
                        cmp: Cmp::Ge,
                        rs1,
                        rs2,
                        imm,
                    },
                    0x6 => Branch {
                        sign: Sign::Unsigned,
                        cmp: Cmp::Lt,
                        rs1,
                        rs2,
                        imm,
                    },
                    0x7 => Branch {
                        sign: Sign::Unsigned,
                        cmp: Cmp::Ge,
                        rs1,
                        rs2,
                        imm,
                    },
                    _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                }
            }
            // Jump And Link - J FMT
            0x6f => {
                let fmt::Jfmt { rd, imm } = val.into();
                Jal { rd, imm }
            }
            // Jump And Link Reg - I FMT
            0x67 => {
                let fmt::Ifmt {
                    funct3,
                    rd,
                    rs1,
                    imm,
                } = val.into();
                if funct3 != 0x00 {
                    return Err(IrError::InvalidIrCode(IrCode::Regular(val)));
                }
                Jalr { rd, imm, rs1 }
            }
            // Load Upper Imm - U FMT
            0x37 => {
                let fmt::Ufmt { rd, imm } = val.into();
                Lui { rd, imm }
            }
            // Add Upper Imm to PC - U FMT
            0x17 => {
                let fmt::Ufmt { rd, imm } = val.into();
                Auipc { rd, imm }
            }
            // Environment
            0x73 => {
                let fmt::Csrfmt {
                    funct3,
                    rd,
                    rs1_or_imm: rs1,
                    csr,
                } = val.into();
                match funct3 {
                    0x00 => {
                        if rd != 0 {
                            return Err(IrError::InvalidIrCode(IrCode::Regular(val)));
                        }
                        match csr {
                            0x0 if rs1 == 0 => Ecall,
                            0x1 if rs1 == 0 => Ebreak,
                            0x102 if rs1 == 0 => Sret,
                            0x302 if rs1 == 0 => Mret,
                            0x105 if rs1 == 0 => Wfi,
                            0x120..=0x13f => SfenceVma {
                                rs1,
                                rs2: (csr & 0x1f) as u8,
                            },
                            _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                        }
                    }
                    0x1 => Csr {
                        op: CsrOp::Write,
                        rd,
                        var: Var::Reg(rs1),
                        csr,
                    },
                    0x2 => {
                        let op = if rs1 == 0 { CsrOp::Read } else { CsrOp::Set };
                        Csr {
                            op,
                            rd,
                            var: Var::Reg(rs1),
                            csr,
                        }
                    }
                    0x3 => {
                        let op = if rs1 == 0 { CsrOp::Read } else { CsrOp::Clear };
                        Csr {
                            op,
                            rd,
                            var: Var::Reg(rs1),
                            csr,
                        }
                    }
                    0x5 => Csr {
                        op: CsrOp::Write,
                        rd,
                        var: Var::Imm(Imm::from_u8(rs1, 5)),
                        csr,
                    },
                    0x6 => {
                        let op = if rs1 == 0 { CsrOp::Read } else { CsrOp::Set };
                        Csr {
                            op,
                            rd,
                            var: Var::Imm(Imm::from_u8(rs1, 5)),
                            csr,
                        }
                    }
                    0x7 => {
                        let op = if rs1 == 0 { CsrOp::Read } else { CsrOp::Clear };
                        Csr {
                            op,
                            rd,
                            var: Var::Imm(Imm::from_u8(rs1, 5)),
                            csr,
                        }
                    }
                    _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
                }
            }
            // A extension
            0x2f => {
                let atom_ir = AtomIr::try_from(val)
                    .map_err(|_| IrError::InvalidIrCode(IrCode::Regular(val)))?;
                Atom(atom_ir)
            }
            0x07 | 0x27 | 0x43 | 0x47 | 0x4b | 0x4f | 0x53 => {
                let fp_ir = FpIr::try_from(val)
                    .map_err(|_| IrError::InvalidIrCode(IrCode::Regular(val)))?;
                Fp(fp_ir)
            }
            _ => return Err(IrError::InvalidIrCode(IrCode::Regular(val))),
        };
        Ok(ir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_wfi() {
        assert!(matches!(
            RegularIr::try_from(0x1050_0073),
            Ok(RegularIr::Wfi)
        ));
    }

    #[test]
    fn decodes_sfence_vma_registers() {
        assert!(matches!(
            RegularIr::try_from(0x1262_8073),
            Ok(RegularIr::SfenceVma { rs1: 5, rs2: 6 })
        ));
    }
}
