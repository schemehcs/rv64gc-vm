mod arith;
mod csr;
mod error;
mod exception;
mod ir;
mod memory;
mod mode;
mod register;

use arith::{Cmp, ShrType};
use csr::{CsrError, CsrFile, CsrOp};
use error::ExecutionCond;
use ir::{Imm, Ir, IrCode, IrError, IrWidth, Sign, Var};
use memory::{Alignment, Cap, MemWidth, Memory, MemoryError};
use mode::Mode;
use register::RegisterFile;

use crate::machine::ir::regular::{AmoOp, AtomIr, FpIr};

impl Sign {
    pub fn is_signed(&self) -> bool {
        matches!(self, Sign::Signed)
    }
}

pub struct Machine {
    mode: Mode,
    register: RegisterFile,
    csr: CsrFile,
    memory: Memory,
    reservation: Option<(u64, IrWidth)>,
    pc: u64,
}

impl Machine {
    pub fn with_memory_capacity(memory_capacity: usize) -> Self {
        Self {
            mode: Mode::default(),
            register: RegisterFile::default(),
            csr: CsrFile::default(),
            memory: Memory::with_capacity(memory_capacity),
            reservation: None,
            pc: 0,
        }
    }

    pub fn run(&mut self) -> anyhow::Result<()> {
        loop {
            self.pc = self.step()?;
        }
    }

    pub fn debug(&self) {
        for i in 0..32 {
            if i % 4 == 0 {
                print!("{:02}: ", i);
            }
            print!("{:016x} ", self.register.read(i));
            if i % 4 == 3 {
                println!();
            }
        }
    }

    pub fn load_bin(&mut self, addr: u64, bin: &[u8]) -> Result<(), MemoryError> {
        self.memory.store_slice(addr, bin, memory::Alignment::None)
    }

    fn step(&mut self) -> Result<u64, ExecutionCond> {
        let ir_code = self.load_ir_code(self.pc)?;
        let ir = Self::parse_ir_code(&ir_code)?;
        self.execute_ir(&ir, &ir_code)
    }

    #[inline]
    fn next_pc(&self, offset: u64) -> u64 {
        self.pc.wrapping_add(offset)
    }

    fn reserve(&mut self, addr: u64, width: IrWidth) {
        self.reservation = Some((addr, width))
    }

    fn check_reservation(&mut self, addr: u64, width: IrWidth) -> bool {
        self.reservation.is_some_and(|r| r == (addr, width))
    }

    fn clear_reservation(&mut self) {
        self.reservation = None;
    }

    #[inline]
    fn jump_pc(&self, offset: i64) -> u64 {
        self.pc.wrapping_add_signed(offset)
    }

    #[inline]
    fn effective_addr(&self, imm: &Imm, rs1: u8) -> u64 {
        let offset = i64::from(imm);
        self.register.read_unsigned(rs1).wrapping_add_signed(offset)
    }

    fn add(&mut self, width: IrWidth, sign: Sign, rd: u8, rs1: u8, var: Var) {
        match width {
            IrWidth::Word => match sign {
                Sign::Signed => {
                    let rs1_val = self.register.read_word(rs1);
                    let var_val = match var {
                        Var::Reg(reg) => self.register.read_word(reg),
                        Var::Imm(imm) => i32::from(&imm),
                    };
                    let rd_val = rs1_val.wrapping_add(var_val);
                    self.register.write_word(rd, rd_val);
                }
                Sign::Unsigned => {
                    let rs1_val = self.register.read_word_unsigned(rs1);
                    let var_val = match var {
                        Var::Reg(reg) => self.register.read_word_unsigned(reg),
                        Var::Imm(imm) => u32::from(&imm),
                    };
                    let rd_val = rs1_val.wrapping_add(var_val);
                    self.register.write_word(rd, rd_val as i32);
                }
            },
            IrWidth::Double => match sign {
                Sign::Signed => {
                    let rs1_val = self.register.read(rs1);
                    let var_val = match var {
                        Var::Reg(reg) => self.register.read(reg),
                        Var::Imm(imm) => i64::from(&imm),
                    };
                    let rd_val = rs1_val.wrapping_add(var_val);
                    self.register.write(rd, rd_val);
                }
                Sign::Unsigned => {
                    let rs1_val = self.register.read_unsigned(rs1);
                    let var_val = match var {
                        Var::Reg(reg) => self.register.read_unsigned(reg),
                        Var::Imm(imm) => u64::from(&imm),
                    };
                    let rd_val = rs1_val.wrapping_add(var_val);
                    self.register.write_unsigned(rd, rd_val);
                }
            },
        }
    }

