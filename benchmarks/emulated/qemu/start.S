.section .text.boot,"ax"
.global _start
_start:
    msr daifset, #15
    ldr x0, =_stack_top
    mov sp, x0
    ldr x0, =vectors
    msr vbar_el1, x0
    mov x0, #(3 << 20)
    msr cpacr_el1, x0
    // Two identity-mapped 1 GiB blocks. Device MMIO and normal cached RAM.
    ldr x0, =0xff00
    msr mair_el1, x0
    ldr x0, =0x00803519
    msr tcr_el1, x0
    ldr x0, =page_table
    msr ttbr0_el1, x0
    dsb sy
    isb
    mrs x0, sctlr_el1
    orr x0, x0, #1
    bic x0, x0, #2
    msr sctlr_el1, x0
    isb
    bl guest_main
    mov x0, #0
    b guest_exit
.balign 2048
vectors:
    .rept 16
    b fault
    .balign 128
    .endr
fault:
    mrs x0, esr_el1
    mrs x1, elr_el1
    mrs x2, far_el1
    b report_fault
.global guest_exit
guest_exit:
    mov x2, #0x26
    movk x2, #2, lsl #16
    stp x2, x0, [sp,#-16]!
    mov x0, #0x20
    mov x1, sp
    hlt #0xf000
    b .
.global measure_call
// The timed interval contains only the indirect call, its callee, and counter boundary.
measure_call:
    stp x19,x30,[sp,#-16]!
    mov x9,x0
    mov x0,x1
    isb
    mrs x19,cntvct_el0
    blr x9
    mrs x0,cntvct_el0
    sub x0,x0,x19
    ldp x19,x30,[sp],#16
    ret
.global empty
empty:
    ret
.global nops
nops:
    .rept 100
    nop
    .endr
    ret
.section .data.pagetable,"aw"
.balign 4096
page_table:
    .quad 0x401, 0x40000705
    .zero 4080
.section .note.GNU-stack,"",@progbits
.text
.global unsupported
unsupported:
    brk #0x600
