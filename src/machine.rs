mod csr;
mod device;
mod fdt;
mod instruction;
mod memory;
mod mmu;
mod mode;
mod register;

use csr::CsrFile;
use device::{Clint, Plic, Uart};
use instruction::{AtomicOperation, AtomicWidth, Instruction};
use memory::Memory;
use mmu::{AccessType, TranslationFault};
use mode::Mode;
use register::Register;

use anyhow::Ok;

#[derive(Clone, Copy)]
enum CsrOperation {
    Write,
    Set,
    Clear,
}

pub enum RetCode {
    Cont,
    Halt,
}

pub struct Machine {
    mode: Mode,
    csr: CsrFile,
    register: Register,
    memory: Memory,
    uart: Uart,
    clint: Clint,
    plic: Plic,
    pc: usize,
    exception_taken: bool,
    reservation: Option<(usize, AtomicWidth)>,
    halt_on_ebreak: bool,
}

impl Machine {
    pub fn new(memory_size: usize) -> Self {
        Self::build(memory_size, 0, 0, true)
    }

    pub fn with_ram(memory_size: usize, ram_base: usize, entry_pc: usize) -> Self {
        Self::build(memory_size, ram_base, entry_pc, false)
    }

    fn build(memory_size: usize, ram_base: usize, entry_pc: usize, halt_on_ebreak: bool) -> Self {
        Self {
            mode: Mode::Machine,
            csr: CsrFile::default(),
            register: Register::new(),
            memory: Memory::new_at(ram_base, memory_size),
            uart: Uart::default(),
            clint: Clint::default(),
            plic: Plic::default(),
            pc: entry_pc,
            exception_taken: false,
            reservation: None,
            halt_on_ebreak,
        }
    }

    pub fn load_bin(&mut self, addr: usize, bin: &[u8]) -> anyhow::Result<()> {
        self.memory.store_slice(addr, bin)
    }

    pub fn set_boot_registers(&mut self, hart_id: u64, fdt_address: u64) {
        self.register.write_u(10, hart_id);
        self.register.write_u(11, fdt_address);
    }

    pub fn uart_output(&self) -> &[u8] {
        self.uart.output()
    }

    pub fn boot_fdt(ram_base: u64, ram_size: u64) -> Vec<u8> {
        fdt::vm_dtb(ram_base, ram_size)
    }

    pub fn linux_boot_fdt(
        ram_base: u64,
        ram_size: u64,
        bootargs: &str,
        initrd: (u64, u64),
    ) -> Vec<u8> {
        fdt::vm_dtb_with_boot(ram_base, ram_size, Some(bootargs), Some(initrd))
    }

    pub fn uart_receive_byte(&mut self, byte: u8) {
        self.uart.receive_byte(byte);
    }

    fn translate_address(
        &mut self,
        addr: usize,
        access: AccessType,
    ) -> Result<usize, TranslationFault> {
        mmu::translate(
            &mut self.memory,
            self.mode,
            self.csr.satp(),
            self.csr.mstatus(),
            addr as u64,
            access,
        )
    }

    fn load_memory(
        &mut self,
        addr: usize,
        width: usize,
        access: AccessType,
    ) -> Result<u64, TranslationFault> {
        let physical_addr = self.translate_address(addr, access)?;
        if let Some(value) = self.uart.read(physical_addr, width) {
            return std::result::Result::Ok(value);
        }
        if let Some(value) = self.clint.read(physical_addr, width, self.csr.cycle()) {
            return std::result::Result::Ok(value);
        }
        if let Some(value) = self.plic.read(physical_addr, width) {
            return std::result::Result::Ok(value);
        }
        let result = match width {
            1 => self.memory.load_u8(physical_addr).map(u64::from),
            2 => self.memory.load_u16(physical_addr).map(u64::from),
            4 => self.memory.load_u32(physical_addr).map(u64::from),
            8 => self.memory.load_u64(physical_addr),
            _ => return Err(TranslationFault::Access),
        };
        result.map_err(|_| TranslationFault::Access)
    }

    fn store_memory(
        &mut self,
        addr: usize,
        width: usize,
        value: u64,
    ) -> Result<(), TranslationFault> {
        let physical_addr = self.translate_address(addr, AccessType::Store)?;
        if self.uart.write(physical_addr, width, value)
            || self.clint.write(physical_addr, width, value)
            || self.plic.write(physical_addr, width, value)
        {
            self.invalidate_reservation(physical_addr, width);
            return std::result::Result::Ok(());
        }
        if width > 8 {
            return Err(TranslationFault::Access);
        }
        self.memory
            .store_slice(physical_addr, &value.to_le_bytes()[..width])
            .map_err(|_| TranslationFault::Access)?;
        self.invalidate_reservation(physical_addr, width);
        std::result::Result::Ok(())
    }

    fn invalidate_reservation(&mut self, addr: usize, width: usize) {
        let Some((reserved_addr, reserved_width)) = self.reservation else {
            return;
        };
        let reserved_size = match reserved_width {
            AtomicWidth::Word => 4,
            AtomicWidth::Double => 8,
        };
        let Some(end) = addr.checked_add(width) else {
            self.reservation = None;
            return;
        };
        let Some(reserved_end) = reserved_addr.checked_add(reserved_size) else {
            self.reservation = None;
            return;
        };
        if addr < reserved_end && reserved_addr < end {
            self.reservation = None;
        }
    }

    fn load_atomic(&self, addr: usize, width: AtomicWidth) -> anyhow::Result<u64> {
        match width {
            AtomicWidth::Word => Ok(self.memory.load_u32(addr)? as u64),
            AtomicWidth::Double => self.memory.load_u64(addr),
        }
    }

    fn store_atomic(&mut self, addr: usize, width: AtomicWidth, value: u64) -> anyhow::Result<()> {
        match width {
            AtomicWidth::Word => self
                .memory
                .store_slice(addr, &(value as u32).to_le_bytes())?,
            AtomicWidth::Double => self.memory.store_slice(addr, &value.to_le_bytes())?,
        }
        self.invalidate_reservation(
            addr,
            match width {
                AtomicWidth::Word => 4,
                AtomicWidth::Double => 8,
            },
        );
        Ok(())
    }