    fn sub(&mut self, width: IrWidth, rd: u8, rs1: u8, rs2: u8) {
        match width {
            IrWidth::Word => {
                let rs1_val = self.register.read_word(rs1);
                let rs2_val = self.register.read_word(rs2);
                let rd_val = rs1_val.wrapping_sub(rs2_val);
                self.register.write_word(rd, rd_val);
            }
            IrWidth::Double => {
                let rs1_val = self.register.read(rs1);
                let rs2_val = self.register.read(rs2);
                let rd_val = rs1_val.wrapping_sub(rs2_val);
                self.register.write(rd, rd_val);
            }
        }
    }

    fn mul(&mut self, width: IrWidth, rd: u8, rs1: u8, rs2: u8) {
        match width {
            IrWidth::Word => {
                let rs1_val = self.register.read_word(rs1);
                let rs2_val = self.register.read_word(rs2);
                let rd_val = rs1_val.wrapping_mul(rs2_val);
                self.register.write_word(rd, rd_val);
            }
            IrWidth::Double => {
                let rs1_val = self.register.read(rs1);
                let rs2_val = self.register.read(rs2);
                let rd_val = rs1_val.wrapping_mul(rs2_val);
                self.register.write(rd, rd_val);
            }
        }
    }

    fn mulhsu(&mut self, rd: u8, rs1: u8, rs2: u8) {
        let rs1_val = self.register.read(rs1) as i128;
        let rs2_val = self.register.read_unsigned(rs2) as i128;
        let rd_val = rs1_val.wrapping_mul(rs2_val) as u128;
        self.register.write_unsigned(rd, (rd_val >> 64) as u64);
    }

    fn mulh(&mut self, sign: Sign, rd: u8, rs1: u8, rs2: u8) {
        let bits = match sign {
            Sign::Signed => {
                let rs1_val = self.register.read(rs1) as i128;
                let rs2_val = self.register.read(rs2) as i128;
                let rd_val = (rs1_val * rs2_val) as u128;
                (rd_val >> 64) as u64
            }
            Sign::Unsigned => {
                let rs1_val = self.register.read_unsigned(rs1) as u128;
                let rs2_val = self.register.read_unsigned(rs2) as u128;
                let rd_val = rs1_val * rs2_val;
                (rd_val >> 64) as u64
            }
        };
        self.register.write_unsigned(rd, bits);
    }

    fn div(&mut self, width: IrWidth, sign: Sign, rd: u8, rs1: u8, rs2: u8) {
        match width {
            IrWidth::Word => match sign {
                Sign::Signed => {
                    let rs1_val = self.register.read_word(rs1);
                    let rs2_val = self.register.read_word(rs2);
                    let rd_val = arith::div_i32(rs1_val, rs2_val);
                    self.register.write_word(rd, rd_val);
                }
                Sign::Unsigned => {
                    let rs1_val = self.register.read_word_unsigned(rs1);
                    let rs2_val = self.register.read_word_unsigned(rs2);
                    let rd_val = arith::div_u32(rs1_val, rs2_val);
                    self.register.write_word(rd, rd_val as i32);
                }
            },
            IrWidth::Double => match sign {
                Sign::Signed => {
                    let rs1_val = self.register.read(rs1);
                    let rs2_val = self.register.read(rs2);
                    let rd_val = arith::div_i64(rs1_val, rs2_val);
                    self.register.write(rd, rd_val);
                }
                Sign::Unsigned => {
                    let rs1_val = self.register.read_unsigned(rs1);
                    let rs2_val = self.register.read_unsigned(rs2);
                    let rd_val = arith::div_u64(rs1_val, rs2_val);
                    self.register.write_unsigned(rd, rd_val);
                }
            },
        }
    }

