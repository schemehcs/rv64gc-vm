use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExecutionCond {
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
    #[error("mode error")]
    ModeError,
    #[error("InstructionPageFault {vaddr:x}")]
    InstructionPageFault { vaddr: u64 },
    #[allow(dead_code)]
    #[error("LoadPageFault {vaddr:x}")]
    LoadPageFault { vaddr: u64 },
    #[allow(dead_code)]
    #[error("StorePageFault {vaddr:x}")]
    StorePageFault { vaddr: u64 },
}