    fn execute_atomic(
        &mut self,
        op: AtomicOperation,
        width: AtomicWidth,
        rd: usize,
        rs1: usize,
        rs2: usize,
    ) {
        let addr = self.register.read_u(rs1) as usize;
        let size = match width {
            AtomicWidth::Word => 4,
            AtomicWidth::Double => 8,
        };
        let is_store = !matches!(op, AtomicOperation::LoadReserved);
        if addr & (size - 1) != 0 {
            self.take_exception(if is_store { 6 } else { 4 }, addr as u64);
            return;
        }

        let access = if is_store {
            AccessType::Store
        } else {
            AccessType::Load
        };
        let physical_addr = match self.translate_address(addr, access) {
            std::result::Result::Ok(physical_addr) => physical_addr,
            Err(fault) => {
                self.take_exception(fault.cause(access), addr as u64);
                return;
            }
        };

        if op == AtomicOperation::StoreConditional {
            let success = self.reservation == Some((physical_addr, width));
            self.reservation = None;
            if !success {
                self.register.write_u(rd, 1);
                self.advance_pc();
                return;
            }
            let value = self.register.read_u(rs2);
            if self.store_atomic(physical_addr, width, value).is_err() {
                self.take_exception(TranslationFault::Access.cause(access), addr as u64);
                return;
            }
            self.register.write_u(rd, 0);
            self.advance_pc();
            return;
        }

        let old = match self.load_atomic(physical_addr, width) {
            anyhow::Result::Ok(value) => value,
            Err(_) => {
                self.take_exception(TranslationFault::Access.cause(access), addr as u64);
                return;
            }
        };
        if op == AtomicOperation::LoadReserved {
            self.reservation = Some((physical_addr, width));
            match width {
                AtomicWidth::Word => self.register.write_wu(rd, old as u32),
                AtomicWidth::Double => self.register.write_u(rd, old),
            }
            self.advance_pc();
            return;
        }

        let source = self.register.read_u(rs2);
        let (old_result, new_value) = match width {
            AtomicWidth::Word => {
                let old = old as u32;
                let source = source as u32;
                let new = match op {
                    AtomicOperation::Swap => source,
                    AtomicOperation::Add => old.wrapping_add(source),
                    AtomicOperation::Xor => old ^ source,
                    AtomicOperation::And => old & source,
                    AtomicOperation::Or => old | source,
                    AtomicOperation::Min => {
                        if (old as i32) < (source as i32) {
                            old
                        } else {
                            source
                        }
                    }
                    AtomicOperation::Max => {
                        if (old as i32) > (source as i32) {
                            old
                        } else {
                            source
                        }
                    }
                    AtomicOperation::MinUnsigned => old.min(source),
                    AtomicOperation::MaxUnsigned => old.max(source),
                    AtomicOperation::LoadReserved | AtomicOperation::StoreConditional => {
                        unreachable!()
                    }
                };
                (old as u64, new as u64)
            }
            AtomicWidth::Double => {
                let new = match op {
                    AtomicOperation::Swap => source,
                    AtomicOperation::Add => old.wrapping_add(source),
                    AtomicOperation::Xor => old ^ source,
                    AtomicOperation::And => old & source,
                    AtomicOperation::Or => old | source,
                    AtomicOperation::Min => {
                        if (old as i64) < (source as i64) {
                            old
                        } else {
                            source
                        }
                    }
                    AtomicOperation::Max => {
                        if (old as i64) > (source as i64) {
                            old
                        } else {
                            source
                        }
                    }
                    AtomicOperation::MinUnsigned => old.min(source),
                    AtomicOperation::MaxUnsigned => old.max(source),
                    AtomicOperation::LoadReserved | AtomicOperation::StoreConditional => {
                        unreachable!()
                    }
                };
                (old, new)
            }
        };
        if self.store_atomic(physical_addr, width, new_value).is_err() {
            self.take_exception(TranslationFault::Access.cause(access), addr as u64);
            return;
        }
        match width {
            AtomicWidth::Word => self.register.write_wu(rd, old_result as u32),
            AtomicWidth::Double => self.register.write_u(rd, old_result),
        }
        self.advance_pc();
    }
    pub fn call_r<F: Fn(i64, i64) -> i64>(&mut self, rd: usize, rs1: usize, rs2: usize, f: F) {
        let (rs1_val, rs2_val) = self.register.read_pair(rs1, rs2);
        let rd_val = f(rs1_val, rs2_val);
        self.register.write(rd, rd_val);
    }

    pub fn call_ru<F: Fn(u64, u64) -> u64>(&mut self, rd: usize, rs1: usize, rs2: usize, f: F) {
        let (rs1_val, rs2_val) = self.register.read_pairu(rs1, rs2);
        let rd_val = f(rs1_val, rs2_val);
        self.register.write_u(rd, rd_val);
    }

    pub fn call_rw<F: Fn(i32, i32) -> i32>(&mut self, rd: usize, rs1: usize, rs2: usize, f: F) {
        let (rs1_val, rs2_val) = self.register.read_pairw(rs1, rs2);
        let rd_val = f(rs1_val, rs2_val);
        self.register.write_w(rd, rd_val);
    }

    pub fn call_rwu<F: Fn(u32, u32) -> u32>(&mut self, rd: usize, rs1: usize, rs2: usize, f: F) {
        let (rs1_val, rs2_val) = self.register.read_pairwu(rs1, rs2);
        let rd_val = f(rs1_val, rs2_val);
        self.register.write_wu(rd, rd_val);
    }

    pub fn call_i<F: Fn(i64, i64) -> i64>(&mut self, rd: usize, rs1: usize, imm: i64, f: F) {
        let rs1_val = self.register.read(rs1);
        let rd_val = f(rs1_val, imm);
        self.register.write(rd, rd_val);
    }

    pub fn call_iw<F: Fn(i32, i32) -> i32>(&mut self, rd: usize, rs1: usize, imm: i32, f: F) {
        let rs1_val = self.register.read_w(rs1);
        let rd_val = f(rs1_val, imm);
        self.register.write_w(rd, rd_val);
    }

    pub fn call_iu<F: Fn(u64, u64) -> u64>(&mut self, rd: usize, rs1: usize, imm: u64, f: F) {
        let rs1_val = self.register.read_u(rs1);
        let rd_val = f(rs1_val, imm);
        self.register.write_u(rd, rd_val);
    }

    pub fn call_iwu<F: Fn(u32, u32) -> u32>(&mut self, rd: usize, rs1: usize, imm: u32, f: F) {
        let rs1_val = self.register.read_wu(rs1);
        let rd_val = f(rs1_val, imm);
        self.register.write_wu(rd, rd_val);
    }

    fn advance_pc(&mut self) {
        self.pc = self.pc.wrapping_add(4);
    }

    fn jump(&mut self, offset: i64) {
        self.pc = self.pc.wrapping_add_signed(offset as isize);
    }

    fn effective_addr(&self, rs1: usize, imm: i64) -> usize {
        self.register.read_u(rs1).wrapping_add_signed(imm) as usize
    }

    fn div_i64(dividend: i64, divisor: i64) -> i64 {
        if divisor == 0 {
            -1
        } else if dividend == i64::MIN && divisor == -1 {
            i64::MIN
        } else {
            dividend / divisor
        }
    }

    fn div_u64(dividend: u64, divisor: u64) -> u64 {
        dividend.checked_div(divisor).unwrap_or(u64::MAX)
    }

    fn rem_i64(dividend: i64, divisor: i64) -> i64 {
        if divisor == 0 {
            dividend
        } else if dividend == i64::MIN && divisor == -1 {
            0
        } else {
            dividend % divisor
        }
    }

    fn rem_u64(dividend: u64, divisor: u64) -> u64 {
        dividend.checked_rem(divisor).unwrap_or(dividend)
    }

    fn div_i32(dividend: i32, divisor: i32) -> i32 {
        if divisor == 0 {
            -1
        } else if dividend == i32::MIN && divisor == -1 {
            i32::MIN
        } else {
            dividend / divisor
        }
    }

