mod arith;
mod bus;
mod csr;
mod error;
mod flag;
mod fp_register;
mod ir;
mod mmu;
mod mode;
mod register;
mod trap;

use arith::{Cmp, ShrType};
use csr::{CsrError, CsrFile, CsrOp};
use error::ExecutionCond;
use fp_register::FpRegisterFile;
use ir::{Imm, Ir, IrCode, IrError, IrWidth, Sign, Var};
use mode::Mode;
use register::RegisterFile;
use softfloat_pure::{FPU, Float, RoundingMode, float32_t, float64_t};

use crate::machine::{
    bus::{Alignment, Bus, BusWidth, Device, LoadError, StoreError},
    ir::regular::{
        AmoOp, AtomIr, FpArithOp, FpCmpOp, FpCvtType, FpFusedOp, FpIr, FpMovType, FpRoundingMode,
        FpSgnjOp, FpWidth,
    },
    mmu::{Access, Mmu, MmuError, Translation},
    trap::Exception::{self, IllegalInstruction},
};

#[derive(Default)]
pub struct Machine {
    mode: Mode,
    register: RegisterFile,
    fp_register: FpRegisterFile,
    mmu: Mmu,
    bus: Bus,
    fpu: FPU,
    csr: CsrFile,
    reservation: Option<(u64, u64)>,
    pc: u64,
}

impl Machine {
    /*
    pub fn with_memory_capacity(memory_capacity: usize) -> Self {
        Self {
            mode: Mode::default(),
            register: RegisterFile::default(),
            fp_register: FpRegisterFile::default(),
            bus: Bus::default(),
            fpu: FPU::default(),
            csr: CsrFile::default(),
            reservation: None,
            pc: 0,
        }
    }
    */

    pub fn run(&mut self, pc: u64) {
        self.pc = pc;
        loop {
            self.check_interrupts();
            let (trapped, next_pc) = match self.step() {
                Ok(next_pc) => (false, next_pc),
                Err(trap) => (true, self.take_exception(trap)),
            };
            self.bus.clint.tick();
            self.csr.update_cycle(trapped);
            self.pc = next_pc;
        }
    }

    pub fn take_exception(&mut self, except: Exception) -> u64 {
        let (target_mode, target_pc) = self.csr.take_exception(self.mode, self.pc, except);
        self.mode = target_mode;
        target_pc
    }

