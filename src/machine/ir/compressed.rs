use super::Imm;
use super::IrCode;
use super::IrError;
use super::IrWidth;
use super::Var;

use crate::machine::arith::ShrType;
use crate::machine::bus::BusWidth;

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum CompressedIr {
    Addi4spn {
        rd: u8,
        imm: Imm,
    },
    Fld {
        rd: u8,
        imm: Imm,
        rs1: u8,
    },
    Load {
        width: BusWidth,
        rd: u8,
        imm: Imm,
        rs1: u8,
    },
    Fsd {
        rs2: u8,
        imm: Imm,
        rs1: u8,
    },
    Store {
        width: BusWidth,
        rs2: u8,
        imm: Imm,
        rs1: u8,
    },
    Li {
        rd: u8,
        imm: Imm,
    },
    Addi16sp {
        imm: Imm,
    },
    Lui {
        rd: u8,
        imm: Imm,
    },
    Shl {
        rd: u8,
        imm: Imm,
    },
    Shr {
        typ: ShrType,
        rd: u8,
        imm: Imm,
    },
    // Andi { rd: u8, imm: Imm },
    Sub {
        width: IrWidth,
        rd: u8,
        rs2: u8,
    },
    Xor {
        rd: u8,
        rs2: u8,
    },
    Or {
        rd: u8,
        rs2: u8,
    },
    And {
        rd: u8,
        var: Var,
    },
    J {
        imm: Imm,
    },
    Beqz {
        rs1: u8,
        imm: Imm,
    },
    Bnez {
        rs1: u8,
        imm: Imm,
    },
    Fldsp {
        rd: u8,
        imm: Imm,
    },
    // Loadsp { width: MemWidth, rd: u8, imm: Imm },
    Jr {
        rs1: u8,
    },
    Mv {
        rd: u8,
        rs2: u8,
    },
    Ebreak,
    Jalr {
        rs1: u8,
    },
    Add {
        width: IrWidth,
        rd: u8,
        var: Var,
    },
    Fsdsp {
        rs2: u8,
        imm: Imm,
    },
    Swsp {
        rs2: u8,
        imm: Imm,
    },
    Sdsp {
        rs2: u8,
        imm: Imm,
    },
}

impl CompressedIr {
    pub const fn len(&self) -> u64 {
        2
    }

    fn r_4_2(val: u16) -> u8 {
        (((val >> 2) & 0x7) | 0x8) as u8
    }

    fn r_9_7(val: u16) -> u8 {
        (((val >> 7) & 0x7) | 0x8) as u8
    }

    fn r_11_7(val: u16) -> u8 {
        ((val >> 7) & 0x1f) as u8
    }

    fn r_6_2(val: u16) -> u8 {
        ((val >> 2) & 0x1f) as u8
    }
}

struct CsFmt {
    rd: u8,
    rs1: u8,
    imm: Imm,
}

impl From<u16> for CsFmt {
    fn from(val: u16) -> Self {
        let rd = CompressedIr::r_4_2(val);
        let rs1 = CompressedIr::r_9_7(val);
        let imm_5_3 = val >> 10 & 0x7;
        let imm_7_6 = val >> 5 & 0x3;
        let uimm = imm_5_3 << 3 | imm_7_6 << 6;
        let imm = Imm::from_unsigned_u16(uimm);
        Self { rd, rs1, imm }
    }
}

struct CiFmt {
    rd: u8,
    imm: Imm,
}

impl From<u16> for CiFmt {
    fn from(val: u16) -> Self {
        let rd = CompressedIr::r_11_7(val);
        let imm_5 = val >> 12 & 0x1;
        let imm_4_0 = val >> 2 & 0x1f;
        let uimm = imm_4_0 | imm_5 << 5;
        let imm = Imm::from_u16(uimm, 6);
        Self { rd, imm }
    }
}

struct CisFmt {
    rd: u8,
    imm: Imm,
}