    fn rem(&mut self, width: IrWidth, sign: Sign, rd: u8, rs1: u8, rs2: u8) {
        match width {
            IrWidth::Word => match sign {
                Sign::Signed => {
                    let rs1_val = self.register.read_word(rs1);
                    let rs2_val = self.register.read_word(rs2);
                    let rd_val = arith::rem_i32(rs1_val, rs2_val);
                    self.register.write_word(rd, rd_val);
                }
                Sign::Unsigned => {
                    let rs1_val = self.register.read_word_unsigned(rs1);
                    let rs2_val = self.register.read_word_unsigned(rs2);
                    let rd_val = arith::rem_u32(rs1_val, rs2_val);
                    self.register.write_word(rd, rd_val as i32);
                }
            },
            IrWidth::Double => match sign {
                Sign::Signed => {
                    let rs1_val = self.register.read(rs1);
                    let rs2_val = self.register.read(rs2);
                    let rd_val = arith::rem_i64(rs1_val, rs2_val);
                    self.register.write(rd, rd_val);
                }
                Sign::Unsigned => {
                    let rs1_val = self.register.read_unsigned(rs1);
                    let rs2_val = self.register.read_unsigned(rs2);
                    let rd_val = arith::rem_u64(rs1_val, rs2_val);
                    self.register.write_unsigned(rd, rd_val);
                }
            },
        }
    }

    fn xor(&mut self, rd: u8, rs1: u8, var: Var) {
        let rs1_val = self.register.read(rs1);
        let var_val = match var {
            Var::Reg(reg) => self.register.read(reg),
            Var::Imm(imm) => i64::from(&imm),
        };
        let rd_val = rs1_val ^ var_val;
        self.register.write(rd, rd_val);
    }

    fn or(&mut self, rd: u8, rs1: u8, var: Var) {
        let rs1_val = self.register.read(rs1);
        let var_val = match var {
            Var::Reg(reg) => self.register.read(reg),
            Var::Imm(imm) => i64::from(&imm),
        };
        let rd_val = rs1_val | var_val;
        self.register.write(rd, rd_val);
    }

    fn and(&mut self, rd: u8, rs1: u8, var: Var) {
        let rs1_val = self.register.read(rs1);
        let var_val = match var {
            Var::Reg(reg) => self.register.read(reg),
            Var::Imm(imm) => i64::from(&imm),
        };
        let rd_val = rs1_val & var_val;
        self.register.write(rd, rd_val);
    }

    fn slt(&mut self, sign: Sign, rd: u8, rs1: u8, var: Var) {
        match sign {
            Sign::Signed => {
                let rs1_val = self.register.read(rs1);
                let var_val = match var {
                    Var::Reg(reg) => self.register.read(reg),
                    Var::Imm(imm) => i64::from(&imm),
                };
                let rd_val = if rs1_val < var_val { 1 } else { 0 };
                self.register.write(rd, rd_val);
            }
            Sign::Unsigned => {
                let rs1_val = self.register.read_unsigned(rs1);
                let var_val = match var {
                    Var::Reg(reg) => self.register.read_unsigned(reg),
                    Var::Imm(imm) => u64::from(&imm),
                };
                let rd_val = if rs1_val < var_val { 1 } else { 0 };
                self.register.write_unsigned(rd, rd_val);
            }
        }
    }

