use thiserror::Error;

#[derive(PartialEq, Eq, Copy, Clone, Debug, Error)]
pub enum Trap {
    #[error("InstructionAddressMisaligned {0:x}")]
    InstructionAddressMisaligned(u64),
    #[error("InstructionAccessFault {0:x}")]
    InstructionAccessFault(u64),
    #[error("IllegalInstruction {0:x}")]
    IllegalInstruction(u64),
    #[error("Breakpoint {0:x}")]
    Breakpoint(u64),
    #[error("LoadAddressMisaligned {0:x}")]
    LoadAddressMisaligned(u64),
    #[error("LoadAccessFault {0:x}")]
    LoadAccessFault(u64),
    #[error("StoreAddressMisaligned {0:x}")]
    StoreAddressMisaligned(u64),
    #[error("StoreAccessFault {0:x}")]
    StoreAccessFault(u64),
    #[error("EnvironmentCallFromUMode")]
    EnvironmentCallFromUMode,
    #[error("EnvironmentCallFromSMode")]
    EnvironmentCallFromSMode,
    #[error("EnvironmentCallFromMMode")]
    EnvironmentCallFromMMode,
    #[error("InstructionPageFault {0:x}")]
    InstructionPageFault(u64),
    #[error("LoadPageFault {0:x}")]
    LoadPageFault(u64),
    #[error("StorePageFault {0:x}")]
    StorePageFault(u64),
}

impl Trap {
    pub fn context(&self) -> (u64, u64) {
        use Trap::*;
        match self {
            &InstructionAddressMisaligned(v) => (0, v),
            &InstructionAccessFault(v) => (1, v),
            &IllegalInstruction(v) => (2, v),
            &Breakpoint(v) => (3, v),
            &LoadAddressMisaligned(v) => (4, v),
            &LoadAccessFault(v) => (5, v),
            &StoreAddressMisaligned(v) => (6, v),
            &StoreAccessFault(v) => (7, v),
            &EnvironmentCallFromUMode => (8, 0),
            &EnvironmentCallFromSMode => (9, 0),
            &EnvironmentCallFromMMode => (11, 0),
            &InstructionPageFault(v) => (12, v),
            &LoadPageFault(v) => (13, v),
            &StorePageFault(v) => (15, v),
        }
    }

    pub fn cause(&self) -> u64 {
        use Trap::*;
        match self {
            InstructionAddressMisaligned(_) => 0,
            InstructionAccessFault(_) => 1,
            IllegalInstruction(_) => 2,
            Breakpoint(_) => 3,
            LoadAddressMisaligned(_) => 4,
            LoadAccessFault(_) => 5,
            StoreAddressMisaligned(_) => 6,
            StoreAccessFault(_) => 7,
            EnvironmentCallFromUMode => 8,
            EnvironmentCallFromSMode => 9,
            EnvironmentCallFromMMode => 11,
            InstructionPageFault(_) => 12,
            LoadPageFault(_) => 13,
            StorePageFault(_) => 15,
        }
    }

    pub fn tval(&self) -> u64 {
        use Trap::*;
        match self {
            &InstructionAddressMisaligned(v) => v,
            &InstructionAccessFault(v) => v,
            &IllegalInstruction(v) => v,
            &Breakpoint(v) => v,
            &LoadAddressMisaligned(v) => v,
            &LoadAccessFault(v) => v,
            &StoreAddressMisaligned(v) => v,
            &StoreAccessFault(v) => v,
            &EnvironmentCallFromUMode => 0,
            &EnvironmentCallFromSMode => 0,
            &EnvironmentCallFromMMode => 0,
            &InstructionPageFault(v) => v,
            &LoadPageFault(v) => v,
            &StorePageFault(v) => v,
        }
    }
}