impl From<u16> for CisFmt {
    fn from(val: u16) -> Self {
        let rd = CompressedIr::r_9_7(val);
        let imm_5 = val >> 12 & 0x1;
        let imm_4_0 = val >> 2 & 0x1f;
        let imm_val = imm_4_0 | imm_5 << 5;
        let imm = Imm::from_u16(imm_val, 6);
        Self { rd, imm }
    }
}

struct CiwFmt {
    rd: u8,
    imm: Imm,
}

impl From<u16> for CiwFmt {
    fn from(val: u16) -> Self {
        let rd = CompressedIr::r_4_2(val);
        let imm_5_4 = (val >> 11) & 0x3;
        let imm_9_6 = (val >> 7) & 0xf;
        let imm_2 = (val >> 6) & 0x1;
        let imm_3 = (val >> 5) & 0x1;
        let uimm = imm_2 << 2 | imm_3 << 3 | imm_5_4 << 4 | imm_9_6 << 6;
        let imm = Imm::from_unsigned_u16(uimm);
        Self { rd, imm }
    }
}

struct CjFmt {
    imm: Imm,
}

impl From<u16> for CjFmt {
    fn from(val: u16) -> Self {
        let imm_3_1 = val >> 3 & 0x7;
        let imm_4 = val >> 11 & 0x1;
        let imm_5 = val >> 2 & 0x1;
        let imm_6 = val >> 7 & 0x1;
        let imm_7 = val >> 6 & 0x1;
        let imm_9_8 = val >> 9 & 0x3;
        let imm_10 = val >> 8 & 0x1;
        let imm_11 = val >> 12 & 0x1;
        let imm_val = imm_3_1 << 1
            | imm_4 << 4
            | imm_5 << 5
            | imm_6 << 6
            | imm_7 << 7
            | imm_9_8 << 8
            | imm_10 << 10
            | imm_11 << 11;
        let imm = Imm::from_u16(imm_val, 12);
        Self { imm }
    }
}

struct CrFmt {
    rd: u8,
    rs2: u8,
}

impl From<u16> for CrFmt {
    fn from(val: u16) -> Self {
        let rd = CompressedIr::r_11_7(val);
        let rs2 = CompressedIr::r_6_2(val);
        Self { rd, rs2 }
    }
}

struct ClFmt {
    rd: u8,
    rs1: u8,
    imm: Imm,
}

impl From<u16> for ClFmt {
    fn from(val: u16) -> Self {
        let rd = CompressedIr::r_4_2(val);
        let rs1 = CompressedIr::r_9_7(val);
        let imm_5_3 = val >> 10 & 0x7;
        let imm_2 = val >> 6 & 0x1;
        let imm_6 = val >> 5 & 0x1;
        let uimm = imm_2 << 2 | imm_5_3 << 3 | imm_6 << 6;
        let imm = Imm::from_unsigned_u16(uimm);
        Self { rd, rs1, imm }
    }
}

struct CaFmt {
    rd: u8,
    rs2: u8,
}

impl From<u16> for CaFmt {
    fn from(val: u16) -> Self {
        let rd = CompressedIr::r_9_7(val);
        let rs2 = CompressedIr::r_4_2(val);
        Self { rd, rs2 }
    }
}

struct CbFmt {
    rs1: u8,
    imm: Imm,
}

impl From<u16> for CbFmt {
    fn from(val: u16) -> Self {
        let rs1 = CompressedIr::r_9_7(val);
        let imm_2_1 = val >> 3 & 0x3;
        let imm_4_3 = val >> 10 & 0x3;
        let imm_5 = val >> 2 & 0x1;
        let imm_7_6 = val >> 5 & 0x3;
        let imm_8 = val >> 12 & 0x1;
        let imm_val = imm_2_1 << 1 | imm_4_3 << 3 | imm_5 << 5 | imm_7_6 << 6 | imm_8 << 8;
        let imm = Imm::from_u16(imm_val, 9);
        Self { rs1, imm }
    }
}