    fn div_u32(dividend: u32, divisor: u32) -> u32 {
        dividend.checked_div(divisor).unwrap_or(u32::MAX)
    }

    fn rem_i32(dividend: i32, divisor: i32) -> i32 {
        if divisor == 0 {
            dividend
        } else if dividend == i32::MIN && divisor == -1 {
            0
        } else {
            dividend % divisor
        }
    }

    fn rem_u32(dividend: u32, divisor: u32) -> u32 {
        dividend.checked_rem(divisor).unwrap_or(dividend)
    }

    fn take_exception(&mut self, cause: u64, value: u64) {
        self.exception_taken = true;
        let (mode, vector) = self
            .csr
            .take_exception(self.mode, self.pc as u64, cause, value);
        self.mode = mode;
        self.pc = vector as usize;
    }

    fn take_interrupt(&mut self, cause: u64) {
        self.exception_taken = true;
        let (mode, vector) = self.csr.take_interrupt(self.mode, self.pc as u64, cause);
        self.mode = mode;
        self.pc = vector as usize;
    }

    fn refresh_interrupt_lines(&mut self) {
        self.plic
            .update_uart_interrupt(self.uart.interrupt_pending());
        let (machine_external, supervisor_external) = self.plic.external_interrupts();
        let mut pending = 0;
        if self.clint.software_interrupt_pending() {
            pending |= 1 << 3;
        }
        if self.clint.timer_interrupt_pending(self.csr.cycle()) {
            pending |= 1 << 7;
        }
        if machine_external {
            pending |= 1 << 11;
        }
        if supervisor_external {
            pending |= 1 << 9;
        }
        self.csr
            .set_hardware_interrupts((1 << 3) | (1 << 7) | (1 << 9) | (1 << 11), pending);
    }

    fn execute_csr(
        &mut self,
        instruction: &Instruction,
        rd: usize,
        csr: usize,
        source: u64,
        operation: CsrOperation,
    ) -> anyhow::Result<RetCode> {
        let result = match operation {
            CsrOperation::Write => self.csr.write(self.mode, csr, source),
            CsrOperation::Set => self.csr.set(self.mode, csr, source),
            CsrOperation::Clear => self.csr.clear(self.mode, csr, source),
        };
        match result {
            anyhow::Result::Ok(old) => {
                self.register.write_u(rd, old);
                self.advance_pc();
            }
            Err(_) => self.take_exception(2, u32::from(instruction.clone()) as u64),
        }
        Ok(RetCode::Cont)
    }

