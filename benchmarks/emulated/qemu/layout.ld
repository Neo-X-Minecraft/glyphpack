ENTRY(_start)
SECTIONS {
  . = 0x40080000;
  .text : { KEEP(*(.text.boot)) *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) *(.gcc_except_table*) }
  .data : { *(.data .data.*) *(.got .got.*) }
  .bss (NOLOAD) : { *(.bss .bss.* COMMON) }
  . = ALIGN(16) + 0x800000;
  _stack_top = .;
  ASSERT(. < 0x45000000, "guest overlaps arena")
}
