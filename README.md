# rv64gc-vm

## Privileged and CSR support

The VM currently models a subset of RV64 privileged state: the six Zicsr
instructions, selected machine and supervisor CSRs, privilege checks, synchronous
trap entry for illegal instructions, instruction-fetch faults, and `ECALL`, plus
`MRET`/`SRET`.

This is not yet sufficient to boot OpenSBI or Linux. In particular, address
translation (`Sv39`), timer and interrupt devices, MMIO/platform services, and
additional privileged instructions are not implemented.