    fn shl(&mut self, width: IrWidth, rd: u8, rs1: u8, var: Var) {
        let rhs = match var {
            Var::Reg(reg) => self.register.read_word(reg),
            Var::Imm(imm) => i32::from(&imm),
        };
        match width {
            IrWidth::Word => {
                let rhs = rhs & 0x1f;
                let rs1_val = self.register.read_word(rs1);
                let rd_val = rs1_val << rhs;
                self.register.write_word(rd, rd_val);
            }
            IrWidth::Double => {
                let rhs = rhs & 0x3f;
                let rs1_val = self.register.read(rs1);
                let rd_val = rs1_val << rhs;
                self.register.write(rd, rd_val);
            }
        }
    }

    fn shr(&mut self, typ: ShrType, width: IrWidth, rd: u8, rs1: u8, var: Var) {
        let rhs = match var {
            Var::Reg(reg) => self.register.read_word_unsigned(reg),
            Var::Imm(imm) => u32::from(&imm),
        };
        match width {
            IrWidth::Word => match typ {
                ShrType::Arith => {
                    let rs1_val = self.register.read_word(rs1);
                    let rd_val = rs1_val >> (rhs & 0x1f);
                    self.register.write_word(rd, rd_val);
                }
                ShrType::Logical => {
                    let rs1_val = self.register.read_word_unsigned(rs1);
                    let rd_val = rs1_val >> (rhs & 0x1f);
                    self.register.write_word_unsigned(rd, rd_val);
                }
            },
            IrWidth::Double => match typ {
                ShrType::Arith => {
                    let rs1_val = self.register.read(rs1);
                    let rd_val = rs1_val >> (rhs & 0x3f);
                    self.register.write(rd, rd_val);
                }
                ShrType::Logical => {
                    let rs1_val = self.register.read_unsigned(rs1);
                    let rd_val = rs1_val >> (rhs & 0x3f);
                    self.register.write_unsigned(rd, rd_val);
                }
            },
        }
    }

    fn cmp(&self, sign: Sign, cmp: Cmp, rs1: u8, rs2: u8) -> bool {
        match sign {
            Sign::Signed => {
                let lhs = self.register.read(rs1);
                let rhs = self.register.read(rs2);
                match cmp {
                    Cmp::Eq => lhs == rhs,
                    Cmp::Ne => lhs != rhs,
                    Cmp::Lt => lhs < rhs,
                    Cmp::Ge => lhs >= rhs,
                }
            }
            Sign::Unsigned => {
                let lhs = self.register.read_unsigned(rs1);
                let rhs = self.register.read_unsigned(rs2);
                match cmp {
                    Cmp::Eq => lhs == rhs,
                    Cmp::Ne => lhs != rhs,
                    Cmp::Lt => lhs < rhs,
                    Cmp::Ge => lhs >= rhs,
                }
            }
        }
    }

    fn branch(&self, sign: Sign, cmp: Cmp, rs1: u8, rs2: u8, offset: &Imm) -> Option<u64> {
        if self.cmp(sign, cmp, rs1, rs2) {
            Some(self.jump_pc(i64::from(offset)))
        } else {
            None
        }
    }

    fn map_memory_error(err: MemoryError) -> ExecutionCond {
        match err {
            MemoryError::LoadAddressMisaligned { addr } => {
                ExecutionCond::LoadAddressMisaligned { addr }
            }
            MemoryError::LoadAccessFault { addr } => ExecutionCond::LoadAccessFault { addr },
            MemoryError::StoreAddressMisaligned { addr } => {
                ExecutionCond::StoreAddressMisaligned { addr }
            }
            MemoryError::StoreAccessFault { addr } => ExecutionCond::StoreAccessFault { addr },
        }
    }

