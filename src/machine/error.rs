use super::ir::IrCode;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExecutionCond {
    #[error("instruction address misaligned {addr:x}")]
    InstructionAddressMisaligned { addr: u64 },
    #[error("instruction access fault {addr:x}")]
    InstructionAccessFault { addr: u64 },
    #[error("illegal instruction")]
    IllegalInstruction { ir_code: IrCode },
    #[error("breakpoint")]
    Breakpoint,
    #[error("load address misaligned {addr:x}")]
    LoadAddressMisaligned { addr: u64 },
    #[error("load access fault {addr:x}")]
    LoadAccessFault { addr: u64 },
    #[error("store/amo address misaligned {addr:x}")]
    StoreAddressMisaligned { addr: u64 },
    #[error("store access fault {addr:x}")]
    StoreAccessFault { addr: u64 },
    #[error("environment call")]
    EnvironmentCall,
    #[error("csr error")]
    CsrError,
    #[error("fp error")]
    FpError,
}
