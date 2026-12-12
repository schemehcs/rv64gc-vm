use crate::machine::ir::regular::atom::AtomError;

use super::{Imm, IrWidth};

const OP_CODE: u32 = 0x7f;

/// 6:0
pub fn op_code(val: u32) -> u8 {
    (val & OP_CODE) as u8
}

/// 11:7
pub fn rd_field(val: u32) -> u8 {
    ((val >> 7) & 0x1f) as u8
}

/// 19:15
pub fn rs1_field(val: u32) -> u8 {
    ((val >> 15) & 0x1f) as u8
}

/// 24:20
pub fn rs2_field(val: u32) -> u8 {
    ((val >> 20) & 0x1f) as u8
}

/// 31:27
pub fn rs3_field(val: u32) -> u8 {
    ((val >> 27) & 0x1f) as u8
}

/// 26:25
pub fn fmt_field(val: u32) -> u8 {
    (val >> 25 & 0x3) as u8
}

/// 14:12
pub fn rm_field(val: u32) -> u8 {
    ((val >> 12) & 0x7) as u8
}

/// 14:12
pub fn funct3_field(val: u32) -> u8 {
    ((val >> 12) & 0x7) as u8
}

/// 31:27
pub fn funct5_field(val: u32) -> u8 {
    ((val >> 27) & 0x1f) as u8
}

/// 31:25
pub fn funct7_field(val: u32) -> u8 {
    (val >> 25) as u8
}

/// 26:25
pub fn aqrl_field(val: u32) -> u8 {
    ((val >> 25) & 0x3) as u8
}

pub struct Rfmt {
    pub funct3: u8,
    pub funct7: u8,
    pub rd: u8,
    pub rs1: u8,
    pub rs2: u8,
}

impl From<u32> for Rfmt {
    fn from(val: u32) -> Self {
        // [31:25]funct7 | [24:20]rs2 | [19:15]rs1 | [14:12]funct3 | [11:7]rd | [6:0]opcode
        Rfmt {
            funct3: funct3_field(val),
            funct7: funct7_field(val),
            rd: rd_field(val),
            rs1: rs1_field(val),
            rs2: rs2_field(val),
        }
    }
}

pub struct FpRfmt {
    pub funct3: u8,
    pub funct5: u8,
    pub fmt: u8,
    pub rd: u8,
    pub rs1: u8,
    pub rs2: u8,
}

impl From<u32> for FpRfmt {
    fn from(val: u32) -> Self {
        // [31:25]funct7 | [24:20]rs2 | [19:15]rs1 | [14:12]funct3 | [11:7]rd | [6:0]opcode
        FpRfmt {
            funct3: funct3_field(val),
            funct5: funct5_field(val),
            fmt: fmt_field(val),
            rd: rd_field(val),
            rs1: rs1_field(val),
            rs2: rs2_field(val),
        }
    }
}

pub struct FpR4fmt {
    pub fmt: u8,
    pub rm: u8,
    pub rd: u8,
    pub rs1: u8,
    pub rs2: u8,
    pub rs3: u8,
}

impl From<u32> for FpR4fmt {
    fn from(val: u32) -> Self {
        // [31:27]rs3 | [26:25]fmt | [24:20]rs2 | [19:15]rs1 | [14:12]rm | [11:7]rd | [6:0]opcode
        FpR4fmt {
            fmt: fmt_field(val),
            rm: rm_field(val),
            rd: rd_field(val),
            rs1: rs1_field(val),
            rs2: rs2_field(val),
            rs3: rs3_field(val),
        }
    }
}

pub struct Afmt {
    pub funct3: u8,
    pub funct5: u8,
    pub rd: u8,
    pub rs1: u8,
    pub rs2: u8,
    pub aqrl: u8,
}

impl Afmt {
    pub fn funct3_to_width(funct3: u8) -> Result<IrWidth, AtomError> {
        match funct3 {
            0x2 => Ok(IrWidth::Word),
            0x3 => Ok(IrWidth::Double),
            _ => Err(AtomError::IllegalWidth(funct3)),
        }
    }
}

impl From<u32> for Afmt {
    fn from(val: u32) -> Self {
        Afmt {
            funct3: funct3_field(val),
            funct5: funct5_field(val),
            rd: rd_field(val),
            rs1: rs1_field(val),
            rs2: rs2_field(val),
            aqrl: aqrl_field(val),
        }
    }
}

pub struct Ifmt {
    pub funct3: u8,
    pub rd: u8,
    pub rs1: u8,
    pub imm: Imm,
}

impl From<u32> for Ifmt {
    fn from(val: u32) -> Self {
        // [31:20]imm[11:0] | [19:15]rs1 | [14:12]funct3 | [11:7]rd | [6:0]opcode
        Ifmt {
            funct3: funct3_field(val),
            rd: rd_field(val),
            rs1: rs1_field(val),
            imm: Imm::from_u32(val >> 20, 12),
        }
    }
}

pub struct Csrfmt {
    pub funct3: u8,
    pub rd: u8,
    pub rs1_or_imm: u8,
    pub csr: u16,
}

impl From<u32> for Csrfmt {
    fn from(val: u32) -> Self {
        Csrfmt {
            funct3: funct3_field(val),
            rd: rd_field(val),
            rs1_or_imm: rs1_field(val),
            csr: (val >> 20) as u16,
        }
    }
}

pub struct Sfmt {
    pub rs2: u8,
    pub funct3: u8,
    pub imm: Imm,
    pub rs1: u8,
}

impl From<u32> for Sfmt {
    fn from(val: u32) -> Self {
        // [31:25]imm[11:5] | [24:20]rs2 | [19:15]rs1 | [14:12]funct3 | [11:7]imm[4:0] | [6:0]opcode
        let imm_4_0 = val >> 7 & 0x1f;
        let imm_11_5 = val >> 25;
        let imm = Imm::from_u32(imm_4_0 | imm_11_5 << 5, 12);
        Self {
            funct3: funct3_field(val),
            rs1: rs1_field(val),
            rs2: rs2_field(val),
            imm,
        }
    }
}

pub struct Bfmt {
    pub funct3: u8,
    pub rs1: u8,
    pub rs2: u8,
    pub imm: Imm,
}

impl From<u32> for Bfmt {
    fn from(val: u32) -> Self {
        let imm = Imm::from_u32(
            (((val >> 31) & 1) << 12)
                | (((val >> 7) & 1) << 11)
                | (((val >> 25) & 0x3f) << 5)
                | (((val >> 8) & 0xf) << 1),
            13,
        );
        Self {
            funct3: funct3_field(val),
            rs1: rs1_field(val),
            rs2: rs2_field(val),
            imm,
        }
    }
}

pub struct Ufmt {
    pub rd: u8,
    pub imm: Imm,
}

impl From<u32> for Ufmt {
    fn from(val: u32) -> Self {
        Self {
            rd: rd_field(val),
            imm: Imm::from_u32(val & 0xffff_f000, 32),
        }
    }
}

pub struct Jfmt {
    pub rd: u8,
    pub imm: Imm,
}

impl From<u32> for Jfmt {
    fn from(val: u32) -> Self {
        let imm = Imm::from_u32(
            (((val >> 31) & 1) << 20)
                | (((val >> 12) & 0xff) << 12)
                | (((val >> 20) & 1) << 11)
                | (((val >> 21) & 0x3ff) << 1),
            21,
        );
        Self {
            rd: rd_field(val),
            imm,
        }
    }
}