    pub fn check_interrupts(&mut self) {
        self.csr.set_clint_interrupts(
            self.bus.clint.software_interrupt_pending(),
            self.bus.clint.timer_interrupt_pending(),
        );
        if let Some((mode, pc)) = self.csr.check_interrupts(self.mode, self.pc) {
            self.mode = mode;
            self.pc = pc;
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

    pub fn load_bin(&mut self, addr: u64, bin: &[u8]) -> Result<(), StoreError> {
        self.bus.store_slice(addr, bin, Alignment::None)
    }

    fn step(&mut self) -> Result<u64, Exception> {
        let ir_code = self.load_ir_code(self.pc)?;
        let ir = Self::parse_ir_code(&ir_code).map_err(Self::map_parse_ir_error)?;
        self.execute_ir(&ir)
            .map_err(|e| self.map_execute_ir_error(e, &ir_code))
    }

    #[inline]
    fn next_pc(&self, offset: u64) -> u64 {
        self.pc.wrapping_add(offset)
    }

    fn reserve(&mut self, start: u64, len: u64) -> Result<(), ()> {
        let end = match start.checked_add(len) {
            Some(e) => e,
            None => return Err(()),
        };
        self.reservation = Some((start, end));
        Ok(())
    }

    fn check_reservation_exact(&mut self, start: u64, len: u64) -> bool {
        let end = match start.checked_add(len) {
            Some(e) => e,
            None => return false,
        };
        self.reservation.is_some_and(|r| r == (start, end))
    }

    fn check_reservation_intersect(&mut self, start: u64, len: u64) -> bool {
        let end = match start.checked_add(len) {
            Some(e) => e,
            None => return false,
        };
        self.reservation
            .is_some_and(|(rstart, rend)| start < rend && end > rstart)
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
                    Var::Imm(imm) => i64::from(&imm) as u64,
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

    fn load_u8(&mut self, addr: u64, alignment: Alignment) -> Result<u8, ExecutionCond> {
        let addr = self.mmu_translate(Access::Load, addr)?.address;
        self.bus
            .load_u8(addr, alignment)
            .map_err(Self::map_load_error)
    }

    fn load_u16(&mut self, addr: u64, alignment: Alignment) -> Result<u16, ExecutionCond> {
        let addr = self.mmu_translate(Access::Load, addr)?.address;
        self.bus
            .load_u16(addr, alignment)
            .map_err(Self::map_load_error)
    }

    fn load_u32(&mut self, addr: u64, alignment: Alignment) -> Result<u32, ExecutionCond> {
        let addr = self.mmu_translate(Access::Load, addr)?.address;
        self.bus
            .load_u32(addr, alignment)
            .map_err(Self::map_load_error)
    }

    fn load_u64(&mut self, addr: u64, alignment: Alignment) -> Result<u64, ExecutionCond> {
        let addr = self.mmu_translate(Access::Load, addr)?.address;
        self.bus
            .load_u64(addr, alignment)
            .map_err(Self::map_load_error)
    }

    fn store_u8(&mut self, addr: u64, val: u8, alignment: Alignment) -> Result<(), ExecutionCond> {
        let translation = self.mmu_translate(Access::Store, addr)?;
        if self.check_reservation_intersect(translation.address, 1) {
            self.clear_reservation();
        }
        self.bus
            .store_u8(translation.address, val, alignment)
            .map_err(Self::map_store_error)?;
        self.mark_store_committed(translation)
    }

    fn store_u16(
        &mut self,
        addr: u64,
        val: u16,
        alignment: Alignment,
    ) -> Result<(), ExecutionCond> {
        let translation = self.mmu_translate(Access::Store, addr)?;
        if self.check_reservation_intersect(translation.address, 2) {
            self.clear_reservation();
        }
        self.bus
            .store_u16(translation.address, val, alignment)
            .map_err(Self::map_store_error)?;
        self.mark_store_committed(translation)
    }

    fn store_u32(
        &mut self,
        addr: u64,
        val: u32,
        alignment: Alignment,
    ) -> Result<(), ExecutionCond> {
        let translation = self.mmu_translate(Access::Store, addr)?;
        if self.check_reservation_intersect(translation.address, 4) {
            self.clear_reservation();
        }
        self.bus
            .store_u32(translation.address, val, alignment)
            .map_err(Self::map_store_error)?;
        self.mark_store_committed(translation)
    }

    fn store_u64(
        &mut self,
        addr: u64,
        val: u64,
        alignment: Alignment,
    ) -> Result<(), ExecutionCond> {
        let translation = self.mmu_translate(Access::Store, addr)?;
        if self.check_reservation_intersect(translation.address, 8) {
            self.clear_reservation();
        }
        self.bus
            .store_u64(translation.address, val, alignment)
            .map_err(Self::map_store_error)?;
        self.mark_store_committed(translation)
    }

    fn load(
        &mut self,
        width: BusWidth,
        sign: Sign,
        rd: u8,
        addr: u64,
        alignment: Alignment,
    ) -> Result<(), ExecutionCond> {
        match sign {
            Sign::Signed => {
                let val = match width {
                    BusWidth::Byte => self.load_u8(addr, alignment)? as i8 as i64,
                    BusWidth::Half => self.load_u16(addr, alignment)? as i16 as i64,
                    BusWidth::Word => self.load_u32(addr, alignment)? as i32 as i64,
                    BusWidth::Double => self.load_u64(addr, alignment)? as i64,
                };
                self.register.write(rd, val);
            }
            Sign::Unsigned => {
                let val = match width {
                    BusWidth::Byte => self.load_u8(addr, alignment)? as u64,
                    BusWidth::Half => self.load_u16(addr, alignment)? as u64,
                    BusWidth::Word => self.load_u32(addr, alignment)? as u64,
                    BusWidth::Double => self.load_u64(addr, alignment)?,
                };
                self.register.write_unsigned(rd, val);
            }
        }
        Ok(())
    }

    fn mmu_translate(&mut self, access: Access, vaddr: u64) -> Result<Translation, ExecutionCond> {
        self.mmu
            .translate(access, vaddr, self.mode, &mut self.bus, &self.csr)
            .map_err(Self::map_mmu_error)
    }

    fn mark_store_committed(&mut self, translation: Translation) -> Result<(), ExecutionCond> {
        self.mmu
            .mark_store_committed(&mut self.bus, translation)
            .map_err(Self::map_mmu_error)
    }

    fn load_reserved(&mut self, width: IrWidth, rd: u8, rs1: u8) -> Result<(), ExecutionCond> {
        let addr = self.register.read_unsigned(rs1);
        let bus_width = BusWidth::from(&width);
        self.load(bus_width, Sign::Signed, rd, addr, Alignment::DataWidth)?;
        self.reserve(addr, bus_width.len()).unwrap(); // this won't happen
        Ok(())
    }

    fn store(
        &mut self,
        width: BusWidth,
        rs2: u8,
        addr: u64,
        alignment: Alignment,
    ) -> Result<(), ExecutionCond> {
        let raw = self.register.read_unsigned(rs2);
        match width {
            BusWidth::Byte => self.store_u8(addr, raw as u8, alignment),
            BusWidth::Half => self.store_u16(addr, raw as u16, alignment),
            BusWidth::Word => self.store_u32(addr, raw as u32, alignment),
            BusWidth::Double => self.store_u64(addr, raw, alignment),
        }
    }

    fn store_conditional(
        &mut self,
        width: IrWidth,
        rd: u8,
        rs2: u8,
        rs1: u8,
    ) -> Result<(), ExecutionCond> {
        let addr = self.register.read_unsigned(rs1);
        let len = width.len();
        if !Alignment::DataWidth.check(addr, len) {
            return Err(ExecutionCond::StoreAddressMisaligned { addr });
        }
        if self.check_reservation_exact(addr, len) {
            self.clear_reservation();
            self.store(BusWidth::from(&width), rs2, addr, Alignment::None)?;
            self.register.write(rd, 0);
        } else {
            self.clear_reservation();
            self.register.write_unsigned(rd, 1);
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
                let old_val = self.load_u32(addr, Alignment::DataWidth)?;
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
                self.store_u32(addr, new_val, Alignment::None)?;
                self.register.write_word(rd, old_val as i32);
            }
            IrWidth::Double => {
                let old_val = self.load_u64(addr, Alignment::DataWidth)?;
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
                self.store_u64(addr, new_val, Alignment::None)?;
                self.register.write_unsigned(rd, old_val);
            }
        }
        Ok(())
    }

    fn execute_atom_ir(&mut self, atom_ir: &AtomIr) -> Result<(), ExecutionCond> {
        match *atom_ir {
            AtomIr::Lr { width, rd, rs1, .. } => self.load_reserved(width, rd, rs1),
            AtomIr::Sc {
                width,
                rd,
                rs1,
                rs2,
                ..
            } => self.store_conditional(width, rd, rs2, rs1),
            AtomIr::Amo {
                op,
                width,
                sign,
                rd,
                rs1,
                rs2,
                ..
            } => self.amo(op, width, sign, rd, rs1, rs2),
        }
    }

    fn fp_write(&mut self, rd: u8, rd_val: float64_t) {
        self.fp_register.write(rd, rd_val);
        self.csr.mstatus.set_fp_dirty();
    }

    fn fp_write_bits(&mut self, rd: u8, rd_val: u64) {
        self.fp_register.write_bits(rd, rd_val);
        self.csr.mstatus.set_fp_dirty();
    }

    fn fp_write_single(&mut self, rd: u8, rd_val: float32_t) {
        self.fp_register.write_single(rd, rd_val);
        self.csr.mstatus.set_fp_dirty();
    }

    fn fp_write_single_bits(&mut self, rd: u8, rd_val: u32) {
        self.fp_register.write_single_bits(rd, rd_val);
        self.csr.mstatus.set_fp_dirty();
    }

    fn fp_load(&mut self, width: FpWidth, rd: u8, addr: u64) -> Result<(), ExecutionCond> {
        match width {
            FpWidth::Single => {
                let bits = self.load_u32(addr, Alignment::None)?;
                self.fp_write_single_bits(rd, bits);
            }
            FpWidth::Double => {
                let bits = self.load_u64(addr, Alignment::None)?;
                self.fp_write_bits(rd, bits);
            }
        };
        Ok(())
    }

    fn fp_store(&mut self, width: FpWidth, rs2: u8, addr: u64) -> Result<(), ExecutionCond> {
        match width {
            FpWidth::Single => {
                let bits = self.fp_register.read_bits(rs2) as u32;
                self.store_u32(addr, bits, Alignment::None)
            }
            FpWidth::Double => {
                let bits = self.fp_register.read_bits(rs2);
                self.store_u64(addr, bits, Alignment::None)
            }
        }
    }

    fn get_rounding_mode(&self, mut rm: FpRoundingMode) -> Result<RoundingMode, ExecutionCond> {
        if rm == FpRoundingMode::Dyn {
            let frm_rm = self.csr.fcsr.get_frm();
            if frm_rm >= 5 {
                return Err(ExecutionCond::FpError);
            }
            rm = FpRoundingMode::try_from(frm_rm as u8).unwrap();
        }
        let mode = match rm {
            FpRoundingMode::Rdn => RoundingMode::RdnTowardNegative,
            FpRoundingMode::Rup => RoundingMode::RupTowardPositive,
            FpRoundingMode::Rne => RoundingMode::RneTiesToEven,
            FpRoundingMode::Rmm => RoundingMode::RmmTiesToAway,
            FpRoundingMode::Rtz => RoundingMode::RtzTowardZero,
            _ => unreachable!("dyn has been handled ahead"),
        };
        Ok(mode)
    }

    #[allow(clippy::too_many_arguments)]
    fn fp_fused(
        &mut self,
        op: FpFusedOp,
        width: FpWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
        rs3: u8,
        rm: FpRoundingMode,
    ) -> Result<(), ExecutionCond> {
        let rounding_mode = self.get_rounding_mode(rm)?;
        self.fpu.flags.reset();
        match width {
            FpWidth::Single => {
                let rs1_val = self.fp_register.read_single(rs1);
                let rs2_val = self.fp_register.read_single(rs2);
                let rs3_val = self.fp_register.read_single(rs3);
                let rd_val = match op {
                    FpFusedOp::MulAdd => self.fpu.mul_add(rs1_val, rs2_val, rs3_val, rounding_mode),
                    FpFusedOp::NegMulAdd => {
                        self.fpu
                            .mul_add(rs1_val.neg(), rs2_val, rs3_val.neg(), rounding_mode)
                    }
                    FpFusedOp::MulSub => {
                        self.fpu
                            .mul_add(rs1_val, rs2_val, rs3_val.neg(), rounding_mode)
                    }
                    FpFusedOp::NegMulSub => {
                        self.fpu
                            .mul_add(rs1_val.neg(), rs2_val, rs3_val, rounding_mode)
                    }
                };
                self.fp_write_single(rd, rd_val);
            }
            FpWidth::Double => {
                let rs1_val = self.fp_register.read(rs1);
                let rs2_val = self.fp_register.read(rs2);
                let rs3_val = self.fp_register.read(rs3);
                let rd_val = match op {
                    FpFusedOp::MulAdd => self.fpu.mul_add(rs1_val, rs2_val, rs3_val, rounding_mode),
                    FpFusedOp::NegMulAdd => {
                        self.fpu
                            .mul_add(rs1_val.neg(), rs2_val, rs3_val.neg(), rounding_mode)
                    }
                    FpFusedOp::MulSub => {
                        self.fpu
                            .mul_add(rs1_val, rs2_val, rs3_val.neg(), rounding_mode)
                    }
                    FpFusedOp::NegMulSub => {
                        self.fpu
                            .mul_add(rs1_val.neg(), rs2_val, rs3_val, rounding_mode)
                    }
                };
                self.fp_write(rd, rd_val);
            }
        };
        self.csr.fcsr.accrue_fflags(self.fpu.flags.to_bits());
        Ok(())
    }

    fn fp_arith(
        &mut self,
        op: FpArithOp,
        width: FpWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
        rm: FpRoundingMode,
    ) -> Result<(), ExecutionCond> {
        let rounding_mode = self.get_rounding_mode(rm)?;
        self.fpu.flags.reset();
        match width {
            FpWidth::Single => {
                let rs1_val = self.fp_register.read_single(rs1);
                let rd_val = match op {
                    FpArithOp::Add => {
                        let rs2_val = self.fp_register.read_single(rs2);
                        self.fpu.add(rs1_val, rs2_val, rounding_mode)
                    }
                    FpArithOp::Sub => {
                        let rs2_val = self.fp_register.read_single(rs2);
                        self.fpu.sub(rs1_val, rs2_val, rounding_mode)
                    }
                    FpArithOp::Mul => {
                        let rs2_val = self.fp_register.read_single(rs2);
                        self.fpu.mul(rs1_val, rs2_val, rounding_mode)
                    }
                    FpArithOp::Div => {
                        let rs2_val = self.fp_register.read_single(rs2);
                        self.fpu.div(rs1_val, rs2_val, rounding_mode)
                    }
                    FpArithOp::Sqrt => self.fpu.sqrt(rs1_val, rounding_mode),
                };
                self.fp_write_single(rd, rd_val);
            }
            FpWidth::Double => {
                let rs1_val = self.fp_register.read(rs1);
                let rd_val = match op {
                    FpArithOp::Add => {
                        let rs2_val = self.fp_register.read(rs2);
                        self.fpu.add(rs1_val, rs2_val, rounding_mode)
                    }
                    FpArithOp::Sub => {
                        let rs2_val = self.fp_register.read(rs2);
                        self.fpu.sub(rs1_val, rs2_val, rounding_mode)
                    }
                    FpArithOp::Mul => {
                        let rs2_val = self.fp_register.read(rs2);
                        self.fpu.mul(rs1_val, rs2_val, rounding_mode)
                    }
                    FpArithOp::Div => {
                        let rs2_val = self.fp_register.read(rs2);
                        self.fpu.div(rs1_val, rs2_val, rounding_mode)
                    }
                    FpArithOp::Sqrt => self.fpu.sqrt(rs1_val, rounding_mode),
                };
                self.fp_write(rd, rd_val);
            }
        }
        self.csr.fcsr.accrue_fflags(self.fpu.flags.to_bits());
        Ok(())
    }

    fn fp_sgnj(
        &mut self,
        op: FpSgnjOp,
        width: FpWidth,
        rd: u8,
        rs1: u8,
        rs2: u8,
    ) -> Result<(), ExecutionCond> {
        match width {
            FpWidth::Single => {
                let mut rs1_val = self.fp_register.read_single(rs1);
                let rs2_val = self.fp_register.read_single(rs2);
                let sign = match op {
                    FpSgnjOp::Copy => rs2_val.sign(),
                    FpSgnjOp::Neg => !rs2_val.sign(),
                    FpSgnjOp::Xor => rs1_val.sign() ^ rs2_val.sign(),
                };
                rs1_val.set_sign(sign);
                self.fp_write_single(rd, rs1_val);
            }
            FpWidth::Double => {
                let mut rs1_val = self.fp_register.read(rs1);
                let rs2_val = self.fp_register.read(rs2);
                let sign = match op {
                    FpSgnjOp::Copy => rs2_val.sign(),
                    FpSgnjOp::Neg => !rs2_val.sign(),
                    FpSgnjOp::Xor => rs1_val.sign() ^ rs2_val.sign(),
                };
                rs1_val.set_sign(sign);
                self.fp_write(rd, rs1_val);
            }
        };
        Ok(())
    }

    fn fp_min(&mut self, width: FpWidth, rd: u8, rs1: u8, rs2: u8) -> Result<(), ExecutionCond> {
        self.fpu.flags.reset();
        match width {
            FpWidth::Single => {
                let rs1_val = self.fp_register.read_single(rs1);
                let rs2_val = self.fp_register.read_single(rs2);
                if rs1_val.is_signaling_nan() || rs2_val.is_signaling_nan() {
                    self.csr.fcsr.set_nv();
                }
                let rd_val = self.fpu.min(rs1_val, rs2_val);
                self.fp_write_single(rd, rd_val);
            }
            FpWidth::Double => {
                let rs1_val = self.fp_register.read(rs1);
                let rs2_val = self.fp_register.read(rs2);
                if rs1_val.is_signaling_nan() || rs2_val.is_signaling_nan() {
                    self.csr.fcsr.set_nv();
                }
                let rd_val = self.fpu.min(rs1_val, rs2_val);
                self.fp_write(rd, rd_val);
            }
        }
        self.csr.fcsr.accrue_fflags(self.fpu.flags.to_bits());
        Ok(())
    }

    fn fp_max(&mut self, width: FpWidth, rd: u8, rs1: u8, rs2: u8) -> Result<(), ExecutionCond> {
        self.fpu.flags.reset();
        match width {
            FpWidth::Single => {
                let rs1_val = self.fp_register.read_single(rs1);
                let rs2_val = self.fp_register.read_single(rs2);
                if rs1_val.is_signaling_nan() || rs2_val.is_signaling_nan() {
                    self.csr.fcsr.set_nv();
                }
                let rd_val = self.fpu.max(rs1_val, rs2_val);
                self.fp_write_single(rd, rd_val);
            }
            FpWidth::Double => {
                let rs1_val = self.fp_register.read(rs1);
                let rs2_val = self.fp_register.read(rs2);
                if rs1_val.is_signaling_nan() || rs2_val.is_signaling_nan() {
                    self.csr.fcsr.set_nv();
                }
                let rd_val = self.fpu.max(rs1_val, rs2_val);
                self.fp_write(rd, rd_val);
            }
        }
        self.csr.fcsr.accrue_fflags(self.fpu.flags.to_bits());
        Ok(())
    }

    fn fp_cmp(
        &mut self,
        op: FpCmpOp,
        rd: u8,
        width: FpWidth,
        rs1: u8,
        rs2: u8,
    ) -> Result<(), ExecutionCond> {
        self.fpu.flags.reset();
        match width {
            FpWidth::Single => {
                let rs1_val = self.fp_register.read_single(rs1);
                let rs2_val = self.fp_register.read_single(rs2);
                let cmp_res = match op {
                    FpCmpOp::Eq => self.fpu.eq(rs1_val, rs2_val),
                    FpCmpOp::Le => self.fpu.le(rs1_val, rs2_val),
                    FpCmpOp::Lt => self.fpu.lt(rs1_val, rs2_val),
                };
                self.register.write(rd, if cmp_res { 1 } else { 0 });
            }
            FpWidth::Double => {
                let rs1_val = self.fp_register.read(rs1);
                let rs2_val = self.fp_register.read(rs2);
                let cmp_res = match op {
                    FpCmpOp::Eq => self.fpu.eq(rs1_val, rs2_val),
                    FpCmpOp::Le => self.fpu.le(rs1_val, rs2_val),
                    FpCmpOp::Lt => self.fpu.lt(rs1_val, rs2_val),
                };
                self.register.write(rd, if cmp_res { 1 } else { 0 });
            }
        }
        self.csr.fcsr.accrue_fflags(self.fpu.flags.to_bits());
        Ok(())
    }

    fn fp_cvt(
        &mut self,
        typ: FpCvtType,
        rd: u8,
        rs1: u8,
        rm: FpRoundingMode,
    ) -> Result<(), ExecutionCond> {
        let rounding_mode = self.get_rounding_mode(rm)?;
        self.fpu.flags.reset();
        match typ {
            FpCvtType::FpToFp { fp_width } => match fp_width {
                FpWidth::Single => {
                    let rs1_val = self.fp_register.read(rs1);
                    let rd_val = self.fpu.to_f32(rs1_val, rounding_mode);
                    self.fp_write_single(rd, rd_val);
                }
                FpWidth::Double => {
                    let rs1_val = self.fp_register.read_single(rs1);
                    let rd_val = self.fpu.to_f64(rs1_val, rounding_mode);
                    self.fp_write(rd, rd_val);
                }
            },
            FpCvtType::FpToInt {
                ir_width,
                sign,
                fp_width,
            } => match fp_width {
                FpWidth::Single => {
                    let rs1_val = self.fp_register.read_single(rs1);
                    match ir_width {
                        IrWidth::Word => match sign {
                            Sign::Signed => {
                                let rd_val = self.fpu.to_i32(rs1_val, rounding_mode, true);
                                self.register.write_word(rd, rd_val);
                            }
                            Sign::Unsigned => {
                                let rd_val = self.fpu.to_u32(rs1_val, rounding_mode, true);
                                self.register.write_word(rd, rd_val as i32);
                            }
                        },
                        IrWidth::Double => match sign {
                            Sign::Signed => {
                                let rd_val = self.fpu.to_i64(rs1_val, rounding_mode, true);
                                self.register.write(rd, rd_val);
                            }
                            Sign::Unsigned => {
                                let rd_val = self.fpu.to_u64(rs1_val, rounding_mode, true);
                                self.register.write_unsigned(rd, rd_val);
                            }
                        },
                    }
                }
                FpWidth::Double => {
                    let rs1_val = self.fp_register.read(rs1);
                    match ir_width {
                        IrWidth::Word => match sign {
                            Sign::Signed => {
                                let rd_val = self.fpu.to_i32(rs1_val, rounding_mode, true);
                                self.register.write_word(rd, rd_val);
                            }
                            Sign::Unsigned => {
                                let rd_val = self.fpu.to_u32(rs1_val, rounding_mode, true);
                                self.register.write_word(rd, rd_val as i32);
                            }
                        },
                        IrWidth::Double => match sign {
                            Sign::Signed => {
                                let rd_val = self.fpu.to_i64(rs1_val, rounding_mode, true);
                                self.register.write(rd, rd_val);
                            }
                            Sign::Unsigned => {
                                let rd_val = self.fpu.to_u64(rs1_val, rounding_mode, true);
                                self.register.write_unsigned(rd, rd_val);
                            }
                        },
                    }
                }
            },
            FpCvtType::IntToFp {
                fp_width,
                ir_width,
                sign,
            } => match ir_width {
                IrWidth::Word => match sign {
                    Sign::Signed => {
                        let rs1_val = self.register.read_word(rs1);
                        match fp_width {
                            FpWidth::Single => {
                                let rd_val = self.fpu.f32_from_i32(rs1_val, rounding_mode);
                                self.fp_write_single(rd, rd_val);
                            }
                            FpWidth::Double => {
                                let rd_val = self.fpu.f64_from_i32(rs1_val);
                                self.fp_write(rd, rd_val);
                            }
                        }
                    }
                    Sign::Unsigned => {
                        let rs1_val = self.register.read_word_unsigned(rs1);
                        match fp_width {
                            FpWidth::Single => {
                                let rd_val = self.fpu.f32_from_u32(rs1_val, rounding_mode);
                                self.fp_write_single(rd, rd_val);
                            }
                            FpWidth::Double => {
                                let rd_val = self.fpu.f64_from_u32(rs1_val);
                                self.fp_write(rd, rd_val);
                            }
                        }
                    }
                },
                IrWidth::Double => match sign {
                    Sign::Signed => {
                        let rs1_val = self.register.read(rs1);
                        match fp_width {
                            FpWidth::Single => {
                                let rd_val = self.fpu.f32_from_i64(rs1_val, rounding_mode);
                                self.fp_write_single(rd, rd_val);
                            }
                            FpWidth::Double => {
                                let rd_val = self.fpu.f64_from_i64(rs1_val, rounding_mode);
                                self.fp_write(rd, rd_val);
                            }
                        }
                    }
                    Sign::Unsigned => {
                        let rs1_val = self.register.read_unsigned(rs1);
                        match fp_width {
                            FpWidth::Single => {
                                let rd_val = self.fpu.f32_from_u64(rs1_val, rounding_mode);
                                self.fp_write_single(rd, rd_val);
                            }
                            FpWidth::Double => {
                                let rd_val = self.fpu.f64_from_u64(rs1_val, rounding_mode);
                                self.fp_write(rd, rd_val);
                            }
                        }
                    }
                },
            },
        };
        self.csr.fcsr.accrue_fflags(self.fpu.flags.to_bits());
        Ok(())
    }

    fn fp_mov(
        &mut self,
        typ: FpMovType,
        width: FpWidth,
        rd: u8,
        rs1: u8,
    ) -> Result<(), ExecutionCond> {
        match typ {
            FpMovType::FpToInt => match width {
                FpWidth::Single => {
                    let rd_val = self.fp_register.read_bits(rs1) as u32;
                    self.register.write_word(rd, rd_val as i32);
                }
                FpWidth::Double => {
                    let rd_val = self.fp_register.read_bits(rs1);
                    self.register.write_unsigned(rd, rd_val);
                }
            },
            FpMovType::IntToFp => match width {
                FpWidth::Single => {
                    let rd_val = self.register.read_word_unsigned(rs1);
                    self.fp_write_single_bits(rd, rd_val);
                }
                FpWidth::Double => {
                    let rd_val = self.register.read_unsigned(rs1);
                    self.fp_write_bits(rd, rd_val);
                }
            },
        };
        Ok(())
    }

    fn fp_class(&mut self, rd: u8, width: FpWidth, rs1: u8) -> Result<(), ExecutionCond> {
        let rd_val: u32 = match width {
            FpWidth::Single => {
                let val = self.fp_register.read_single(rs1);
                if val.is_negative_infinity() {
                    0x1
                } else if val.is_negative_normal() {
                    0x2
                } else if val.is_negative_subnormal() {
                    0x4
                } else if val.is_negative_zero() {
                    0x8
                } else if val.is_positive_zero() {
                    0x10
                } else if val.is_positive_subnormal() {
                    0x20
                } else if val.is_positive_normal() {
                    0x40
                } else if val.is_positive_infinity() {
                    0x80
                } else if val.is_signaling_nan() {
                    0x100
                } else {
                    // qNaN
                    0x200
                }
            }
            FpWidth::Double => {
                let val = self.fp_register.read(rs1);
                if val.is_negative_infinity() {
                    0x1
                } else if val.is_negative_normal() {
                    0x2
                } else if val.is_negative_subnormal() {
                    0x4
                } else if val.is_negative_zero() {
                    0x8
                } else if val.is_positive_zero() {
                    0x10
                } else if val.is_positive_subnormal() {
                    0x20
                } else if val.is_positive_normal() {
                    0x40
                } else if val.is_positive_infinity() {
                    0x80
                } else if val.is_signaling_nan() {
                    0x100
                } else {
                    // qNaN
                    0x200
                }
            }
        };
        self.register.write_word_unsigned(rd, rd_val);
        Ok(())
    }

    fn execute_fp_ir(&mut self, fp_ir: &FpIr) -> Result<(), ExecutionCond> {
        use FpIr::*;
        match *fp_ir {
            Load {
                width,
                rd,
                imm,
                rs1,
            } => self.fp_load(width, rd, self.effective_addr(&imm, rs1)),
            Store {
                width,
                rs2,
                imm,
                rs1,
            } => self.fp_store(width, rs2, self.effective_addr(&imm, rs1)),
            Fused {
                op,
                width,
                rd,
                rs1,
                rs2,
                rs3,
                rm,
            } => self.fp_fused(op, width, rd, rs1, rs2, rs3, rm),
            Arith {
                op,
                width,
                rd,
                rs1,
                rs2,
                rm,
            } => self.fp_arith(op, width, rd, rs1, rs2, rm),
            SgnJ {
                op,
                width,
                rd,
                rs1,
                rs2,
            } => self.fp_sgnj(op, width, rd, rs1, rs2),
            Min {
                width,
                rd,
                rs1,
                rs2,
            } => self.fp_min(width, rd, rs1, rs2),
            Max {
                width,
                rd,
                rs1,
                rs2,
            } => self.fp_max(width, rd, rs1, rs2),
            Cmp {
                op,
                rd,
                width,
                rs1,
                rs2,
            } => self.fp_cmp(op, rd, width, rs1, rs2),
            Cvt { typ, rd, rs1, rm } => self.fp_cvt(typ, rd, rs1, rm),
            Mov {
                typ,
                width,
                rd,
                rs1,
            } => self.fp_mov(typ, width, rd, rs1),
            Class { rd, width, rs1 } => self.fp_class(rd, width, rs1),
        }
    }

    fn execute_ir(&mut self, ir: &ir::Ir) -> Result<u64, ExecutionCond> {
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
                    &Sret => return self.sret(),
                    &Mret => return self.mret(),
                    &Fence | &FenceI | &Wfi | &SfenceVma { .. } => (),
                    &Csr { op, rd, var, csr } => {
                        let old_val = self
                            .csr(op, csr, var)
                            .map_err(|_| ExecutionCond::CsrError)?;
                        self.register.write_unsigned(rd, old_val);
                    }
                    Atom(atom_ir) => self.execute_atom_ir(atom_ir)?,
                    Fp(fp_ir) => {
                        if !self.csr.mstatus.is_fp_enabled() {
                            return Err(ExecutionCond::FpError);
                        }
                        self.execute_fp_ir(fp_ir)?;
                    }
                };
                Ok(self.next_pc(regular_ir.len()))
            }
            Ir::Compressed(compressed_ir) => {
                use ir::CompressedIr::*;
                match *compressed_ir {
                    Addi4spn { rd, imm } => {
                        self.add(IrWidth::Double, Sign::Unsigned, rd, 2, Var::Imm(imm))
                    }
                    Fld { rd, imm, rs1 } => {
                        if !self.csr.mstatus.is_fp_enabled() {
                            return Err(ExecutionCond::FpError);
                        }
                        let addr = self.effective_addr(&imm, rs1);
                        self.fp_load(FpWidth::Double, rd, addr)?;
                    }
                    Fldsp { rd, imm } => {
                        if !self.csr.mstatus.is_fp_enabled() {
                            return Err(ExecutionCond::FpError);
                        }
                        let addr = self.effective_addr(&imm, 2);
                        self.fp_load(FpWidth::Double, rd, addr)?;
                    }
                    Fsd { rs2, imm, rs1 } => {
                        if !self.csr.mstatus.is_fp_enabled() {
                            return Err(ExecutionCond::FpError);
                        }
                        let addr = self.effective_addr(&imm, rs1);
                        self.fp_store(FpWidth::Double, rs2, addr)?;
                    }
                    Fsdsp { rs2, imm } => {
                        if !self.csr.mstatus.is_fp_enabled() {
                            return Err(ExecutionCond::FpError);
                        }
                        let addr = self.effective_addr(&imm, 2);
                        self.fp_store(FpWidth::Double, rs2, addr)?;
                    }
                    Load {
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
                    Store {
                        width,
                        rs2,
                        imm,
                        rs1,
                    } => self.store(width, rs2, self.effective_addr(&imm, rs1), Alignment::None)?,
                    Add { width, rd, var } => self.add(width, Sign::Signed, rd, rd, var),
                    Li { rd, imm } => self.li(rd, &imm),
                    Addi16sp { imm } => {
                        self.add(IrWidth::Double, Sign::Signed, 2, 2, Var::Imm(imm))
                    }
                    Lui { rd, imm } => self.li(rd, &imm),
                    Shr { typ, rd, imm } => self.shr(typ, IrWidth::Double, rd, rd, Var::Imm(imm)),
                    Shl { rd, imm } => self.shl(IrWidth::Double, rd, rd, Var::Imm(imm)),
                    Sub { width, rd, rs2 } => self.sub(width, rd, rd, rs2),
                    Xor { rd, rs2 } => self.xor(rd, rd, Var::Reg(rs2)),
                    Or { rd, rs2 } => self.or(rd, rd, Var::Reg(rs2)),
                    And { rd, var } => self.and(rd, rd, var),
                    J { imm } => return Ok(self.jump_pc(i64::from(&imm))),
                    Beqz { rs1, imm } => {
                        if let Some(target) = self.branch(Sign::Unsigned, Cmp::Eq, rs1, 0, &imm) {
                            return Ok(target);
                        }
                    }
                    Bnez { rs1, imm } => {
                        if let Some(target) = self.branch(Sign::Unsigned, Cmp::Ne, rs1, 0, &imm) {
                            return Ok(target);
                        }
                    }
                    Jr { rs1 } => return Ok(self.jalr(0, &Imm::zero(), rs1, compressed_ir.len())),
                    Jalr { rs1 } => {
                        return Ok(self.jalr(1, &Imm::zero(), rs1, compressed_ir.len()));
                    }
                    Mv { rd, rs2 } => self.register.mov(rd, rs2),
                    Ebreak => return Err(ExecutionCond::Breakpoint),
                    Swsp { rs2, imm } => self.store(
                        BusWidth::Word,
                        rs2,
                        self.effective_addr(&imm, 2),
                        Alignment::None,
                    )?,
                    Sdsp { rs2, imm } => self.store(
                        BusWidth::Double,
                        rs2,
                        self.effective_addr(&imm, 2),
                        Alignment::None,
                    )?,
                };
                Ok(self.next_pc(compressed_ir.len()))
            }
        }
    }