    fn load(
        &mut self,
        mem_width: MemWidth,
        sign: Sign,
        rd: u8,
        addr: u64,
        alignment: Alignment,
    ) -> Result<(), ExecutionCond> {
        let cap = self
            .memory
            .load(addr, mem_width, alignment)
            .map_err(Self::map_memory_error)?;
        if sign.is_signed() {
            self.register.write(rd, i64::from(&cap));
        } else {
            self.register.write_unsigned(rd, u64::from(&cap));
        }
        Ok(())
    }

    fn load_reserved(&mut self, width: IrWidth, rd: u8, rs1: u8) -> Result<(), ExecutionCond> {
        let addr = self.register.read_unsigned(rs1);
        self.load(
            MemWidth::from(&width),
            Sign::Signed,
            rd,
            addr,
            Alignment::DataWidth,
        )?;
        self.reserve(addr, width);
        Ok(())
    }

    fn store(
        &mut self,
        mem_width: MemWidth,
        rs2: u8,
        addr: u64,
        alignment: Alignment,
    ) -> Result<(), ExecutionCond> {
        self.clear_reservation();
        let raw = self.register.read_unsigned(rs2);
        let cap = match mem_width {
            MemWidth::Byte => Cap::Byte(raw as u8),
            MemWidth::Half => Cap::Half(raw as u16),
            MemWidth::Word => Cap::Word(raw as u32),
            MemWidth::Double => Cap::Double(raw),
        };
        self.memory
            .store(addr, &cap, alignment)
            .map_err(Self::map_memory_error)
    }

    fn store_conditional(
        &mut self,
        width: IrWidth,
        rd: u8,
        rs2: u8,
        rs1: u8,
    ) -> Result<(), ExecutionCond> {
        let addr = self.register.read_unsigned(rs1);
        if !self.check_reservation(addr, width) {
            self.clear_reservation();
            self.register.write_unsigned(rd, 1);
        } else {
            self.clear_reservation();
            self.store(MemWidth::from(&width), rs2, addr, Alignment::DataWidth)?;
            self.register.write(rd, 0);
        }
        Ok(())
    }

    fn li(&mut self, rd: u8, imm: &Imm) {
        self.register.write(rd, i64::from(imm));
    }

    fn jal(&mut self, rd: u8, offset: &Imm, ir_len: u64) -> u64 {
        let next_pc = self.next_pc(ir_len);
        self.register.write_unsigned(rd, next_pc);
        self.jump_pc(i64::from(offset))
    }

    fn jalr(&mut self, rd: u8, offset: &Imm, rs1: u8, ir_len: u64) -> u64 {
        let target = self.effective_addr(offset, rs1) & !1;
        let next_pc = self.next_pc(ir_len);
        self.register.write_unsigned(rd, next_pc);
        target
    }

    fn csr(&mut self, op: CsrOp, csr: u16, var: Var) -> Result<u64, CsrError> {
        let val = match var {
            Var::Reg(reg) => self.register.read_unsigned(reg),
            Var::Imm(imm) => u64::from(&imm),
        };
        let old_val = self.csr.dispatch(op, self.mode, csr, val)?;
        Ok(old_val)
    }

    fn map_amo_error(err: MemoryError) -> ExecutionCond {
        match err {
            MemoryError::LoadAddressMisaligned { addr } => {
                ExecutionCond::StoreAddressMisaligned { addr }
            }
            MemoryError::LoadAccessFault { addr } => ExecutionCond::StoreAccessFault { addr },
            MemoryError::StoreAddressMisaligned { addr } => {
                ExecutionCond::StoreAddressMisaligned { addr }
            }
            MemoryError::StoreAccessFault { addr } => ExecutionCond::StoreAccessFault { addr },
        }
    }