struct CssFmt {
    rs2: u8,
    imm: Imm,
}

impl From<u16> for CssFmt {
    fn from(val: u16) -> Self {
        let rs2 = CompressedIr::r_6_2(val);
        let imm_5_2 = val >> 9 & 0xf;
        let imm_7_6 = val >> 7 & 0x3;
        let imm_val = imm_5_2 << 2 | imm_7_6 << 6;
        let imm = Imm::from_unsigned_u16(imm_val);
        Self { rs2, imm }
    }
}

struct CssDFmt {
    rs2: u8,
    imm: Imm,
}

impl From<u16> for CssDFmt {
    fn from(val: u16) -> Self {
        let rs2 = CompressedIr::r_6_2(val);
        let imm_5_3 = (val >> 10) & 0x7;
        let imm_8_6 = (val >> 7) & 0x7;
        let imm_val = imm_8_6 << 6 | imm_5_3 << 3;
        let imm = Imm::from_unsigned_u16(imm_val);
        Self { rs2, imm }
    }
}

struct CspFmt {
    rd: u8,
    imm: Imm,
}

impl From<u16> for CspFmt {
    fn from(val: u16) -> Self {
        let rd = CompressedIr::r_11_7(val);
        let imm_4_2 = val >> 4 & 0x7;
        let imm_5 = val >> 12 & 0x1;
        let imm_7_6 = val >> 2 & 0x3;
        let uimm_7_2 = imm_4_2 << 2 | imm_5 << 5 | imm_7_6 << 6;
        let imm = Imm::from_unsigned_u16(uimm_7_2);
        Self { rd, imm }
    }
}

impl TryFrom<u16> for CompressedIr {
    type Error = IrError;