    pub fn execute_ir(&mut self, inst: &Instruction) -> anyhow::Result<RetCode> {
        use Instruction::*;
        match inst {
            &Add { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, i64::wrapping_add);
                self.advance_pc();
            }
            &Sub { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, i64::wrapping_sub);
                self.advance_pc();
            }
            &Xor { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, |x, y| x ^ y);
                self.advance_pc();
            }
            &Or { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, |x, y| x | y);
                self.advance_pc();
            }
            &And { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, |x, y| x & y);
                self.advance_pc();
            }
            &Sll { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, |x, y| x << (y & 0x3f));
                self.advance_pc();
            }
            &Srl { rd, rs1, rs2 } => {
                self.call_ru(rd, rs1, rs2, |x, y| x >> (y & 0x3f));
                self.advance_pc();
            }
            &Sra { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, |x, y| x >> (y & 0x3f));
                self.advance_pc();
            }
            &Slt { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, |x, y| if x < y { 1 } else { 0 });
                self.advance_pc();
            }
            &Sltu { rd, rs1, rs2 } => {
                self.call_ru(rd, rs1, rs2, |x, y| if x < y { 1 } else { 0 });
                self.advance_pc();
            }
            &Mul { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, i64::wrapping_mul);
                self.advance_pc();
            }
            &Mulh { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, |x, y| ((x as i128 * y as i128) >> 64) as i64);
                self.advance_pc();
            }
            &Mulhsu { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, |x, y| ((x as i128 * y as i128) >> 64) as i64);
                self.advance_pc();
            }
            &Mulhu { rd, rs1, rs2 } => {
                self.call_ru(rd, rs1, rs2, |x, y| ((x as u128 * y as u128) >> 64) as u64);
                self.advance_pc();
            }
            &Div { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, Self::div_i64);
                self.advance_pc();
            }
            &Divu { rd, rs1, rs2 } => {
                self.call_ru(rd, rs1, rs2, Self::div_u64);
                self.advance_pc();
            }
            &Rem { rd, rs1, rs2 } => {
                self.call_r(rd, rs1, rs2, Self::rem_i64);
                self.advance_pc();
            }
            &Remu { rd, rs1, rs2 } => {
                self.call_ru(rd, rs1, rs2, Self::rem_u64);
                self.advance_pc();
            }
            &Addw { rd, rs1, rs2 } => {
                self.call_rw(rd, rs1, rs2, i32::wrapping_add);
                self.advance_pc();
            }
            &Subw { rd, rs1, rs2 } => {
                self.call_rw(rd, rs1, rs2, i32::wrapping_sub);
                self.advance_pc();
            }
            &Sllw { rd, rs1, rs2 } => {
                self.call_rw(rd, rs1, rs2, |x, y| x << (y & 0x1f));
                self.advance_pc();
            }
            &Srlw { rd, rs1, rs2 } => {
                self.call_rwu(rd, rs1, rs2, |x, y| x >> (y & 0x1f));
                self.advance_pc();
            }
            &Sraw { rd, rs1, rs2 } => {
                self.call_rw(rd, rs1, rs2, |x, y| x >> (y & 0x1f));
                self.advance_pc();
            }
            &Mulw { rd, rs1, rs2 } => {
                self.call_rw(rd, rs1, rs2, i32::wrapping_mul);
                self.advance_pc();
            }
            &Divw { rd, rs1, rs2 } => {
                self.call_rw(rd, rs1, rs2, Self::div_i32);
                self.advance_pc();
            }
            &Divuw { rd, rs1, rs2 } => {
                self.call_rwu(rd, rs1, rs2, Self::div_u32);
                self.advance_pc();
            }
            &Remw { rd, rs1, rs2 } => {
                self.call_rw(rd, rs1, rs2, Self::rem_i32);
                self.advance_pc();
            }
            &Remuw { rd, rs1, rs2 } => {
                self.call_rwu(rd, rs1, rs2, Self::rem_u32);
                self.advance_pc();
            }
            &Addi { rd, rs1, imm } => {
                self.call_i(rd, rs1, imm, i64::wrapping_add);
                self.advance_pc();
            }
            &Xori { rd, rs1, imm } => {
                self.call_i(rd, rs1, imm, |x, y| x ^ y);
                self.advance_pc();
            }
            &Ori { rd, rs1, imm } => {
                self.call_i(rd, rs1, imm, |x, y| x | y);
                self.advance_pc();
            }
            &Andi { rd, rs1, imm } => {
                self.call_i(rd, rs1, imm, |x, y| x & y);
                self.advance_pc();
            }
            &Slli { rd, rs1, imm } => {
                self.call_iu(rd, rs1, imm as u64, |x, y| x << (y & 0x3f));
                self.advance_pc();
            }
            &Srli { rd, rs1, imm } => {
                self.call_iu(rd, rs1, imm as u64, |x, y| x >> (y & 0x3f));
                self.advance_pc();
            }
            &Srai { rd, rs1, imm } => {
                self.call_i(rd, rs1, imm as i64, |x, y| x >> (y & 0x3f));
                self.advance_pc();
            }
            &Slti { rd, rs1, imm } => {
                self.call_i(rd, rs1, imm, |x, y| if x < y { 1 } else { 0 });
                self.advance_pc();
            }
            &Sltiu { rd, rs1, imm } => {
                self.call_iu(rd, rs1, imm, |x, y| if x < y { 1 } else { 0 });
                self.advance_pc();
            }
            &Addiw { rd, rs1, imm } => {
                self.call_iw(rd, rs1, imm, i32::wrapping_add);
                self.advance_pc();
            }
            &Slliw { rd, rs1, imm } => {
                self.call_iw(rd, rs1, imm, |x, y| x << (y & 0x1f));
                self.advance_pc();
            }
            &Srliw { rd, rs1, imm } => {
                self.call_iwu(rd, rs1, imm, |x, y| x >> (y & 0x1f));
                self.advance_pc();
            }
            &Sraiw { rd, rs1, imm } => {
                self.call_iw(rd, rs1, imm, |x, y| x >> (y & 0x1f));
                self.advance_pc();
            }
            &Lb { rd, rs1, imm } => {
                let addr = self.effective_addr(rs1, imm);
                match self.load_memory(addr, 1, AccessType::Load) {
                    anyhow::Result::Ok(byte) => {
                        self.register.write(rd, byte as u8 as i8 as i64);
                        self.advance_pc();
                    }
                    Err(fault) => self.take_exception(fault.cause(AccessType::Load), addr as u64),
                }
            }
            &Lh { rd, rs1, imm } => {
                let addr = self.effective_addr(rs1, imm);
                match self.load_memory(addr, 2, AccessType::Load) {
                    anyhow::Result::Ok(hw) => {
                        self.register.write(rd, hw as u16 as i16 as i64);
                        self.advance_pc();
                    }
                    Err(fault) => self.take_exception(fault.cause(AccessType::Load), addr as u64),
                }
            }
            &Lw { rd, rs1, imm } => {
                let addr = self.effective_addr(rs1, imm);
                match self.load_memory(addr, 4, AccessType::Load) {
                    anyhow::Result::Ok(wd) => {
                        self.register.write(rd, wd as u32 as i32 as i64);
                        self.advance_pc();
                    }
                    Err(fault) => self.take_exception(fault.cause(AccessType::Load), addr as u64),
                }
            }
            &Ld { rd, rs1, imm } => {
                let addr = self.effective_addr(rs1, imm);
                match self.load_memory(addr, 8, AccessType::Load) {
                    anyhow::Result::Ok(dd) => {
                        self.register.write_u(rd, dd);
                        self.advance_pc();
                    }
                    Err(fault) => self.take_exception(fault.cause(AccessType::Load), addr as u64),
                }
            }
            &Lbu { rd, rs1, imm } => {
                let addr = self.effective_addr(rs1, imm);
                match self.load_memory(addr, 1, AccessType::Load) {
                    anyhow::Result::Ok(byte) => {
                        self.register.write_u(rd, byte as u8 as u64);
                        self.advance_pc();
                    }
                    Err(fault) => self.take_exception(fault.cause(AccessType::Load), addr as u64),
                }
            }
            &Lhu { rd, rs1, imm } => {
                let addr = self.effective_addr(rs1, imm);
                match self.load_memory(addr, 2, AccessType::Load) {
                    anyhow::Result::Ok(hw) => {
                        self.register.write_u(rd, hw as u16 as u64);
                        self.advance_pc();
                    }
                    Err(fault) => self.take_exception(fault.cause(AccessType::Load), addr as u64),
                }
            }
            &Lwu { rd, rs1, imm } => {
                let addr = self.effective_addr(rs1, imm);
                match self.load_memory(addr, 4, AccessType::Load) {
                    anyhow::Result::Ok(wd) => {
                        self.register.write_u(rd, wd as u32 as u64);
                        self.advance_pc();
                    }
                    Err(fault) => self.take_exception(fault.cause(AccessType::Load), addr as u64),
                }
            }
            &Sb { rs2, imm, rs1 } => {
                let addr = self.effective_addr(rs1, imm);
                let byte = self.register.read_u(rs2) as u8;
                match self.store_memory(addr, 1, byte as u64) {
                    std::result::Result::Ok(()) => self.advance_pc(),
                    Err(fault) => self.take_exception(fault.cause(AccessType::Store), addr as u64),
                }
            }
            &Sh { rs2, imm, rs1 } => {
                let addr = self.effective_addr(rs1, imm);
                let val = self.register.read_u(rs2) as u16;
                match self.store_memory(addr, 2, val as u64) {
                    std::result::Result::Ok(()) => self.advance_pc(),
                    Err(fault) => self.take_exception(fault.cause(AccessType::Store), addr as u64),
                }
            }
            &Sw { rs2, imm, rs1 } => {
                let addr = self.effective_addr(rs1, imm);
                let val = self.register.read_u(rs2) as u32;
                match self.store_memory(addr, 4, val as u64) {
                    std::result::Result::Ok(()) => self.advance_pc(),
                    Err(fault) => self.take_exception(fault.cause(AccessType::Store), addr as u64),
                }
            }
            &Sd { rs2, imm, rs1 } => {
                let addr = self.effective_addr(rs1, imm);
                let val = self.register.read_u(rs2);
                match self.store_memory(addr, 8, val) {
                    std::result::Result::Ok(()) => self.advance_pc(),
                    Err(fault) => self.take_exception(fault.cause(AccessType::Store), addr as u64),
                }
            }
            &Beq { rs1, rs2, imm } => {
                let (rs1_val, rs2_val) = self.register.read_pair(rs1, rs2);
                if rs1_val == rs2_val {
                    self.jump(imm);
                } else {
                    self.advance_pc();
                }
            }
            &Bne { rs1, rs2, imm } => {
                let (rs1_val, rs2_val) = self.register.read_pair(rs1, rs2);
                if rs1_val != rs2_val {
                    self.jump(imm);
                } else {
                    self.advance_pc();
                }
            }
            &Blt { rs1, rs2, imm } => {
                let (rs1_val, rs2_val) = self.register.read_pair(rs1, rs2);
                if rs1_val < rs2_val {
                    self.jump(imm);
                } else {
                    self.advance_pc();
                }
            }
            &Bge { rs1, rs2, imm } => {
                let (rs1_val, rs2_val) = self.register.read_pair(rs1, rs2);
                if rs1_val >= rs2_val {
                    self.jump(imm);
                } else {
                    self.advance_pc();
                }
            }
            &Bltu { rs1, rs2, imm } => {
                let (rs1_val, rs2_val) = self.register.read_pairu(rs1, rs2);
                if rs1_val < rs2_val {
                    self.jump(imm);
                } else {
                    self.advance_pc();
                }
            }
            &Bgeu { rs1, rs2, imm } => {
                let (rs1_val, rs2_val) = self.register.read_pairu(rs1, rs2);
                if rs1_val >= rs2_val {
                    self.jump(imm);
                } else {
                    self.advance_pc();
                }
            }
            &Jal { rd, imm } => {
                let next_pc = (self.pc as u64).wrapping_add(4);
                self.register.write_u(rd, next_pc);
                self.jump(imm);
            }
            &Jalr { rd, rs1, imm } => {
                let target = self.effective_addr(rs1, imm) & !1;
                let next_pc = (self.pc as u64).wrapping_add(4);
                self.register.write_u(rd, next_pc);
                self.pc = target;
            }
            &Lui { rd, imm } => {
                self.register.write(rd, imm);
                self.advance_pc();
            }
            &Auipc { rd, imm } => {
                let target = (self.pc as u64).wrapping_add_signed(imm);
                self.register.write_u(rd, target);
                self.advance_pc();
            }
            &Ecall => {
                let cause = match self.mode {
                    Mode::User => 8,
                    Mode::Supervisor => 9,
                    Mode::Machine => 11,
                };
                self.take_exception(cause, 0);
            }
            &Ebreak if self.halt_on_ebreak => return Ok(RetCode::Halt),
            &Ebreak => self.take_exception(3, self.pc as u64),
            &Fence | &FenceI | &Wfi | &SfenceVma { .. } => self.advance_pc(),
            &Atomic {
                op,
                width,
                rd,
                rs1,
                rs2,
            } => self.execute_atomic(op, width, rd, rs1, rs2),
            &Mret => {
                if self.mode != Mode::Machine {
                    self.take_exception(2, u32::from(inst.clone()) as u64);
                } else {
                    let mut status = self.csr.mstatus();
                    let target_mode = Mode::try_from((status >> 11) & 0x3).unwrap_or(Mode::User);
                    status = (status & !(1 << 3)) | ((status >> 4) & (1 << 3));
                    status |= 1 << 7;
                    status &= !(0b11 << 11);
                    self.csr.set_mstatus(status);
                    self.pc = self.csr.mepc() as usize;
                    self.mode = target_mode;
                }
            }
            &Sret => {
                if self.mode == Mode::User {
                    self.take_exception(2, u32::from(inst.clone()) as u64);
                } else {
                    let mut status = self.csr.mstatus();
                    let target_mode = if status & (1 << 8) != 0 {
                        Mode::Supervisor
                    } else {
                        Mode::User
                    };
                    status = (status & !(1 << 1)) | ((status >> 4) & (1 << 1));
                    status |= 1 << 5;
                    status &= !(1 << 8);
                    self.csr.set_mstatus(status);
                    self.pc = self.csr.sepc() as usize;
                    self.mode = target_mode;
                }
            }
            &Csrrw { rd, rs1, csr } => {
                let source = self.register.read_u(rs1);
                return self.execute_csr(inst, rd, csr, source, CsrOperation::Write);
            }
            &Csrrs { rd, rs1, csr } => {
                let source = self.register.read_u(rs1);
                return self.execute_csr(inst, rd, csr, source, CsrOperation::Set);
            }
            &Csrrc { rd, rs1, csr } => {
                let source = self.register.read_u(rs1);
                return self.execute_csr(inst, rd, csr, source, CsrOperation::Clear);
            }
            &Csrrwi { rd, imm, csr } => {
                return self.execute_csr(inst, rd, csr, imm, CsrOperation::Write);
            }
            &Csrrsi { rd, imm, csr } => {
                return self.execute_csr(inst, rd, csr, imm, CsrOperation::Set);
            }
            &Csrrci { rd, imm, csr } => {
                return self.execute_csr(inst, rd, csr, imm, CsrOperation::Clear);
            }
        }
        Ok(RetCode::Cont)
    }

    pub fn step(&mut self) -> anyhow::Result<RetCode> {
        self.exception_taken = false;
        self.refresh_interrupt_lines();
        if let Some(cause) = self.csr.pending_interrupt(self.mode) {
            self.take_interrupt(cause);
            self.csr.tick_cycle();
            return Ok(RetCode::Cont);
        }
        let word = match self.load_memory(self.pc, 4, AccessType::Instruction) {
            anyhow::Result::Ok(word) => word as u32,
            Err(fault) => {
                self.take_exception(fault.cause(AccessType::Instruction), self.pc as u64);
                self.csr.tick_cycle();
                return Ok(RetCode::Cont);
            }
        };
        let result = match Instruction::try_from(word) {
            anyhow::Result::Ok(instruction) => self.execute_ir(&instruction),
            Err(_) => {
                self.take_exception(2, word as u64);
                Ok(RetCode::Cont)
            }
        };
        if !self.exception_taken
            && result
                .as_ref()
                .is_ok_and(|ret_code| matches!(ret_code, RetCode::Cont))
        {
            self.csr.retire_instruction();
        }
        self.csr.tick_cycle();
        result
    }

    pub fn run(&mut self) -> anyhow::Result<()> {
        loop {
            if matches!(self.step()?, RetCode::Halt) {
                return Ok(());
            }
        }
    }

    pub fn run_until_uart_output(
        &mut self,
        needle: &[u8],
        max_steps: usize,
    ) -> anyhow::Result<Option<usize>> {
        let mut output_len = self.uart.output().len();
        for steps in 1..=max_steps {
            if matches!(self.step()?, RetCode::Halt) {
                return Ok(None);
            }
            let output = self.uart.output();
            if output.len() != output_len {
                output_len = output.len();
                if output.windows(needle.len()).any(|window| window == needle) {
                    return Ok(Some(steps));
                }
            }
        }
        Ok(None)
    }

    pub fn dump_reg(&self) {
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

    pub fn debug(&self) {
        self.dump_reg();
    }

    pub fn debug_boot_state(&self) {
        eprintln!("pc={:#x} mode={:?}", self.pc, self.mode);
        for (name, csr) in [
            ("mepc", 0x341),
            ("mcause", 0x342),
            ("mtval", 0x343),
            ("mtvec", 0x305),
        ] {
            if let anyhow::Result::Ok(value) = self.csr.read(Mode::Machine, csr) {
                eprintln!("{name}={value:#x}");
            }
        }
    }
}