    fn amo(
        &mut self,
        op: AmoOp,
        width: IrWidth,
        sign: Sign,
        rd: u8,
        rs1: u8,
        rs2: u8,
    ) -> Result<(), ExecutionCond> {
        self.clear_reservation();
        let addr = self.register.read_unsigned(rs1);
        match width {
            IrWidth::Word => {
                let old_val = self
                    .memory
                    .load_u32(addr, Alignment::DataWidth)
                    .map_err(Self::map_amo_error)?;
                let rs2_val = self.register.read_word_unsigned(rs2);
                let new_val = match op {
                    AmoOp::Swap => rs2_val,
                    AmoOp::Add => old_val.wrapping_add(rs2_val),
                    AmoOp::Xor => old_val ^ rs2_val,
                    AmoOp::And => old_val & rs2_val,
                    AmoOp::Or => old_val | rs2_val,
                    AmoOp::Min => match sign {
                        Sign::Signed => (old_val as i32).min(rs2_val as i32) as u32,
                        Sign::Unsigned => old_val.min(rs2_val),
                    },
                    AmoOp::Max => match sign {
                        Sign::Signed => (old_val as i32).max(rs2_val as i32) as u32,
                        Sign::Unsigned => old_val.max(rs2_val),
                    },
                };
                self.memory
                    .store(addr, &Cap::Word(new_val), Alignment::None)
                    .map_err(Self::map_amo_error)?;
                self.register.write_word(rd, old_val as i32);
            }
            IrWidth::Double => {
                let old_val = self
                    .memory
                    .load_u64(addr, Alignment::DataWidth)
                    .map_err(Self::map_amo_error)?;
                let rs2_val = self.register.read_unsigned(rs2);
                let new_val = match op {
                    AmoOp::Swap => rs2_val,
                    AmoOp::Add => old_val.wrapping_add(rs2_val),
                    AmoOp::Xor => old_val ^ rs2_val,
                    AmoOp::And => old_val & rs2_val,
                    AmoOp::Or => old_val | rs2_val,
                    AmoOp::Min => match sign {
                        Sign::Signed => (old_val as i64).min(rs2_val as i64) as u64,
                        Sign::Unsigned => old_val.min(rs2_val),
                    },
                    AmoOp::Max => match sign {
                        Sign::Signed => (old_val as i64).max(rs2_val as i64) as u64,
                        Sign::Unsigned => old_val.max(rs2_val),
                    },
                };
                self.memory
                    .store(addr, &Cap::Double(new_val), Alignment::None)
                    .map_err(Self::map_amo_error)?;
                self.register.write_unsigned(rd, old_val);
            }
        }
        Ok(())
    }

    fn execute_atom_ir(&mut self, atom_ir: &AtomIr) -> Result<(), ExecutionCond> {
        match atom_ir {
            &AtomIr::Lr { width, rd, rs1, .. } => {
                self.load_reserved(width, rd, rs1)
            },
            &AtomIr::Sc { width, rd, rs1, rs2, .. } => {
                self.store_conditional(width, rd, rs2, rs1)
            },
            &AtomIr::Amo { op, width, sign, rd, rs1, rs2, .. } => {
                self.amo(op, width, sign, rd, rs1, rs2)
            }
        }
    }
    
    fn execute_fp_ir(&mut self, fp_ir: &FpIr) -> Result<(), ExecutionCond> {
        match fp_ir {
            _ => todo!()
        }
    }