    fn try_from(val: u16) -> Result<Self, Self::Error> {
        use CompressedIr::*;
        let op = val & 0b11;
        let funct3 = val >> 13 & 0b111;
        let ir = match op {
            0x0 => match funct3 {
                0x0 => {
                    let CiwFmt { rd, imm, .. } = val.into();
                    if u32::from(&imm) == 0 {
                        return Err(IrError::InvalidIrCode(IrCode::Compressed(val)));
                    }
                    Addi4spn { rd, imm }
                }
                0x1 => {
                    let CsFmt { rd, imm, rs1, .. } = val.into();
                    Fld { rd, imm, rs1 }
                }
                0x2 => {
                    let ClFmt { rd, imm, rs1, .. } = val.into();
                    Load {
                        width: BusWidth::Word,
                        rd,
                        imm,
                        rs1,
                    }
                }
                0x3 => {
                    let CsFmt { rd, imm, rs1, .. } = val.into();
                    Load {
                        width: BusWidth::Double,
                        rd,
                        imm,
                        rs1,
                    }
                }
                0x5 => {
                    let CsFmt {
                        rd: rs2, imm, rs1, ..
                    } = val.into();
                    Fsd { rs2, imm, rs1 }
                }
                0x6 => {
                    let ClFmt {
                        rd: rs2, imm, rs1, ..
                    } = val.into();
                    Store {
                        width: BusWidth::Word,
                        rs2,
                        imm,
                        rs1,
                    }
                }
                0x7 => {
                    let CsFmt {
                        rd: rs2, imm, rs1, ..
                    } = val.into();
                    Store {
                        width: BusWidth::Double,
                        rs2,
                        imm,
                        rs1,
                    }
                }
                _ => return Err(IrError::InvalidIrCode(IrCode::Compressed(val))),
            },
            0x1 => match funct3 {
                0x0 => {
                    let CiFmt { rd, imm } = val.into();
                    Add {
                        width: IrWidth::Double,
                        rd,
                        var: Var::Imm(imm),
                    }
                }
                0x1 => {
                    let CiFmt { rd, imm } = val.into();
                    if rd == 0 {
                        return Err(IrError::InvalidIrCode(IrCode::Compressed(val)));
                    }
                    Add {
                        width: IrWidth::Word,
                        rd,
                        var: Var::Imm(imm),
                    }
                }
                0x2 => {
                    let CiFmt { rd, imm } = val.into();
                    Li { rd, imm }
                }
                0x3 => {
                    let CiFmt { rd, imm } = val.into();
                    if rd != 2 {
                        let imm = imm << 12;
                        if u32::from(&imm) == 0 {
                            return Err(IrError::InvalidIrCode(IrCode::Compressed(val)));
                        }
                        Lui { rd, imm }
                    } else {
                        let imm_4 = val >> 6 & 0x1;
                        let imm_5 = val >> 2 & 0x1;
                        let imm_6 = val >> 5 & 0x1;
                        let imm_8_7 = val >> 3 & 0x3;
                        let imm_9 = val >> 12 & 0x1;
                        let imm_val =
                            imm_4 << 4 | imm_5 << 5 | imm_6 << 6 | imm_8_7 << 7 | imm_9 << 9;
                        if imm_val == 0 {
                            return Err(IrError::InvalidIrCode(IrCode::Compressed(val)));
                        }
                        let imm = Imm::from_u16(imm_val, 10);
                        Addi16sp { imm }
                    }
                }
                0x4 => {
                    let inst_11_10 = val >> 10 & 0x3;
                    match inst_11_10 {
                        0x0 => {
                            let CisFmt { rd, imm, .. } = val.into();
                            Shr {
                                typ: ShrType::Logical,
                                rd,
                                imm,
                            }
                        }
                        0x1 => {
                            let CisFmt { rd, imm, .. } = val.into();
                            Shr {
                                typ: ShrType::Arith,
                                rd,
                                imm,
                            }
                        }
                        0x2 => {
                            let CisFmt { rd, imm } = val.into();
                            And {
                                rd,
                                var: Var::Imm(imm),
                            }
                        }
                        0x3 => {
                            let inst_12 = (val >> 12 & 0x1) as u8;
                            let inst_6_5 = (val >> 5 & 0x3) as u8;
                            let CaFmt { rd, rs2 } = val.into();
                            match inst_12 {
                                0x0 => match inst_6_5 {
                                    0x0 => Sub {
                                        width: IrWidth::Double,
                                        rd,
                                        rs2,
                                    },
                                    0x1 => Xor { rd, rs2 },
                                    0x2 => Or { rd, rs2 },
                                    0x3 => And {
                                        rd,
                                        var: Var::Reg(rs2),
                                    },
                                    _ => unreachable!("inst 6_5 all cond covered"),
                                },
                                0x1 => match inst_6_5 {
                                    0x0 => Sub {
                                        width: IrWidth::Word,
                                        rd,
                                        rs2,
                                    },
                                    0x1 => Add {
                                        width: IrWidth::Word,
                                        rd,
                                        var: Var::Reg(rs2),
                                    },
                                    _ => {
                                        return Err(IrError::InvalidIrCode(IrCode::Compressed(
                                            val,
                                        )));
                                    }
                                },
                                _ => unreachable!("inst 12 all cond covered"),
                            }
                        }
                        _ => return Err(IrError::InvalidIrCode(IrCode::Compressed(val))),
                    }
                }
                0x5 => {
                    let CjFmt { imm } = val.into();
                    J { imm }
                }
                0x6 => {
                    let CbFmt { rs1, imm } = val.into();

                    Beqz { rs1, imm }
                }
                0x7 => {
                    let CbFmt { rs1, imm } = val.into();
                    Bnez { rs1, imm }
                }
                _ => unreachable!(),
            },
            0x2 => match funct3 {
                0x0 => {
                    let CiFmt { rd, imm, .. } = val.into();
                    Shl { rd, imm }
                }
                0x1 => {
                    let rd = CompressedIr::r_11_7(val);
                    let imm_4_3 = (val >> 5) & 0x3;
                    let imm_5 = (val >> 12) & 0x1;
                    let imm_8_6 = (val >> 2) & 0x7;
                    let imm_val = imm_4_3 << 3 | imm_5 << 5 | imm_8_6 << 6;
                    let imm = Imm::from_unsigned_u16(imm_val);
                    Fldsp { rd, imm }
                }
                0x2 => {
                    let CspFmt { rd, imm, .. } = val.into();
                    if rd == 0 {
                        return Err(IrError::InvalidIrCode(IrCode::Compressed(val)));
                    }
                    Load {
                        width: BusWidth::Word,
                        rd,
                        imm,
                        rs1: 2,
                    }
                }
                0x3 => {
                    let rd = CompressedIr::r_11_7(val);
                    if rd == 0 {
                        return Err(IrError::InvalidIrCode(IrCode::Compressed(val)));
                    }
                    let imm_4_3 = val >> 5 & 0x3;
                    let imm_5 = val >> 12 & 0x1;
                    let imm_8_6 = val >> 2 & 0x7;
                    let imm_val = imm_4_3 << 3 | imm_5 << 5 | imm_8_6 << 6;
                    let imm = Imm::from_unsigned_u16(imm_val);
                    Load {
                        width: BusWidth::Double,
                        rd,
                        imm,
                        rs1: 2,
                    }
                }
                0x4 => {
                    let inst_12 = (val >> 12) & 0x1;
                    let CrFmt { rd: rs1, rs2 } = val.into();
                    if inst_12 == 0 {
                        if rs2 == 0 {
                            if rs1 == 0 {
                                return Err(IrError::InvalidIrCode(IrCode::Compressed(val)));
                            }
                            Jr { rs1 }
                        } else {
                            Mv { rd: rs1, rs2 }
                        }
                    } else if rs2 == 0 {
                        if rs1 == 0 { Ebreak } else { Jalr { rs1 } }
                    } else {
                        Add {
                            width: IrWidth::Double,
                            rd: rs1,
                            var: Var::Reg(rs2),
                        }
                    }
                }
                0x5 => {
                    let CssDFmt { rs2, imm, .. } = val.into();
                    Fsdsp { rs2, imm }
                }
                0x6 => {
                    let CssFmt { rs2, imm, .. } = val.into();
                    Swsp { rs2, imm }
                }
                0x7 => {
                    let CssDFmt { rs2, imm, .. } = val.into();
                    Sdsp { rs2, imm }
                }
                _ => unreachable!(),
            },
            _ => return Err(IrError::InvalidIrCode(IrCode::Compressed(val))),
        };
        Ok(ir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded_offset(instruction: u16) -> i64 {
        let imm = match CompressedIr::try_from(instruction).unwrap() {
            CompressedIr::Addi4spn { imm, .. }
            | CompressedIr::Fld { imm, .. }
            | CompressedIr::Load { imm, .. }
            | CompressedIr::Fsd { imm, .. }
            | CompressedIr::Store { imm, .. }
            | CompressedIr::Fldsp { imm, .. }
            | CompressedIr::Fsdsp { imm, .. }
            | CompressedIr::Swsp { imm, .. }
            | CompressedIr::Sdsp { imm, .. } => imm,
            _ => panic!("instruction does not contain an unsigned memory offset"),
        };
        i64::from(&imm)
    }

    #[test]
    fn compressed_unsigned_offsets_remain_positive() {
        assert_eq!(decoded_offset(0x6148), 128);
        assert_eq!(decoded_offset(0x5c60), 124);
        assert_eq!(decoded_offset(0x50fe), 252);
        assert_eq!(decoded_offset(0x70fe), 504);
        assert_eq!(decoded_offset(0xfc60), 248);
        assert_eq!(decoded_offset(0xdf86), 252);
        assert_eq!(decoded_offset(0xff86), 504);
        assert_eq!(decoded_offset(0x1fe0), 1020);
    }
}