#[cfg(test)]
mod execute_ir_tests {
    use super::{AtomicOperation, AtomicWidth, Instruction::*, Machine, Mode};

    #[test]
    fn store_halfword_writes_two_bytes() {
        let mut machine = Machine::new(16);
        machine.register.write(1, 4);
        machine.register.write(2, 0x1234_5678);

        machine
            .execute_ir(&Sh {
                rs2: 2,
                imm: 0,
                rs1: 1,
            })
            .unwrap();

        assert_eq!(machine.memory.slice(4, 2).unwrap(), &[0x78, 0x56]);
        assert_eq!(machine.pc, 4);
    }

    #[test]
    fn store_word_writes_four_bytes() {
        let mut machine = Machine::new(16);
        machine.register.write(1, 4);
        machine.register.write(2, 0x1234_5678);

        machine
            .execute_ir(&Sw {
                rs2: 2,
                imm: 4,
                rs1: 1,
            })
            .unwrap();

        assert_eq!(
            &machine.memory.slice(8, 4).unwrap(),
            &[0x78, 0x56, 0x34, 0x12]
        );
        assert_eq!(machine.pc, 4);
    }

    #[test]
    fn sll_uses_only_the_low_six_shift_bits() {
        let mut machine = Machine::new(16);
        machine.register.write(1, 0x8000_0000_0000_0001_u64 as i64);
        machine.register.write(2, 0x41);
        machine
            .execute_ir(&Sll {
                rd: 3,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read_u(3), 2);
    }

    #[test]
    fn srl_uses_only_the_low_six_shift_bits() {
        let mut machine = Machine::new(16);
        machine.register.write(1, 0x8000_0000_0000_0001_u64 as i64);
        machine.register.write(2, 0x41);
        machine
            .execute_ir(&Srl {
                rd: 4,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read_u(4), 0x4000_0000_0000_0000);
    }

    #[test]
    fn sra_uses_only_the_low_six_shift_bits() {
        let mut machine = Machine::new(16);
        machine.register.write(1, 0x8000_0000_0000_0001_u64 as i64);
        machine.register.write(2, 0x41);
        machine
            .execute_ir(&Sra {
                rd: 5,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read(5), 0xc000_0000_0000_0000_u64 as i64);
    }

    #[test]
    fn bltu_compares_registers_as_unsigned_values() {
        let mut machine = Machine::new(16);
        machine.register.write(1, -3);
        machine.register.write(2, 0);

        machine
            .execute_ir(&Bltu {
                rs1: 1,
                rs2: 2,
                imm: 8,
            })
            .unwrap();

        assert_eq!(machine.pc, 4);
    }

    #[test]
    fn jalr_reads_source_before_link_write_and_clears_bit_zero() {
        let mut machine = Machine::new(16);
        machine.register.write(1, 101);
        machine
            .execute_ir(&Jalr {
                rd: 1,
                rs1: 1,
                imm: 2,
            })
            .unwrap();

        assert_eq!(machine.register.read(1), 4);
        assert_eq!(machine.pc, 102);
    }

    #[test]
    fn memory_addresses_wrap_as_rv32_addresses() {
        let mut machine = Machine::new(8);
        machine.register.write(1, -1);
        machine.register.write(2, 0x5a);

        machine
            .execute_ir(&Sb {
                rs2: 2,
                imm: 1,
                rs1: 1,
            })
            .unwrap();

        assert_eq!(machine.memory.load_u8(0).unwrap(), 0x5a);
    }

    #[test]
    fn out_of_bounds_store_takes_a_store_access_fault() {
        let mut machine = Machine::new(4);
        machine.csr.write(Mode::Machine, 0x305, 0x100).unwrap();
        machine.register.write(1, 3);
        machine.register.write(2, 0x1234);

        machine
            .execute_ir(&Sh {
                rs2: 2,
                imm: 0,
                rs1: 1,
            })
            .unwrap();

        assert_eq!(machine.pc, 0x100);
        assert_eq!(machine.csr.read(Mode::Machine, 0x342).unwrap(), 7);
        assert_eq!(machine.csr.read(Mode::Machine, 0x343).unwrap(), 3);
    }

    #[test]
    fn out_of_bounds_load_takes_a_load_access_fault() {
        let mut machine = Machine::new(4);
        machine.csr.write(Mode::Machine, 0x305, 0x100).unwrap();
        machine.register.write(1, 3);
        machine
            .execute_ir(&Lw {
                rd: 3,
                rs1: 1,
                imm: 0,
            })
            .unwrap();

        assert_eq!(machine.pc, 0x100);
        assert_eq!(machine.csr.read(Mode::Machine, 0x342).unwrap(), 5);
        assert_eq!(machine.csr.read(Mode::Machine, 0x343).unwrap(), 3);
    }

    #[test]
    fn instruction_fetch_fault_takes_machine_trap() {
        let mut machine = Machine::new(4);
        machine.pc = 4;
        machine.csr.write(Mode::Machine, 0x305, 0x100).unwrap();

        machine.step().unwrap();

        assert_eq!(machine.mode, Mode::Machine);
        assert_eq!(machine.pc, 0x100);
        assert_eq!(machine.csr.read(Mode::Machine, 0x341).unwrap(), 4);
        assert_eq!(machine.csr.read(Mode::Machine, 0x342).unwrap(), 1);
        assert_eq!(machine.csr.read(Mode::Machine, 0x343).unwrap(), 4);
    }

    #[test]
    fn illegal_instruction_takes_machine_trap() {
        let mut machine = Machine::new(256);
        machine.load_bin(0, &0xffff_ffff_u32.to_le_bytes()).unwrap();
        machine.csr.write(Mode::Machine, 0x305, 0x100).unwrap();

        machine.step().unwrap();

        assert_eq!(machine.mode, Mode::Machine);
        assert_eq!(machine.pc, 0x100);
        assert_eq!(machine.csr.read(Mode::Machine, 0x341).unwrap(), 0);
        assert_eq!(machine.csr.read(Mode::Machine, 0x342).unwrap(), 2);
        assert_eq!(machine.csr.read(Mode::Machine, 0x343).unwrap(), 0xffff_ffff);
    }

    #[test]
    fn machine_timer_interrupt_is_delivered_before_instruction_fetch() {
        let mut machine = Machine::new(16);
        machine.csr.write(Mode::Machine, 0x305, 0x40).unwrap();
        machine.csr.write(Mode::Machine, 0x304, 1 << 7).unwrap();
        machine.csr.write(Mode::Machine, 0x300, 1 << 3).unwrap();
        assert!(machine.clint.write(0x0200_4000, 8, 0));

        assert!(matches!(machine.step().unwrap(), super::RetCode::Cont));
        assert_eq!(machine.pc, 0x40);
        assert_eq!(
            machine.csr.read(Mode::Machine, 0x342).unwrap(),
            (1 << 63) | 7
        );
        assert_eq!(machine.csr.read(Mode::Machine, 0x341).unwrap(), 0);
    }

    #[test]
    fn step_updates_cycle_and_retired_instruction_counters() {
        let mut machine = Machine::new(16);
        machine
            .load_bin(0, &[0x13, 0, 0, 0, 0x73, 0, 0, 0])
            .unwrap();
        machine.csr.write(Mode::Machine, 0x305, 8).unwrap();

        machine.step().unwrap();
        assert_eq!(machine.csr.read(Mode::Machine, 0xc00).unwrap(), 1);
        assert_eq!(machine.csr.read(Mode::Machine, 0xc02).unwrap(), 1);

        machine.step().unwrap();
        assert_eq!(machine.csr.read(Mode::Machine, 0xc00).unwrap(), 2);
        assert_eq!(machine.csr.read(Mode::Machine, 0xc02).unwrap(), 1);
        assert_eq!(machine.csr.read(Mode::Machine, 0x342).unwrap(), 11);
    }

    #[test]
    fn signed_division_handles_zero_and_overflow() {
        let mut machine = Machine::new(16);
        machine.register.write(1, i64::MIN);
        machine.register.write(2, -1);

        machine
            .execute_ir(&Div {
                rd: 3,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read(3), i64::MIN);

        machine.register.write(2, 0);
        machine
            .execute_ir(&Div {
                rd: 4,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read(4), -1);

        machine
            .execute_ir(&Rem {
                rd: 5,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read(5), i64::MIN);
    }

    #[test]
    fn unsigned_division_handles_zero() {
        let mut machine = Machine::new(16);
        machine.register.write(1, 7);
        machine.register.write(2, 0);

        machine
            .execute_ir(&Divu {
                rd: 3,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read_u(3), u64::MAX);

        machine
            .execute_ir(&Remu {
                rd: 4,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read(4), 7);
    }

    #[test]
    fn unsigned_remainder_uses_the_remainder_not_the_quotient() {
        let mut machine = Machine::new(16);
        machine.register.write_u(1, u64::MAX);
        machine.register.write_u(2, 10);

        machine
            .execute_ir(&Remu {
                rd: 3,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();

        assert_eq!(machine.register.read_u(3), u64::MAX % 10);
    }

    #[test]
    fn word_division_handles_zero_and_overflow() {
        let mut machine = Machine::new(16);
        machine.register.write(1, i32::MIN as i64);
        machine.register.write(2, -1);

        machine
            .execute_ir(&Divw {
                rd: 3,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read_w(3), i32::MIN);

        machine.register.write(2, 0);
        machine
            .execute_ir(&Remw {
                rd: 4,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read_w(4), i32::MIN);
    }

    #[test]
    fn word_division_by_zero_returns_specified_values() {
        let mut machine = Machine::new(16);
        machine.register.write(1, 0x1234_5678_8000_0007);
        machine.register.write(2, 0);

        machine
            .execute_ir(&Divw {
                rd: 3,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read(3), -1);

        machine
            .execute_ir(&Divuw {
                rd: 4,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read(4), -1);

        machine
            .execute_ir(&Remuw {
                rd: 5,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read(5), 0xffff_ffff_8000_0007_u64 as i64);
    }

    #[test]
    fn word_remainder_overflow_returns_zero() {
        let mut machine = Machine::new(16);
        machine.register.write(1, i32::MIN as i64);
        machine.register.write(2, -1);

        machine
            .execute_ir(&Remw {
                rd: 3,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read(3), 0);
    }

    #[test]
    fn memory_slice_rejects_overflow_and_allows_empty_at_end() {
        let mut memory = super::Memory::new(4);
        assert!(memory.slice(usize::MAX, 1).is_err());
        assert!(memory.store_slice(usize::MAX, &[]).is_err());
        assert!(memory.slice(4, 0).is_ok());
    }

    #[test]
    fn memory_uses_physical_addresses_for_a_nonzero_ram_base() {
        let mut memory = super::Memory::new_at(0x8000_0000, 8);
        memory.store_slice(0x8000_0004, &[0x5a]).unwrap();

        assert_eq!(memory.load_u8(0x8000_0004).unwrap(), 0x5a);
        assert!(memory.load_u8(0x7fff_ffff).is_err());
    }

    #[test]
    fn supervisor_instruction_fetch_uses_sv39_translation() {
        let mut machine = Machine::new(0x10_000);
        for (table, index, next) in [(0x1000_usize, 0_usize, 0x2000_usize), (0x2000, 0, 0x3000)] {
            let pte = (((next as u64) >> 12) << 10) | 1;
            machine
                .memory
                .store_slice(table + index * 8, &pte.to_le_bytes())
                .unwrap();
        }
        let leaf = ((0x8000_u64 >> 12) << 10) | 0b1011;
        machine
            .memory
            .store_slice(0x3000 + 4 * 8, &leaf.to_le_bytes())
            .unwrap();
        machine
            .load_bin(
                0x8000,
                &u32::from(Addi {
                    rd: 1,
                    rs1: 0,
                    imm: 7,
                })
                .to_le_bytes(),
            )
            .unwrap();
        machine
            .csr
            .write(Mode::Machine, 0x180, 8 << 60 | 1)
            .unwrap();
        machine.mode = Mode::Supervisor;
        machine.pc = 0x4000;

        machine.step().unwrap();

        assert_eq!(machine.register.read_u(1), 7);
        assert_eq!(machine.pc, 0x4004);
    }

    #[test]
    fn supervisor_fetch_page_fault_is_delegated_to_stvec() {
        let mut machine = Machine::new(0x10_000);
        machine.csr.write(Mode::Machine, 0x302, 1 << 12).unwrap();
        machine.csr.write(Mode::Machine, 0x105, 0x100).unwrap();
        machine
            .csr
            .write(Mode::Machine, 0x180, 8 << 60 | 1)
            .unwrap();
        machine.mode = Mode::Supervisor;
        machine.pc = 0x4000;

        machine.step().unwrap();

        assert_eq!(machine.mode, Mode::Supervisor);
        assert_eq!(machine.pc, 0x100);
        assert_eq!(machine.csr.read(Mode::Supervisor, 0x142).unwrap(), 12);
        assert_eq!(machine.csr.read(Mode::Supervisor, 0x141).unwrap(), 0x4000);
    }

    #[test]
    fn lr_sc_and_amo_update_ram_and_respect_reservations() {
        let mut machine = Machine::new(16);
        machine.load_bin(8, &7_u32.to_le_bytes()).unwrap();
        machine.register.write_u(1, 8);
        machine.register.write_u(2, 5);

        machine
            .execute_ir(&Atomic {
                op: AtomicOperation::LoadReserved,
                width: AtomicWidth::Word,
                rd: 3,
                rs1: 1,
                rs2: 0,
            })
            .unwrap();
        machine
            .execute_ir(&Atomic {
                op: AtomicOperation::StoreConditional,
                width: AtomicWidth::Word,
                rd: 4,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read_u(3), 7);
        assert_eq!(machine.register.read_u(4), 0);
        assert_eq!(machine.memory.load_u32(8).unwrap(), 5);

        machine
            .execute_ir(&Atomic {
                op: AtomicOperation::LoadReserved,
                width: AtomicWidth::Word,
                rd: 3,
                rs1: 1,
                rs2: 0,
            })
            .unwrap();
        machine
            .execute_ir(&Sw {
                rs2: 2,
                imm: 0,
                rs1: 1,
            })
            .unwrap();
        machine
            .execute_ir(&Atomic {
                op: AtomicOperation::StoreConditional,
                width: AtomicWidth::Word,
                rd: 4,
                rs1: 1,
                rs2: 2,
            })
            .unwrap();
        assert_eq!(machine.register.read_u(4), 1);
    }

    #[test]
    fn open_sbi_uart_writes_are_routed_to_console_output() {
        let mut machine = Machine::new(16);
        machine.register.write_u(1, 0x1000_0000);
        machine.register.write_u(2, b'B' as u64);

        machine
            .execute_ir(&Sb {
                rs2: 2,
                imm: 0,
                rs1: 1,
            })
            .unwrap();

        assert_eq!(machine.uart_output(), b"B");
    }

    #[test]
    fn fence_is_a_supported_no_op() {
        let mut machine = Machine::new(4);
        machine.execute_ir(&Fence).unwrap();
        assert_eq!(machine.pc, 4);
    }

    #[test]
    fn fence_i_wfi_and_sfence_vma_advance_without_trapping() {
        let mut machine = Machine::new(16);
        machine.execute_ir(&FenceI).unwrap();
        machine.execute_ir(&Wfi).unwrap();
        machine.execute_ir(&SfenceVma { rs1: 1, rs2: 2 }).unwrap();

        assert_eq!(machine.pc, 12);
    }

    #[test]
    fn ebreak_traps_in_guest_boot_mode_but_remains_a_vm_halt_in_default_mode() {
        let mut machine = Machine::with_ram(16, 0x8000_0000, 0x8000_0000);
        machine.csr.write(Mode::Machine, 0x305, 0x100).unwrap();
        machine.execute_ir(&Ebreak).unwrap();

        assert_eq!(machine.pc, 0x100);
        assert_eq!(machine.csr.read(Mode::Machine, 0x341).unwrap(), 0x8000_0000);
        assert_eq!(machine.csr.read(Mode::Machine, 0x342).unwrap(), 3);

        assert!(matches!(
            Machine::new(4).execute_ir(&Ebreak).unwrap(),
            super::RetCode::Halt
        ));
    }

    #[test]
    fn csr_instructions_read_write_set_and_clear() {
        let mut machine = Machine::new(16);
        machine.register.write_u(1, 0x30);
        machine.register.write_u(2, 0x05);

        machine
            .execute_ir(&Csrrw {
                rd: 3,
                rs1: 1,
                csr: 0x340,
            })
            .unwrap();
        assert_eq!(machine.register.read_u(3), 0);

        machine
            .execute_ir(&Csrrs {
                rd: 4,
                rs1: 2,
                csr: 0x340,
            })
            .unwrap();
        assert_eq!(machine.register.read_u(4), 0x30);

        machine
            .execute_ir(&Csrrc {
                rd: 5,
                rs1: 2,
                csr: 0x340,
            })
            .unwrap();
        machine
            .execute_ir(&Csrrci {
                rd: 6,
                imm: 0x04,
                csr: 0x340,
            })
            .unwrap();
        assert_eq!(machine.register.read_u(5), 0x35);
        assert_eq!(machine.register.read_u(6), 0x30);
        assert_eq!(machine.csr.read(Mode::Machine, 0x340).unwrap(), 0x30);
        assert_eq!(machine.pc, 16);
    }

    #[test]
    fn csr_set_with_zero_source_does_not_write_read_only_csr() {
        let mut machine = Machine::new(16);
        machine
            .execute_ir(&Csrrs {
                rd: 1,
                rs1: 0,
                csr: 0x301,
            })
            .unwrap();
        assert_eq!(
            machine.register.read_u(1),
            machine.csr.read(Mode::Machine, 0x301).unwrap()
        );
        assert_eq!(machine.pc, 4);
    }

    #[test]
    fn csr_immediate_set_and_clear_obey_zero_source_rules() {
        let mut machine = Machine::new(16);
        machine
            .execute_ir(&Csrrwi {
                rd: 1,
                imm: 0x15,
                csr: 0x340,
            })
            .unwrap();
        machine
            .execute_ir(&Csrrsi {
                rd: 2,
                imm: 0x02,
                csr: 0x340,
            })
            .unwrap();
        machine
            .execute_ir(&Csrrci {
                rd: 3,
                imm: 0,
                csr: 0x340,
            })
            .unwrap();

        assert_eq!(machine.register.read_u(1), 0);
        assert_eq!(machine.register.read_u(2), 0x15);
        assert_eq!(machine.register.read_u(3), 0x17);
        assert_eq!(machine.csr.read(Mode::Machine, 0x340).unwrap(), 0x17);
        assert_eq!(machine.pc, 12);
    }

    #[test]
    fn illegal_csr_access_takes_machine_trap() {
        let mut machine = Machine::new(16);
        machine.mode = Mode::User;
        machine.csr.write(Mode::Machine, 0x305, 0x100).unwrap();

        machine
            .execute_ir(&Csrrs {
                rd: 1,
                rs1: 0,
                csr: 0x300,
            })
            .unwrap();

        assert_eq!(machine.mode, Mode::Machine);
        assert_eq!(machine.pc, 0x100);
        assert_eq!(machine.csr.read(Mode::Machine, 0x341).unwrap(), 0);
        assert_eq!(machine.csr.read(Mode::Machine, 0x342).unwrap(), 2);
    }

    #[test]
    fn ecall_uses_delegated_supervisor_trap_vector() {
        let mut machine = Machine::new(16);
        machine.mode = Mode::Supervisor;
        machine.csr.write(Mode::Machine, 0x302, 1 << 9).unwrap();
        machine.csr.write(Mode::Machine, 0x105, 0x100).unwrap();

        machine.execute_ir(&Ecall).unwrap();

        assert_eq!(machine.mode, Mode::Supervisor);
        assert_eq!(machine.pc, 0x100);
        assert_eq!(machine.csr.read(Mode::Supervisor, 0x141).unwrap(), 0);
        assert_eq!(machine.csr.read(Mode::Supervisor, 0x142).unwrap(), 9);
    }

    #[test]
    fn mret_restores_privilege_and_interrupt_state() {
        let mut machine = Machine::new(16);
        machine
            .csr
            .write(Mode::Machine, 0x300, (1 << 11) | (1 << 7))
            .unwrap();
        machine.csr.write(Mode::Machine, 0x341, 0x100).unwrap();

        machine.execute_ir(&Mret).unwrap();

        assert_eq!(machine.mode, Mode::Supervisor);
        assert_eq!(machine.pc, 0x100);
        let status = machine.csr.read(Mode::Machine, 0x300).unwrap();
        assert_eq!(status & (1 << 3), 1 << 3);
        assert_eq!(status & (1 << 7), 1 << 7);
        assert_eq!(status & (0b11 << 11), 0);
    }

    #[test]
    fn sret_restores_supervisor_state() {
        let mut machine = Machine::new(16);
        machine.mode = Mode::Supervisor;
        machine
            .csr
            .write(Mode::Machine, 0x300, (1 << 8) | (1 << 5))
            .unwrap();
        machine.csr.write(Mode::Machine, 0x141, 0x200).unwrap();

        machine.execute_ir(&Sret).unwrap();

        assert_eq!(machine.mode, Mode::Supervisor);
        assert_eq!(machine.pc, 0x200);
        let status = machine.csr.read(Mode::Machine, 0x300).unwrap();
        assert_eq!(status & (1 << 1), 1 << 1);
        assert_eq!(status & (1 << 5), 1 << 5);
        assert_eq!(status & (1 << 8), 0);
    }
}