    fn execute_ir(&mut self, ir: &ir::Ir, ir_code: &IrCode) -> Result<u64, ExecutionCond> {
        match ir {
            Ir::Regular(regular_ir) => {
                use ir::RegularIr::*;
                match regular_ir {
                    &Add {
                        width,
                        rd,
                        rs1,
                        var,
                    } => self.add(width, Sign::Signed, rd, rs1, var),
                    &Sub {
                        width,
                        rd,
                        rs1,
                        rs2,
                    } => self.sub(width, rd, rs1, rs2),
                    &Xor { rd, rs1, var } => self.xor(rd, rs1, var),
                    &Or { rd, rs1, var } => self.or(rd, rs1, var),
                    &And { rd, rs1, var } => self.and(rd, rs1, var),
                    &Shl {
                        width,
                        rd,
                        rs1,
                        var,
                    } => self.shl(width, rd, rs1, var),
                    &Shr {
                        typ,
                        width,
                        rd,
                        rs1,
                        var,
                    } => self.shr(typ, width, rd, rs1, var),
                    &Slt { sign, rd, rs1, var } => self.slt(sign, rd, rs1, var),
                    &Mul {
                        width,
                        rd,
                        rs1,
                        rs2,
                    } => self.mul(width, rd, rs1, rs2),
                    &Mulh { sign, rd, rs1, rs2 } => self.mulh(sign, rd, rs1, rs2),
                    &Mulhsu { rd, rs1, rs2 } => self.mulhsu(rd, rs1, rs2),
                    &Div {
                        width,
                        sign,
                        rd,
                        rs1,
                        rs2,
                    } => self.div(width, sign, rd, rs1, rs2),
                    &Rem {
                        width,
                        sign,
                        rd,
                        rs1,
                        rs2,
                    } => self.rem(width, sign, rd, rs1, rs2),
                    &Load {
                        width,
                        sign,
                        rd,
                        imm,
                        rs1,
                    } => self.load(
                        width,
                        sign,
                        rd,
                        self.effective_addr(&imm, rs1),
                        Alignment::None,
                    )?,
                    &Store {
                        width,
                        rs2,
                        imm,
                        rs1,
                    } => self.store(width, rs2, self.effective_addr(&imm, rs1), Alignment::None)?,
                    &Branch {
                        sign,
                        cmp,
                        rs1,
                        rs2,
                        imm,
                    } => {
                        if let Some(target) = self.branch(sign, cmp, rs1, rs2, &imm) {
                            return Ok(target);
                        }
                    }
                    &Jal { rd, imm } => return Ok(self.jal(rd, &imm, regular_ir.len())),
                    &Jalr { rd, imm, rs1 } => {
                        return Ok(self.jalr(rd, &imm, rs1, regular_ir.len()));
                    }
                    &Lui { rd, imm } => {
                        self.register.write(rd, i64::from(&imm));
                    }
                    &Auipc { rd, imm } => {
                        let target = self.jump_pc(i64::from(&imm));
                        self.register.write_unsigned(rd, target);
                    }
                    &Ecall => return Err(ExecutionCond::EnvironmentCall),
                    &Ebreak => return Err(ExecutionCond::Breakpoint),
                    &Sret => unimplemented!(),
                    &Mret => unimplemented!(),
                    &Fence => (),
                    &Csr { op, rd, var, csr } => {
                        let old_val = self.csr(op, csr, var).map_err(|_| {
                            ExecutionCond::IllegalInstruction {
                                ir_code: ir_code.clone(),
                            }
                        })?;
                        self.register.write_unsigned(rd, old_val);
                    }
                    Atom(atom_ir) => self.execute_atom_ir(atom_ir)?,
                    Fp(fp_ir) => self.execute_fp_ir(fp_ir)?,
                };
                Ok(self.next_pc(regular_ir.len()))
            }
            Ir::Compressed(compressed_ir) => {
                use ir::CompressedIr::*;
                match compressed_ir {
                    &Addi4spn { rd, imm } => {
                        self.add(IrWidth::Double, Sign::Unsigned, rd, 2, Var::Imm(imm))
                    }
                    &Fld { rd, imm, rs1 } => unimplemented!(),
                    &Fldsp { rd, imm } => unimplemented!(),
                    &Fsd { rs2, imm, rs1 } => unimplemented!(),
                    &Fsdsp { rs2, imm } => unimplemented!(),
                    &Load {
                        width,
                        rd,
                        imm,
                        rs1,
                    } => self.load(
                        width,
                        Sign::Signed,
                        rd,
                        self.effective_addr(&imm, rs1),
                        Alignment::None,
                    )?,
                    &Store {
                        width,
                        rs2,
                        imm,
                        rs1,
                    } => self.store(width, rs2, self.effective_addr(&imm, rs1), Alignment::None)?,
                    &Add { width, rd, var } => self.add(width, Sign::Signed, rd, rd, var),
                    &Li { rd, imm } => self.li(rd, &imm),
                    &Addi16sp { imm } => {
                        self.add(IrWidth::Double, Sign::Signed, 2, 2, Var::Imm(imm))
                    }
                    &Lui { rd, imm } => self.li(rd, &imm),
                    &Shr { typ, rd, imm } => self.shr(typ, IrWidth::Double, rd, rd, Var::Imm(imm)),
                    &Shl { rd, imm } => self.shl(IrWidth::Double, rd, rd, Var::Imm(imm)),
                    &Sub { width, rd, rs2 } => self.sub(width, rd, rd, rs2),
                    &Xor { rd, rs2 } => self.xor(rd, rd, Var::Reg(rs2)),
                    &Or { rd, rs2 } => self.or(rd, rd, Var::Reg(rs2)),
                    &And { rd, var } => self.and(rd, rd, var),
                    &J { imm } => return Ok(self.jump_pc(i64::from(&imm))),
                    &Beqz { rs1, imm } => {
                        if let Some(target) = self.branch(Sign::Unsigned, Cmp::Eq, rs1, 0, &imm) {
                            return Ok(target);
                        }
                    }
                    &Bnez { rs1, imm } => {
                        if let Some(target) = self.branch(Sign::Unsigned, Cmp::Ne, rs1, 0, &imm) {
                            return Ok(target);
                        }
                    }
                    &Jr { rs1 } => return Ok(self.effective_addr(&Imm::zero(), rs1)),
                    &Jalr { rs1 } => {
                        return Ok(self.jalr(1, &Imm::zero(), rs1, compressed_ir.len()));
                    }
                    &Mv { rd, rs2 } => self.register.mov(rd, rs2),
                    &Ebreak => return Err(ExecutionCond::Breakpoint),
                    &Swap { rs2, imm } => self.store(
                        MemWidth::Word,
                        rs2,
                        self.effective_addr(&imm, 2),
                        Alignment::None,
                    )?,
                    &Sdsp { rs2, imm } => self.store(
                        MemWidth::Double,
                        rs2,
                        self.effective_addr(&imm, 2),
                        Alignment::None,
                    )?,
                };
                Ok(self.next_pc(compressed_ir.len()))
            }
        }
    }