    fn sret(&mut self) -> Result<u64, ExecutionCond> {
        let (mode, pc) = self
            .csr
            .sret(self.mode)
            .map_err(|_| ExecutionCond::ModeError)?;
        self.mode = mode;
        Ok(pc)
    }

    fn mret(&mut self) -> Result<u64, ExecutionCond> {
        let (mode, pc) = self
            .csr
            .mret(self.mode)
            .map_err(|_| ExecutionCond::ModeError)?;
        self.mode = mode;
        Ok(pc)
    }

    fn load_ir_code(&mut self, addr: u64) -> Result<IrCode, Exception> {
        let addr = self
            .mmu
            .translate(
                Access::LoadInstruction,
                addr,
                self.mode,
                &mut self.bus,
                &self.csr,
            )
            .map_err(|_| Exception::InstructionPageFault(addr))?;
        let addr = addr.address;
        let low_byte = self
            .bus
            .load_u8(addr, Alignment::Custom(2))
            .map_err(Self::map_load_ir_error)?;
        if low_byte & 0b11 == 0b11 {
            Ok(IrCode::Regular(
                self.bus
                    .load_u32(addr, Alignment::None)
                    .map_err(Self::map_load_ir_error)?,
            ))
        } else {
            Ok(IrCode::Compressed(
                self.bus
                    .load_u16(addr, Alignment::None)
                    .map_err(Self::map_load_ir_error)?,
            ))
        }
    }

    fn parse_ir_code(ir_code: &IrCode) -> Result<Ir, IrError> {
        Ir::try_from(ir_code)
    }

    fn map_mmu_error(err: MmuError) -> ExecutionCond {
        match err {
            MmuError::Instruction { vaddr } => ExecutionCond::InstructionPageFault { vaddr },
            MmuError::Load { vaddr } => ExecutionCond::LoadPageFault { vaddr },
            MmuError::Store { vaddr } => ExecutionCond::StorePageFault { vaddr },
        }
    }

    fn map_load_error(err: LoadError) -> ExecutionCond {
        match err {
            LoadError::LoadAddressMisaligned { addr } => {
                ExecutionCond::LoadAddressMisaligned { addr }
            }
            LoadError::LoadAccessFault { addr } => ExecutionCond::LoadAccessFault { addr },
        }
    }

    fn map_store_error(err: StoreError) -> ExecutionCond {
        match err {
            StoreError::StoreAddressMisaligned { addr } => {
                ExecutionCond::StoreAddressMisaligned { addr }
            }
            StoreError::StoreAccessFault { addr } => ExecutionCond::StoreAccessFault { addr },
        }
    }

    fn map_load_ir_error(err: LoadError) -> Exception {
        match err {
            LoadError::LoadAddressMisaligned { addr } => {
                Exception::InstructionAddressMisaligned(addr)
            }
            LoadError::LoadAccessFault { addr } => Exception::InstructionAccessFault(addr),
        }
    }