    fn load_ir_code(&self, addr: u64) -> Result<IrCode, ExecutionCond> {
        let low_byte = self
            .memory
            .load_u8(addr, Alignment::Custom(2))
            .map_err(Self::map_load_ir_error)?;
        if low_byte & 0b11 == 0b11 {
            return Ok(IrCode::Regular(
                self.memory
                    .load_u32(addr, Alignment::None)
                    .map_err(Self::map_load_ir_error)?,
            ));
        } else {
            return Ok(IrCode::Compressed(
                self.memory
                    .load_u16(addr, Alignment::None)
                    .map_err(Self::map_load_ir_error)?,
            ));
        }
    }

    fn parse_ir_code(ir_code: &IrCode) -> Result<Ir, ExecutionCond> {
        Ir::try_from(ir_code).map_err(|e| match e {
            IrError::InvalidIrCode(ic) => ExecutionCond::IllegalInstruction { ir_code: ic },
        })
    }

    fn map_load_ir_error(err: MemoryError) -> ExecutionCond {
        match err {
            MemoryError::LoadAddressMisaligned { addr } => {
                ExecutionCond::InstructionAddressMisaligned { addr }
            }
            MemoryError::LoadAccessFault { addr } => ExecutionCond::InstructionAccessFault { addr },
            _ => unreachable!("load ir error should all be handled"),
        }
    }
}