    fn map_parse_ir_error(err: IrError) -> Exception {
        match err {
            IrError::InvalidIrCode(ir_code) => Exception::IllegalInstruction(u64::from(&ir_code)),
        }
    }

    fn map_execute_ir_error(&self, err: ExecutionCond, ir_code: &IrCode) -> Exception {
        match err {
            ExecutionCond::Breakpoint => Exception::Breakpoint(self.pc),
            ExecutionCond::LoadAddressMisaligned { addr } => Exception::LoadAddressMisaligned(addr),
            ExecutionCond::LoadAccessFault { addr } => Exception::LoadAccessFault(addr),
            ExecutionCond::StoreAddressMisaligned { addr } => {
                Exception::StoreAddressMisaligned(addr)
            }
            ExecutionCond::StoreAccessFault { addr } => Exception::StoreAccessFault(addr),
            ExecutionCond::EnvironmentCall => match self.mode {
                Mode::User => Exception::UserEcall,
                Mode::Supervisor => Exception::SupervisorEcall,
                Mode::Machine => Exception::MachineEcall,
            },
            ExecutionCond::FpError => IllegalInstruction(u64::from(ir_code)),
            ExecutionCond::CsrError => IllegalInstruction(u64::from(ir_code)),
            ExecutionCond::ModeError => IllegalInstruction(u64::from(ir_code)),
            ExecutionCond::InstructionPageFault { vaddr } => Exception::InstructionPageFault(vaddr),
            ExecutionCond::LoadPageFault { vaddr } => Exception::LoadPageFault(vaddr),
            ExecutionCond::StorePageFault { vaddr } => Exception::StorePageFault(vaddr),
        }
    }
}
